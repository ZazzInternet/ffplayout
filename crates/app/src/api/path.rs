use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{delete, get, post, put},
};

use crate::{
    api::{auth, routes::*, state::AppState},
    file::MAX_UPLOAD_REQUEST_SIZE,
    sse,
    utils::video::MAX_ASSET_REQUEST_SIZE,
};

fn auth_routes() -> Router<AppState> {
    Router::new()
        .route("/login", post(auth::login))
        .route("/logout", post(auth::logout))
        .route("/refresh", post(auth::refresh))
        .route("/verify", post(auth::verify))
}

pub fn routes() -> Router<AppState> {
    let routes = Router::new()
        .route(
            "/api/moq/capabilities",
            get(|| async { axum::Json(serde_json::json!({"available": true})) }),
        )
        // Liveness probe for load balancers, containers and monitoring. It is
        // unauthenticated and therefore reports nothing about the channels.
        .route(
            "/api/health",
            get(|| async { axum::Json(serde_json::json!({"status": "ok"})) }),
        )
        .nest("/auth", auth_routes())
        .nest(
            "/api",
            Router::new()
                .merge(sse::routes::api_routes())
                .route("/channel/{id}", get(get_channel).patch(patch_channel))
                .route("/channel", post(add_channel))
                .route("/channel/{id}", delete(remove_channel))
                .route("/channels", get(get_all_channels))
                .route("/global", get(get_global).put(update_global))
                .route("/global/test-mail", post(send_test_mail))
                .route(
                    "/graphics/{id}",
                    get(graphics_status).post(graphics_command),
                )
                .route("/ingest/{id}/link", get(generate_ingest_link))
                .route("/control/{id}/text", post(send_text_message))
                .route("/control/{id}/playout", post(control_playout))
                .route("/control/{id}/audio", put(update_audio_effects))
                .route("/control/{id}/ingest", put(select_live_input))
                .route("/control/{id}/ingest/extend", post(extend_live_input))
                .route("/control/{id}/media/current", get(media_current))
                .route("/control/{id}/process", post(process_control))
                .route("/file/{id}/browse", post(file_browser))
                .route("/file/{id}/browse-selection", post(browse_selection))
                .route("/file/{id}/media-info", post(selection_media_info))
                .route("/file/{id}/create-folder", post(add_dir))
                .route("/file/{id}/rename", post(move_rename))
                .route("/file/{id}/remove", post(remove))
                .route(
                    "/file/{id}/upload",
                    get(upload_status)
                        .put(upload_file)
                        .layer(DefaultBodyLimit::max(MAX_UPLOAD_REQUEST_SIZE)),
                )
                .route("/file/{id}/import", put(import_playlist))
                .route("/file/{id}/access-token", post(create_file_access_token))
                .route("/library/{id}", get(get_library).post(add_library_playlist))
                .route("/library/{id}/default", put(set_default_library_playlist))
                .route("/library/{id}/generate", post(generate_library_program))
                .route("/library/{id}/import", put(import_library_program))
                .route(
                    "/library/{channel}/{id}",
                    get(get_library_playlist)
                        .put(update_library_playlist)
                        .delete(delete_library_playlist),
                )
                .route("/log/{id}", get(get_log))
                .route("/playlist/{id}", get(get_playlist))
                .route("/playlist/{id}", post(save_playlist))
                .route("/playlist/{id}/generate/{date}", post(gen_playlist))
                .route("/playlist/{id}/{date}", delete(del_playlist))
                .route(
                    "/playout/config/{id}",
                    get(get_playout_config).put(update_playout_config),
                )
                .route("/playout/outputs/{id}", get(get_playout_outputs))
                .route(
                    "/playout/outputs/{id}/{output}/retry",
                    post(retry_playout_output),
                )
                .route("/playout/codecs/{id}", get(get_playout_codecs))
                .route("/text/fonts", get(get_font_families))
                .route("/presets/{id}", get(get_presets))
                .route(
                    "/presets/{channel}/{id}",
                    put(update_preset).delete(delete_preset),
                )
                .route("/presets/{id}", post(add_preset))
                .route("/program/{id}", get(get_program))
                .route("/schedule/{id}", get(get_schedule).post(add_schedule_entry))
                .route("/schedule/{id}/timeline", get(get_schedule_timeline))
                .route(
                    "/schedule/{channel}/{id}",
                    put(update_schedule_entry).delete(delete_schedule_entry),
                )
                .route("/setup", get(get_setup_status).post(complete_setup))
                .route("/system/{id}", get(get_system_stat))
                .route("/user", get(get_user))
                .route(
                    "/user/{id}",
                    get(get_by_name).put(update_user).delete(remove_user),
                )
                .route("/user", post(add_user))
                .route("/users", get(get_users))
                .route("/global/ai", get(get_ai_settings).put(update_ai_settings))
                .route("/global/ai/models", get(get_ai_models))
                .route(
                    "/video/{id}",
                    get(get_video_projects).post(add_video_project),
                )
                .route("/video/{id}/options", get(get_video_options))
                .route(
                    "/video/{channel}/{id}",
                    get(get_video_project)
                        .put(update_video_project)
                        .delete(delete_video_project),
                )
                .route(
                    "/video/{channel}/{id}/asset",
                    post(add_video_asset).layer(DefaultBodyLimit::max(MAX_ASSET_REQUEST_SIZE)),
                )
                .route("/video/{channel}/{id}/clips", post(generate_video_clips))
                .route("/video/{channel}/{id}/scene", post(film_video_scene))
                .route("/video/{channel}/{id}/revise", post(revise_video))
                .route("/video/{channel}/{id}/voice", post(speak_video_narration))
                .route("/video/{channel}/{id}/render", post(render_video_project))
                .route("/video/{channel}/{id}/status", get(get_video_render_status))
                .route("/web/{id}", get(get_web_pages).post(add_web_page))
                .route("/web/{id}/test", post(test_web_page))
                .route(
                    "/web/{channel}/{id}",
                    put(update_web_page).delete(delete_web_page),
                ),
        )
        .nest("/data", sse::routes::data_routes())
        .route("/file/{id}/{*filename}", get(get_file))
        .route("/public/{id}/{public}/{*file_stem}", get(get_public));

    routes.merge(crate::moq::routes())
}
