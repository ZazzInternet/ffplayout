use super::*;

fn request(method: &str, uri: &str, token: &str, body: Option<serde_json::Value>) -> Request<Body> {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"));

    match body {
        Some(body) => builder
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    }
}

async fn send(
    fixture: &SecurityFixture,
    method: &str,
    uri: &str,
    token: &str,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let response = fixture
        .app
        .clone()
        .oneshot(request(method, uri, token, body))
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();

    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

#[tokio::test]
#[serial]
async fn prepared_playlists_are_stored_scheduled_and_resolved() {
    let fixture = security_fixture().await;
    let user = access_token(&fixture.state, 1).await;
    let playlist = json!({
        "name": "Natal",
        "color": "#dc2626",
        "looped": true,
        "program": [
            {"source": "/media/a.mp4", "in": 0.0, "out": 30.0, "duration": 30.0},
            {"source": "/media/b.mp4", "in": 5.0, "out": 25.0, "duration": 60.0, "title": "B"},
        ],
    });

    for invalid in [
        json!({"name": "", "program": []}),
        json!({"name": "Bad colour", "color": "red"}),
        json!({"name": "Bad clip", "program": [{"source": "a", "in": 9.0, "out": 3.0, "duration": 9.0}]}),
    ] {
        let (status, _) = send(&fixture, "POST", "/api/library/1", &user, Some(invalid)).await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    let (status, created) = send(&fixture, "POST", "/api/library/1", &user, Some(playlist)).await;

    assert_eq!(status, StatusCode::OK);

    let id = created["id"].as_i64().unwrap();

    assert_eq!(created["revision"], 1);
    assert_eq!(created["is_default"], false);

    let (_, list) = send(&fixture, "GET", "/api/library/1", &user, None).await;

    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["count"], 2);
    assert_eq!(list[0]["length"], 50.0);
    assert!(list[0].get("program").is_none());

    let (_, stored) = send(
        &fixture,
        "GET",
        &format!("/api/library/1/{id}"),
        &user,
        None,
    )
    .await;

    assert_eq!(stored["program"][1]["title"], "B");
    assert_eq!(stored["program"][1]["in"], 5.0);

    let renamed = json!({"name": "Natal 2026", "color": "#16a34a", "looped": false, "program": stored["program"]});
    let (status, updated) = send(
        &fixture,
        "PUT",
        &format!("/api/library/1/{id}"),
        &user,
        Some(renamed),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["name"], "Natal 2026");
    assert_eq!(updated["revision"], 2);
    assert_eq!(updated["looped"], false);

    let (status, _) = send(
        &fixture,
        "PUT",
        "/api/library/1/default",
        &user,
        Some(json!({"id": 9999})),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = send(
        &fixture,
        "PUT",
        "/api/library/1/default",
        &user,
        Some(json!({"id": id})),
    )
    .await;

    assert_eq!(status, StatusCode::OK);

    let (_, list) = send(&fixture, "GET", "/api/library/1", &user, None).await;

    assert_eq!(list[0]["is_default"], true);

    // A second playlist goes on air for one afternoon.
    let (_, special) = send(
        &fixture,
        "POST",
        "/api/library/1",
        &user,
        Some(json!({"name": "Especial", "program": [{"source": "/media/c.mp4", "in": 0.0, "out": 600.0, "duration": 600.0}]})),
    )
    .await;
    let special_id = special["id"].as_i64().unwrap();

    for invalid in [
        json!({"playlist_id": special_id, "start_at": "2026-12-05T17:00:00", "end_at": "2026-12-05T14:00:00"}),
        json!({"playlist_id": special_id, "start_at": "soon", "end_at": "2026-12-05T14:00:00"}),
        json!({"playlist_id": special_id, "start_at": "2026-12-05T14:00:00", "end_at": "2026-12-05T17:00:00", "weekdays": [0]}),
    ] {
        let (status, _) = send(&fixture, "POST", "/api/schedule/1", &user, Some(invalid)).await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    let (status, _) = send(
        &fixture,
        "POST",
        "/api/schedule/1",
        &user,
        Some(json!({"playlist_id": 9999, "start_at": "2026-12-05T14:00:00", "end_at": "2026-12-05T17:00:00"})),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, entry) = send(
        &fixture,
        "POST",
        "/api/schedule/1",
        &user,
        Some(json!({"playlist_id": special_id, "start_at": "2026-12-05T14:00", "end_at": "2026-12-05T17:00:00", "hard_cut": true})),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(entry["start_at"], "2026-12-05T14:00:00");

    let entry_id = entry["id"].as_i64().unwrap();
    let (_, timeline) = send(
        &fixture,
        "GET",
        "/api/schedule/1/timeline?from=2026-12-05T00:00:00&to=2026-12-06T00:00:00",
        &user,
        None,
    )
    .await;
    let kinds: Vec<_> = timeline["segments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|segment| {
            (
                segment["kind"].as_str().unwrap(),
                segment["playlist_id"].as_i64(),
            )
        })
        .collect();

    assert_eq!(
        kinds,
        vec![
            ("default", Some(id)),
            ("schedule", Some(special_id)),
            ("default", Some(id)),
        ]
    );
    assert_eq!(timeline["segments"][1]["start"], "2026-12-05T14:00:00");

    let (status, moved) = send(
        &fixture,
        "PUT",
        &format!("/api/schedule/1/{entry_id}"),
        &user,
        Some(json!({"playlist_id": special_id, "start_at": "2026-12-05T15:00:00", "end_at": "2026-12-05T16:00:00", "weekdays": [6], "repeat_until": "2026-12-31", "hard_cut": false})),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(moved["weekdays"], json!([6]));
    assert_eq!(moved["hard_cut"], false);

    let (_, entries) = send(&fixture, "GET", "/api/schedule/1", &user, None).await;

    assert_eq!(entries.as_array().unwrap().len(), 1);

    // Deleting the playlist removes its calendar entries.
    let (status, _) = send(
        &fixture,
        "DELETE",
        &format!("/api/library/1/{special_id}"),
        &user,
        None,
    )
    .await;

    assert_eq!(status, StatusCode::OK);

    let (_, entries) = send(&fixture, "GET", "/api/schedule/1", &user, None).await;

    assert!(entries.as_array().unwrap().is_empty());

    let (status, _) = send(
        &fixture,
        "DELETE",
        &format!("/api/schedule/1/{entry_id}"),
        &user,
        None,
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
#[serial]
async fn the_library_of_another_channel_is_out_of_reach() {
    let fixture = security_fixture().await;
    let user = access_token(&fixture.state, 1).await;
    let admin = access_token(&fixture.state, 2).await;
    let (status, created) = send(
        &fixture,
        "POST",
        "/api/library/2",
        &admin,
        Some(json!({"name": "Other channel"})),
    )
    .await;

    assert_eq!(status, StatusCode::OK);

    let foreign = created["id"].as_i64().unwrap();

    for (method, uri) in [
        ("GET", "/api/library/2".to_string()),
        ("GET", format!("/api/library/2/{foreign}")),
        ("DELETE", format!("/api/library/2/{foreign}")),
        ("GET", "/api/schedule/2".to_string()),
        (
            "GET",
            "/api/schedule/2/timeline?from=2026-12-05T00:00:00&to=2026-12-06T00:00:00".to_string(),
        ),
    ] {
        let (status, _) = send(&fixture, method, &uri, &user, None).await;

        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }

    // The playlist of channel 2 is neither readable nor schedulable through channel 1.
    let (status, _) = send(
        &fixture,
        "GET",
        &format!("/api/library/1/{foreign}"),
        &user,
        None,
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = send(
        &fixture,
        "POST",
        "/api/schedule/1",
        &user,
        Some(json!({"playlist_id": foreign, "start_at": "2026-12-05T14:00:00", "end_at": "2026-12-05T17:00:00"})),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = send(&fixture, "GET", "/api/library/1", "invalid-token", None).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
