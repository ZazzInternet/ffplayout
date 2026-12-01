use jiff::{SignedDuration, Timestamp};

use super::*;

fn ingest_request(
    method: &str,
    uri: &str,
    token: &str,
    body: Option<serde_json::Value>,
) -> Request<Body> {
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

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();

    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
#[serial]
async fn live_inputs_get_generated_links_validity_windows_and_extensions() {
    let fixture = security_fixture().await;
    let user = access_token(&fixture.state, 1).await;
    let admin = access_token(&fixture.state, 2).await;
    let send = |request: Request<Body>| fixture.app.clone().oneshot(request);

    // Only administrators create links; a link is a listener with a key.
    let response = send(ingest_request(
        "GET",
        "/api/ingest/1/link?backend=rtmp",
        &user,
        None,
    ))
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let response = send(ingest_request(
        "GET",
        "/api/ingest/1/link?backend=ndi",
        &admin,
        None,
    ))
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let response = send(ingest_request(
        "GET",
        "/api/ingest/1/link?backend=rtmp",
        &admin,
        None,
    ))
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let link = json_body(response).await;
    let identifier = link["identifier"].as_str().unwrap().to_string();

    assert!(identifier.starts_with("rtmp://0.0.0.0:"));
    assert_eq!(identifier.rsplit('/').next().unwrap().len(), 24);

    let response = send(ingest_request("GET", "/api/playout/config/1", &admin, None))
        .await
        .unwrap();
    let mut config = json_body(response).await;
    let now = Timestamp::now();
    let hour = SignedDuration::from_hours(1);
    let listener = json!({
        "id": 0,
        "name": "Sunday service",
        "enabled": true,
        "auto_takeover": false,
        "priority": 0,
        "idle_timeout_ms": 2000,
        "backend": "rtmp",
        "identifier": identifier,
        "options": {},
        "demuxer_options": {},
        "valid_from": now.saturating_sub(hour * 3).unwrap(),
        "valid_until": now.saturating_sub(hour * 3).unwrap(),
    });

    config["ingest"]["listeners"] = json!([listener]);

    // A window must end after it begins.
    let response = send(ingest_request(
        "PUT",
        "/api/playout/config/1?scope=ingest",
        &admin,
        Some(config.clone()),
    ))
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let expired = now.saturating_sub(hour).unwrap();

    config["ingest"]["listeners"][0]["valid_until"] = json!(expired);

    let response = send(ingest_request(
        "PUT",
        "/api/playout/config/1?scope=ingest",
        &admin,
        Some(config.clone()),
    ))
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let stored = handles::select_live_inputs(&fixture.state.pool, 1)
        .await
        .unwrap();

    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].valid_until, Some(expired));
    assert!(!stored[0].accepts_at(now));

    let listener_id = stored[0].id;

    // The saved link is not offered to another live input.
    let response = send(ingest_request(
        "GET",
        "/api/ingest/2/link?backend=rtmp",
        &admin,
        None,
    ))
    .await
    .unwrap();
    let other = json_body(response).await;

    assert_ne!(
        other["identifier"]
            .as_str()
            .unwrap()
            .rsplit_once('/')
            .unwrap()
            .0,
        identifier.rsplit_once('/').unwrap().0
    );

    for (body, status) in [
        (
            json!({"listener_id": listener_id, "minutes": 0}),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({"listener_id": 9999, "minutes": 15}),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let response = send(ingest_request(
            "POST",
            "/api/control/1/ingest/extend",
            &user,
            Some(body),
        ))
        .await
        .unwrap();

        assert_eq!(response.status(), status);
    }

    // An expired link is extended from now, and an operator may do that.
    let response = send(ingest_request(
        "POST",
        "/api/control/1/ingest/extend",
        &user,
        Some(json!({"listener_id": listener_id, "minutes": 15})),
    ))
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let extension = json_body(response).await;
    let stored = handles::select_live_inputs(&fixture.state.pool, 1)
        .await
        .unwrap();
    let until = stored[0].valid_until.unwrap();

    assert!(extension["slot_remaining"].is_null());
    assert_eq!(extension["valid_until"], json!(until));
    assert!(until >= now.saturating_add(SignedDuration::from_mins(15)).unwrap());
    assert!(stored[0].accepts_at(Timestamp::now()));

    // Without an end time and without a running slot there is nothing to extend.
    config["ingest"]["listeners"][0]["id"] = json!(listener_id);
    config["ingest"]["listeners"][0]["valid_from"] = json!(null);
    config["ingest"]["listeners"][0]["valid_until"] = json!(null);

    let response = send(ingest_request(
        "PUT",
        "/api/playout/config/1?scope=ingest",
        &admin,
        Some(config),
    ))
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let response = send(ingest_request(
        "POST",
        "/api/control/1/ingest/extend",
        &user,
        Some(json!({"listener_id": listener_id, "minutes": 15})),
    ))
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::CONFLICT);
}
