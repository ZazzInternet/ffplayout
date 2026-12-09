use std::{path::Path, time::Duration};

use super::*;

fn video_request(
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

fn upload_request(uri: &str, token: &str, file_name: &str, content: &[u8]) -> Request<Body> {
    let boundary = "ffplayout-video-boundary";
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\n\r\n"
    )
    .into_bytes();

    body.extend_from_slice(content);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    Request::builder()
        .method("POST")
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body))
        .unwrap()
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();

    serde_json::from_slice(&bytes).unwrap()
}

async fn send(fixture: &SecurityFixture, request: Request<Body>) -> axum::response::Response {
    fixture.app.clone().oneshot(request).await.unwrap()
}

#[tokio::test]
#[serial]
async fn video_project_routes_cover_crud_validation_and_permissions() {
    let fixture = security_fixture().await;
    let user = access_token(&fixture.state, 1).await;
    let project = json!({
        "name": " Promoção da semana ",
        "seconds": 30,
        "briefing": "500 Mega por R$ 79,90 até domingo.",
    });

    let anonymous = send(
        &fixture,
        Request::builder()
            .uri("/api/video/1")
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);

    // The regular user belongs to channel 1 only.
    let other_channel = send(
        &fixture,
        video_request("POST", "/api/video/2", &user, Some(project.clone())),
    )
    .await;

    assert_eq!(other_channel.status(), StatusCode::FORBIDDEN);

    for invalid in [
        json!({"name": "", "seconds": 30}),
        json!({"name": "Too long", "seconds": 5000}),
        json!({"name": "Escapes", "seconds": 30, "images": ["../secret.png"]}),
        json!({"name": "Colour", "seconds": 30,
               "scenes": [{"image": "a.png", "seconds": 30, "text_color": "red"}]}),
    ] {
        let response = send(
            &fixture,
            video_request("POST", "/api/video/1", &user, Some(invalid)),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    let created = send(
        &fixture,
        video_request("POST", "/api/video/1", &user, Some(project)),
    )
    .await;

    assert_eq!(created.status(), StatusCode::OK);

    let created = json_body(created).await;
    let id = created["id"].as_i64().unwrap();

    assert_eq!(created["name"], "Promoção da semana");
    assert_eq!(created["output"], "");
    assert_eq!(created["render"]["state"], "idle");

    let update = json!({
        "name": "Promoção da semana",
        "seconds": 20,
        // A client cannot name the rendered file.
        "output": "../../etc/passwd",
        "scenes": [
            {"image": "art/a.png", "seconds": 1, "text": "Até domingo"},
            {"image": "art/b.png", "seconds": 3},
        ],
    });
    let updated = send(
        &fixture,
        video_request(
            "PUT",
            &format!("/api/video/1/{id}"),
            &user,
            Some(update.clone()),
        ),
    )
    .await;

    assert_eq!(updated.status(), StatusCode::OK);

    let updated = json_body(updated).await;

    assert_eq!(updated["scenes"][0]["seconds"], 5.0);
    assert_eq!(updated["scenes"][1]["seconds"], 15.0);
    assert_eq!(updated["scenes"][1]["motion"], "zoom_in");
    assert_eq!(updated["output"], "");

    let wrong_channel = send(
        &fixture,
        video_request("PUT", &format!("/api/video/2/{id}"), &user, Some(update)),
    )
    .await;

    assert_eq!(wrong_channel.status(), StatusCode::FORBIDDEN);

    let list =
        json_body(send(&fixture, video_request("GET", "/api/video/1", &user, None)).await).await;

    assert_eq!(list.as_array().unwrap().len(), 1);

    // The pictures do not exist, so nothing can be rendered.
    let render = send(
        &fixture,
        video_request("POST", &format!("/api/video/1/{id}/render"), &user, None),
    )
    .await;

    assert_eq!(render.status(), StatusCode::BAD_REQUEST);

    let deleted = send(
        &fixture,
        video_request("DELETE", &format!("/api/video/1/{id}"), &user, None),
    )
    .await;

    assert_eq!(deleted.status(), StatusCode::OK);

    for (method, uri) in [
        ("GET", format!("/api/video/1/{id}")),
        ("GET", format!("/api/video/1/{id}/status")),
        ("DELETE", format!("/api/video/1/{id}")),
    ] {
        let response = send(&fixture, video_request(method, &uri, &user, None)).await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{method} {uri}");
    }
}

#[tokio::test]
#[serial]
async fn ai_settings_are_for_admins_and_never_return_keys() {
    let fixture = security_fixture().await;
    let user = access_token(&fixture.state, 1).await;
    let admin = access_token(&fixture.state, 2).await;
    let settings = json!({
        "anthropic_key": "anthropic-secret",
        "openai_key": "openai-secret",
        "script_provider": "anthropic",
        "script_model": "model-1",
        "voice_provider": "openai",
        "voice_model": "speech-1",
    });

    for (method, uri) in [
        ("GET", "/api/global/ai"),
        ("PUT", "/api/global/ai"),
        (
            "GET",
            "/api/global/ai/models?provider=openai&function=script",
        ),
    ] {
        let response = send(
            &fixture,
            video_request(method, uri, &user, Some(settings.clone())),
        )
        .await;

        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method} {uri}");
    }

    let before = json_body(
        send(
            &fixture,
            video_request("GET", "/api/video/1/options", &user, None),
        )
        .await,
    )
    .await;

    assert_eq!(
        before,
        json!({"script": false, "voice": false, "image": false, "video": false, "clip_seconds": [],
            "max_clips": 6, "voices": [], "music": []})
    );

    for invalid in [
        json!({"script_provider": "skynet"}),
        // Anthropic offers no speech.
        json!({"voice_provider": "anthropic", "voice_model": "x"}),
        json!({"image_provider": "anthropic", "image_model": "x"}),
        // Video clips are ordered through OpenRouter only.
        json!({"video_provider": "openai", "video_model": "x"}),
        json!({"script_provider": "anthropic", "secret": "x"}),
    ] {
        let response = send(
            &fixture,
            video_request("PUT", "/api/global/ai", &admin, Some(invalid)),
        )
        .await;

        assert!(response.status().is_client_error());
    }

    let stored = send(
        &fixture,
        video_request("PUT", "/api/global/ai", &admin, Some(settings)),
    )
    .await;

    assert_eq!(stored.status(), StatusCode::OK);

    let stored = json_body(stored).await;

    assert!(!stored.to_string().contains("secret"));
    assert_eq!(stored["anthropic_key_set"], true);
    assert_eq!(stored["openai_key_set"], true);
    assert_eq!(stored["openrouter_key_set"], false);

    let after = json_body(
        send(
            &fixture,
            video_request("GET", "/api/video/1/options", &user, None),
        )
        .await,
    )
    .await;

    assert_eq!(after["script"], true);
    assert_eq!(after["voice"], true);
    assert!(after["voices"].as_array().unwrap().len() > 3);

    // Saving without a key keeps it; clearing removes it.
    let kept = json_body(
        send(
            &fixture,
            video_request(
                "PUT",
                "/api/global/ai",
                &admin,
                Some(json!({
                    "anthropic_key": "",
                    "clear_openai_key": true,
                    "script_provider": "anthropic",
                    "script_model": "model-1",
                    "voice_provider": "openai",
                    "voice_model": "speech-1",
                })),
            ),
        )
        .await,
    )
    .await;
    let keys: (String, String) =
        sqlx::query_as("SELECT anthropic_key, openai_key FROM config_ai WHERE id = 1")
            .fetch_one(&fixture.state.pool)
            .await
            .unwrap();

    assert_eq!(kept["anthropic_key_set"], true);
    assert_eq!(kept["openai_key_set"], false);
    assert_eq!(keys, ("anthropic-secret".to_string(), String::new()));
}

#[tokio::test]
#[serial]
async fn script_and_narration_ask_for_ai_settings_first() {
    let fixture = security_fixture().await;
    let user = access_token(&fixture.state, 1).await;
    let created = json_body(
        send(
            &fixture,
            video_request(
                "POST",
                "/api/video/1",
                &user,
                Some(json!({"name": "Natal", "seconds": 15})),
            ),
        )
        .await,
    )
    .await;
    let id = created["id"].as_i64().unwrap();

    let no_pictures = send(
        &fixture,
        video_request(
            "POST",
            &format!("/api/video/1/{id}/script"),
            &user,
            Some(json!({"narration": true})),
        ),
    )
    .await;

    assert_eq!(no_pictures.status(), StatusCode::BAD_REQUEST);

    let no_video = send(
        &fixture,
        video_request(
            "POST",
            &format!("/api/video/1/{id}/clips"),
            &user,
            Some(json!({"narration": false})),
        ),
    )
    .await;

    assert_eq!(no_video.status(), StatusCode::BAD_REQUEST);

    let no_voice = send(
        &fixture,
        video_request("POST", &format!("/api/video/1/{id}/voice"), &user, None),
    )
    .await;

    assert_eq!(no_voice.status(), StatusCode::BAD_REQUEST);
    assert!(
        json_body(no_voice)
            .await
            .as_str()
            .unwrap()
            .contains("administrator")
    );
}

#[tokio::test]
#[serial]
async fn uploaded_picture_is_rendered_into_a_media_file_of_the_channel() {
    let fixture = security_fixture().await;
    let user = access_token(&fixture.state, 1).await;
    let picture = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests_assets/storage/media_images/lower-third.png"),
    )
    .unwrap();
    let created = json_body(
        send(
            &fixture,
            video_request(
                "POST",
                "/api/video/1",
                &user,
                Some(json!({"name": "Oferta: 100% fibra", "seconds": 5})),
            ),
        )
        .await,
    )
    .await;
    let id = created["id"].as_i64().unwrap();
    let asset_uri = format!("/api/video/1/{id}/asset?kind=image");

    let not_a_picture = send(
        &fixture,
        upload_request(&asset_uri, &user, "art.png", b"not a picture"),
    )
    .await;

    assert_eq!(not_a_picture.status(), StatusCode::BAD_REQUEST);

    let uploaded = send(
        &fixture,
        upload_request(&asset_uri, &user, "Arte Natal.png", &picture),
    )
    .await;

    assert_eq!(uploaded.status(), StatusCode::OK);

    let uploaded = json_body(uploaded).await;
    let image = uploaded["images"][0].as_str().unwrap().to_string();

    assert_eq!(
        image,
        format!("video-generator/projects/{id}/Arte Natal.png")
    );
    assert!(fixture.root.join("storage").join(&image).is_file());

    let with_scenes = send(
        &fixture,
        video_request(
            "PUT",
            &format!("/api/video/1/{id}"),
            &user,
            Some(json!({
                "name": "Oferta: 100% fibra",
                "seconds": 5,
                "images": [image],
                "scenes": [
                    {"image": image, "seconds": 3, "text": "100% fibra: 'só' hoje"},
                    {"image": image, "seconds": 2, "motion": "pan_right", "transition": "slide"},
                ],
            })),
        ),
    )
    .await;

    assert_eq!(with_scenes.status(), StatusCode::OK);

    let started = send(
        &fixture,
        video_request("POST", &format!("/api/video/1/{id}/render"), &user, None),
    )
    .await;

    assert_eq!(started.status(), StatusCode::OK);
    assert_eq!(json_body(started).await["state"], "rendering");

    // A channel renders one video at a time.
    let second = send(
        &fixture,
        video_request("POST", &format!("/api/video/1/{id}/render"), &user, None),
    )
    .await;

    assert_eq!(second.status(), StatusCode::CONFLICT);

    let mut status = json!({});

    for _ in 0..240 {
        tokio::time::sleep(Duration::from_millis(500)).await;

        status = json_body(
            send(
                &fixture,
                video_request("GET", &format!("/api/video/1/{id}/status"), &user, None),
            )
            .await,
        )
        .await;

        if status["state"] != "rendering" {
            break;
        }
    }

    assert_eq!(status["state"], "done", "{status}");

    let project = json_body(
        send(
            &fixture,
            video_request("GET", &format!("/api/video/1/{id}"), &user, None),
        )
        .await,
    )
    .await;
    let output = project["output"].as_str().unwrap();
    let video = fixture.root.join("storage").join(output);

    assert_eq!(output, "video-generator/Oferta 100% fibra.mp4");
    assert!(video.is_file());

    let probe = ffplayout::player::utils::probe_media(&video).await.unwrap();
    let seconds = probe.format.duration.unwrap();

    assert!((seconds - 5.0).abs() < 0.2, "length was {seconds}");
    assert_eq!(probe.audio.len(), 1);

    // Deleting the project keeps the video, which playlists may use.
    let deleted = send(
        &fixture,
        video_request("DELETE", &format!("/api/video/1/{id}"), &user, None),
    )
    .await;

    assert_eq!(deleted.status(), StatusCode::OK);
    assert!(video.is_file());
    assert!(!fixture.root.join("storage").join(&image).exists());
}

#[tokio::test]
#[serial]
async fn video_from_text_alone_needs_no_pictures_and_no_ai_service() {
    let fixture = security_fixture().await;
    let user = access_token(&fixture.state, 1).await;
    let created = json_body(
        send(
            &fixture,
            video_request(
                "POST",
                "/api/video/1",
                &user,
                Some(json!({
                    "name": "Só texto",
                    "seconds": 6,
                    "briefing": "Promoção de Natal! 500 Mega por R$ 79,90. Instalação grátis.",
                })),
            ),
        )
        .await,
    )
    .await;
    let id = created["id"].as_i64().unwrap();

    let scripted = send(
        &fixture,
        video_request(
            "POST",
            &format!("/api/video/1/{id}/script"),
            &user,
            Some(json!({"narration": true})),
        ),
    )
    .await;

    assert_eq!(scripted.status(), StatusCode::OK);

    let project = json_body(scripted).await;
    let scenes = project["scenes"].as_array().unwrap();
    let images = project["images"].as_array().unwrap();

    assert_eq!(scenes.len(), 3);
    assert_eq!(images.len(), 3);
    assert_eq!(scenes[1]["text"], "500 Mega por R$ 79,90");
    assert_eq!(scenes[1]["text_position"], "center");
    assert_eq!(scenes[1]["image"], images[1]);
    // What was written is what a voice would speak.
    assert_eq!(
        project["audio"]["narration"],
        "Promoção de Natal! 500 Mega por R$ 79,90. Instalação grátis."
    );

    for image in images {
        let path = image.as_str().unwrap();

        assert!(path.contains("/generated-"));
        assert!(fixture.root.join("storage").join(path).is_file());
    }

    let started = send(
        &fixture,
        video_request("POST", &format!("/api/video/1/{id}/render"), &user, None),
    )
    .await;

    assert_eq!(started.status(), StatusCode::OK);

    let mut status = json!({});

    for _ in 0..240 {
        tokio::time::sleep(Duration::from_millis(500)).await;

        status = json_body(
            send(
                &fixture,
                video_request("GET", &format!("/api/video/1/{id}/status"), &user, None),
            )
            .await,
        )
        .await;

        if status["state"] != "rendering" {
            break;
        }
    }

    assert_eq!(status["state"], "done", "{status}");
    assert!(
        fixture
            .root
            .join("storage/video-generator/Só texto.mp4")
            .is_file()
    );
}
