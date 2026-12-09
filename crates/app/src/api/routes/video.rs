use std::path::PathBuf;

use axum::{
    Json,
    extract::{Multipart, Path, Query, State},
};
use futures_util::future::try_join_all;
use protect_axum::authorities::AuthDetails;
use serde::{Deserialize, Serialize};

use crate::{
    api::{
        routes::{AuthUser, ensure_any_authority},
        state::AppState,
    },
    db::{
        handles,
        models::{AiProvider, AiSettings, MAX_VIDEO_IMAGES, Role, VideoProject},
    },
    player::controller::ChannelManager,
    utils::{
        ai::{
            AiEndpoints, AiFunction, AiModel, ClipPatience, ImageShape, ScriptRequest,
            ScriptRevision, VideoScript, clip_model, draw_image, list_models, list_voices,
            plain_script, required_service, speak, write_script,
        },
        errors::ServiceError,
        video::{
            AssetKind, ClipServices, MAX_CLIPS, RenderFormat, RenderStatus, forget_render,
            list_music, make_backdrop, media_seconds, pictures_for_model, project_folder,
            remove_project_files, render_status, start_clips, start_render, store_asset,
            store_drawn_picture, stored_file,
        },
    },
};

/// Everyone who works with the media of a channel may make videos for it.
const VIDEO_ROLES: [&Role; 3] = [&Role::GlobalAdmin, &Role::ChannelAdmin, &Role::User];
const NARRATION_FILE: &str = "narration.mp3";

/// A project with what the interface shows beside it.
#[derive(Debug, Serialize)]
pub struct VideoProjectView {
    #[serde(flatten)]
    project: VideoProject,
    /// Length of the spoken track in seconds, when there is one.
    voice_seconds: Option<f64>,
    render: RenderStatus,
}

/// AI settings as shown to administrators: without the keys.
#[derive(Debug, Serialize)]
pub struct AiSettingsResponse {
    anthropic_key_set: bool,
    openai_key_set: bool,
    openrouter_key_set: bool,
    script_provider: String,
    script_model: String,
    voice_provider: String,
    voice_model: String,
    image_provider: String,
    image_model: String,
    video_provider: String,
    video_model: String,
}

impl From<AiSettings> for AiSettingsResponse {
    fn from(settings: AiSettings) -> Self {
        Self {
            anthropic_key_set: !settings.anthropic_key.is_empty(),
            openai_key_set: !settings.openai_key.is_empty(),
            openrouter_key_set: !settings.openrouter_key.is_empty(),
            script_provider: settings.script_provider,
            script_model: settings.script_model,
            voice_provider: settings.voice_provider,
            voice_model: settings.voice_model,
            image_provider: settings.image_provider,
            image_model: settings.image_model,
            video_provider: settings.video_provider,
            video_model: settings.video_model,
        }
    }
}

/// A key that is left out or empty keeps the stored one; `clear_*` removes it.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UpdateAiSettings {
    anthropic_key: Option<String>,
    openai_key: Option<String>,
    openrouter_key: Option<String>,
    clear_anthropic_key: bool,
    clear_openai_key: bool,
    clear_openrouter_key: bool,
    script_provider: String,
    script_model: String,
    voice_provider: String,
    voice_model: String,
    image_provider: String,
    image_model: String,
    video_provider: String,
    video_model: String,
}

#[derive(Debug, Deserialize)]
pub struct ModelsQuery {
    provider: String,
    function: String,
}

/// What the video generator can do with the current AI settings.
#[derive(Debug, Serialize)]
pub struct VideoOptions {
    /// An AI service writes scripts.
    script: bool,
    /// An AI service speaks narrations.
    voice: bool,
    /// An AI service draws the pictures of videos made from text alone.
    image: bool,
    /// An AI service generates video clips from a description.
    video: bool,
    /// Clip lengths in seconds the video model offers; empty when unknown.
    clip_seconds: Vec<u32>,
    /// Most clips one video is made of.
    max_clips: usize,
    voices: Vec<String>,
    /// Music of the channel as paths below its storage.
    music: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct AssetQuery {
    kind: AssetKind,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ScriptOptions {
    /// Whether the script includes a narration.
    narration: bool,
    /// What to change in the current script; empty writes a new one.
    wish: String,
}

async fn channel_manager(state: &AppState, channel: i32) -> Result<ChannelManager, ServiceError> {
    let guard = state.controller.read().await;

    guard
        .get(channel)
        .ok_or_else(|| ServiceError::BadRequest(format!("Channel {channel} not found!")))
}

async fn storage_root(state: &AppState, channel: i32) -> Result<PathBuf, ServiceError> {
    let manager = channel_manager(state, channel).await?;
    let config = manager.config.read().await;

    Ok(config.channel.storage.clone())
}

async fn project_of(state: &AppState, channel: i32, id: i32) -> Result<VideoProject, ServiceError> {
    handles::select_video_project(&state.pool, channel, id)
        .await?
        .ok_or_else(|| not_found(channel, id))
}

fn not_found(channel: i32, id: i32) -> ServiceError {
    ServiceError::NotFound(format!(
        "Video project {id} not found for channel {channel}"
    ))
}

async fn view(state: &AppState, project: VideoProject) -> Result<VideoProjectView, ServiceError> {
    let voice_seconds = if project.audio.voice_file.is_empty() {
        None
    } else {
        let root = storage_root(state, project.channel_id).await?;

        match stored_file(&root, &project.audio.voice_file) {
            Ok(path) => media_seconds(&path).await,
            Err(_) => None,
        }
    };

    Ok(VideoProjectView {
        render: render_status(project.channel_id, project.id),
        voice_seconds,
        project,
    })
}

fn authorize(
    user: &AuthUser,
    details: &AuthDetails<Role>,
    channel: i32,
) -> Result<(), ServiceError> {
    ensure_any_authority(details, &VIDEO_ROLES)?;
    user.ensure_channel_or_admin(channel)
}

/// #### Video Generator
///
/// A video project turns pictures, text and audio into a media file of the
/// channel. An AI service can write its script and speak its narration.
///
/// **Get the AI settings**
///
/// The keys are never returned, only whether one is stored.
///
/// ```BASH
/// curl -X GET http://127.0.0.1:8787/api/global/ai -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_ai_settings(
    State(state): State<AppState>,
    _user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<AiSettingsResponse>, ServiceError> {
    ensure_any_authority(&details, &[&Role::GlobalAdmin])?;

    Ok(Json(handles::select_ai_settings(&state.pool).await?.into()))
}

/// **Update the AI settings**
///
/// ```BASH
/// curl -X PUT http://127.0.0.1:8787/api/global/ai -H 'Content-Type: application/json' \
/// -d '{ "anthropic_key": "<KEY>", "script_provider": "anthropic", "script_model": "<MODEL>",
///       "voice_provider": "openrouter", "voice_model": "<MODEL>" }' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn update_ai_settings(
    State(state): State<AppState>,
    _user: AuthUser,
    details: AuthDetails<Role>,
    Json(data): Json<UpdateAiSettings>,
) -> Result<Json<AiSettingsResponse>, ServiceError> {
    ensure_any_authority(&details, &[&Role::GlobalAdmin])?;

    for provider in [
        &data.script_provider,
        &data.voice_provider,
        &data.image_provider,
        &data.video_provider,
    ] {
        if !provider.is_empty() && AiProvider::parse(provider).is_none() {
            return Err(ServiceError::BadRequest(format!(
                "unknown AI provider: {provider}"
            )));
        }
    }

    let speaks = AiProvider::parse(&data.voice_provider).is_none_or(AiProvider::speaks);

    if !speaks {
        return Err(ServiceError::BadRequest(format!(
            "{} offers no speech",
            data.voice_provider
        )));
    }

    let draws = AiProvider::parse(&data.image_provider).is_none_or(AiProvider::draws);

    if !draws {
        return Err(ServiceError::BadRequest(format!(
            "{} draws no pictures",
            data.image_provider
        )));
    }

    let films = AiProvider::parse(&data.video_provider).is_none_or(AiProvider::films);

    if !films {
        return Err(ServiceError::BadRequest(format!(
            "{} generates no video here; use openrouter",
            data.video_provider
        )));
    }

    let models = [
        &data.script_model,
        &data.voice_model,
        &data.image_model,
        &data.video_model,
    ];

    if models.iter().any(|model| model.len() > 200) {
        return Err(ServiceError::BadRequest(
            "a model name is too long".to_string(),
        ));
    }

    let mut settings = handles::select_ai_settings(&state.pool).await?;
    let keys = [
        (
            &mut settings.anthropic_key,
            data.anthropic_key,
            data.clear_anthropic_key,
        ),
        (
            &mut settings.openai_key,
            data.openai_key,
            data.clear_openai_key,
        ),
        (
            &mut settings.openrouter_key,
            data.openrouter_key,
            data.clear_openrouter_key,
        ),
    ];

    for (stored, new, clear) in keys {
        if clear {
            stored.clear();
        }

        if let Some(key) = new
            .map(|key| key.trim().to_string())
            .filter(|key| !key.is_empty())
        {
            *stored = key;
        }
    }

    settings.script_provider = data.script_provider;
    settings.script_model = data.script_model.trim().to_string();
    settings.voice_provider = data.voice_provider;
    settings.voice_model = data.voice_model.trim().to_string();
    settings.image_provider = data.image_provider;
    settings.image_model = data.image_model.trim().to_string();
    settings.video_provider = data.video_provider;
    settings.video_model = data.video_model.trim().to_string();

    handles::update_ai_settings(&state.pool, settings.clone()).await?;

    Ok(Json(settings.into()))
}

/// **List the models of a provider**
///
/// Uses the stored key of the provider. `function` is `script` or `voice`.
///
/// ```BASH
/// curl -X GET 'http://127.0.0.1:8787/api/global/ai/models?provider=openrouter&function=voice' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_ai_models(
    State(state): State<AppState>,
    _user: AuthUser,
    details: AuthDetails<Role>,
    Query(query): Query<ModelsQuery>,
) -> Result<Json<Vec<AiModel>>, ServiceError> {
    ensure_any_authority(&details, &[&Role::GlobalAdmin])?;

    let provider = AiProvider::parse(&query.provider)
        .ok_or_else(|| ServiceError::BadRequest("unknown AI provider".to_string()))?;
    let function = match query.function.as_str() {
        "script" => AiFunction::Script,
        "voice" => AiFunction::Voice,
        "image" => AiFunction::Image,
        "video" => AiFunction::Video,
        _ => return Err(ServiceError::BadRequest("unknown function".to_string())),
    };
    let settings = handles::select_ai_settings(&state.pool).await?;
    let models = list_models(
        &AiEndpoints::default(),
        provider,
        settings.key(provider),
        function,
    )
    .await?;

    Ok(Json(models))
}

/// **Get what the video generator offers**
///
/// Tells whether AI services for the script and the narration are set up,
/// and lists the voices.
///
/// ```BASH
/// curl -X GET http://127.0.0.1:8787/api/video/1/options -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_video_options(
    State(state): State<AppState>,
    Path(channel): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<VideoOptions>, ServiceError> {
    authorize(&user, &details, channel)?;

    let settings = handles::select_ai_settings(&state.pool).await?;
    let voice_service = settings.voice_service();
    let voices = match &voice_service {
        // A provider that is unreachable must not block the generator; the
        // narration then reports the problem when it is asked for.
        Some(service) => list_voices(service, &AiEndpoints::default())
            .await
            .unwrap_or_default(),
        None => Vec::new(),
    };

    let root = storage_root(&state, channel).await?;
    let video_service = settings.video_service();
    let clip_seconds = match &video_service {
        Some(service) => clip_model(service, &AiEndpoints::default())
            .await
            .map(|model| model.durations)
            .unwrap_or_default(),
        None => Vec::new(),
    };

    Ok(Json(VideoOptions {
        script: settings.script_service().is_some(),
        voice: voice_service.is_some(),
        image: settings.image_service().is_some(),
        video: video_service.is_some(),
        clip_seconds,
        max_clips: MAX_CLIPS,
        voices,
        music: list_music(&root).await?,
    }))
}

/// **Get all video projects of a channel**
///
/// ```BASH
/// curl -X GET http://127.0.0.1:8787/api/video/1 -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_video_projects(
    State(state): State<AppState>,
    Path(channel): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<Vec<VideoProjectView>>, ServiceError> {
    authorize(&user, &details, channel)?;

    let projects = handles::select_video_projects(&state.pool, channel).await?;
    let views = projects
        .into_iter()
        .map(|project| VideoProjectView {
            render: render_status(project.channel_id, project.id),
            // The list does not open every audio file to measure it.
            voice_seconds: None,
            project,
        })
        .collect();

    Ok(Json(views))
}

/// **Get a video project**
///
/// ```BASH
/// curl -X GET http://127.0.0.1:8787/api/video/1/3 -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_video_project(
    State(state): State<AppState>,
    Path((channel, id)): Path<(i32, i32)>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<VideoProjectView>, ServiceError> {
    authorize(&user, &details, channel)?;

    let project = project_of(&state, channel, id).await?;

    Ok(Json(view(&state, project).await?))
}

/// **Add a video project**
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/video/1 -H 'Content-Type: application/json' \
/// -d '{ "name": "Weekly offer", "seconds": 30, "briefing": "500 Mbit for 79.90 until Sunday." }' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn add_video_project(
    State(state): State<AppState>,
    Path(channel): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(mut data): Json<VideoProject>,
) -> Result<Json<VideoProjectView>, ServiceError> {
    authorize(&user, &details, channel)?;
    // The channel must exist before a project is stored for it.
    channel_manager(&state, channel).await?;
    data.channel_id = channel;
    data.validate().map_err(ServiceError::BadRequest)?;

    let project = handles::insert_video_project(&state.pool, data).await?;

    forget_render(channel, project.id);

    Ok(Json(view(&state, project).await?))
}

/// **Update a video project**
///
/// The scenes are stretched or shortened to fill the length of the video.
///
/// ```BASH
/// curl -X PUT http://127.0.0.1:8787/api/video/1/3 -H 'Content-Type: application/json' \
/// -d '{ "name": "Weekly offer", "seconds": 30, "scenes": [ { "image": "video-generator/projects/3/art.png",
///       "seconds": 30, "text": "Until Sunday" } ] }' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn update_video_project(
    State(state): State<AppState>,
    Path((channel, id)): Path<(i32, i32)>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(mut data): Json<VideoProject>,
) -> Result<Json<VideoProjectView>, ServiceError> {
    authorize(&user, &details, channel)?;
    data.channel_id = channel;
    data.validate().map_err(ServiceError::BadRequest)?;

    let project = handles::update_video_project(&state.pool, channel, id, data)
        .await?
        .ok_or_else(|| not_found(channel, id))?;

    Ok(Json(view(&state, project).await?))
}

/// **Delete a video project**
///
/// Removes the project with its pictures and audio. A video that was
/// rendered from it stays in the media of the channel.
///
/// ```BASH
/// curl -X DELETE http://127.0.0.1:8787/api/video/1/3 -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn delete_video_project(
    State(state): State<AppState>,
    Path((channel, id)): Path<(i32, i32)>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<&'static str, ServiceError> {
    authorize(&user, &details, channel)?;

    let root = storage_root(&state, channel).await?;
    let result = handles::delete_video_project(&state.pool, channel, id).await?;

    if result.rows_affected() != 1 {
        return Err(not_found(channel, id));
    }

    forget_render(channel, id);
    remove_project_files(&root, id).await?;

    Ok("Delete Success")
}

/// **Add a picture or an audio file to a video project**
///
/// `kind` is `image`, `voice` (a recording that replaces the narration) or
/// `music`. Music is kept for all videos of the channel. The file is sent as
/// the multipart field `file`.
///
/// ```BASH
/// curl -X POST 'http://127.0.0.1:8787/api/video/1/3/asset?kind=image' \
/// -F 'file=@offer.png' -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn add_video_asset(
    State(state): State<AppState>,
    Path((channel, id)): Path<(i32, i32)>,
    Query(query): Query<AssetQuery>,
    user: AuthUser,
    details: AuthDetails<Role>,
    mut payload: Multipart,
) -> Result<Json<VideoProjectView>, ServiceError> {
    authorize(&user, &details, channel)?;

    let mut project = project_of(&state, channel, id).await?;

    if query.kind == AssetKind::Image && project.images.len() >= MAX_VIDEO_IMAGES {
        return Err(ServiceError::BadRequest(format!(
            "a video uses at most {MAX_VIDEO_IMAGES} pictures"
        )));
    }

    let root = storage_root(&state, channel).await?;
    let mut stored = None;

    while let Some(field) = payload.next_field().await? {
        if field.name() != Some("file") {
            continue;
        }

        let file_name = field.file_name().unwrap_or_default().to_string();
        let content = field.bytes().await?;

        stored = Some(store_asset(&root, id, query.kind, &file_name, &content).await?);

        break;
    }

    let path = stored.ok_or_else(|| ServiceError::BadRequest("no file was sent".to_string()))?;

    match query.kind {
        AssetKind::Image => project.images.push(path),
        AssetKind::Voice => {
            project.audio.voice_file = path;
            // An uploaded recording is not the spoken narration text.
            project.audio.spoken_narration.clear();
        }
        AssetKind::Music => project.audio.music = path,
    }

    let project = handles::update_video_project(&state.pool, channel, id, project)
        .await?
        .ok_or_else(|| not_found(channel, id))?;

    Ok(Json(view(&state, project).await?))
}

/// Makes the pictures of a script that was written without any: an AI service
/// draws what the script describes, and a scene without a description, or a
/// server without such a service, gets a plain backdrop.
async fn picture_scenes(
    state: &AppState,
    project: &mut VideoProject,
    script: VideoScript,
    settings: &AiSettings,
) -> Result<(), ServiceError> {
    let manager = channel_manager(state, project.channel_id).await?;
    let (root, format) = {
        let config = manager.config.read().await;

        (
            config.channel.storage.clone(),
            RenderFormat::of_channel(&config),
        )
    };
    let service = settings.image_service();
    let shape = ImageShape::of(format.width, format.height);
    let endpoints = AiEndpoints::default();
    let project_id = project.id;
    // The pictures are drawn at the same time: one after the other, a video
    // of six scenes would keep its author waiting for minutes.
    let pictures = script.backgrounds.iter().enumerate().map(|(index, wanted)| {
        let (root, service, endpoints) = (&root, &service, &endpoints);

        async move {
            match service {
                Some(service) if !wanted.is_empty() => {
                    let prompt = format!(
                        "{wanted}. Background for a title card: no text, no letters, no numbers, \
                         no logos, calm composition with free space in the middle."
                    );
                    let drawn = draw_image(service, endpoints, &prompt, shape).await?;

                    store_drawn_picture(root, project_id, &drawn, format).await
                }
                _ => make_backdrop(root, project_id, index, format).await,
            }
        }
    });
    let paths = try_join_all(pictures).await?;

    project.scenes.0 = script.scenes;

    for (scene, path) in project.scenes.iter_mut().zip(&paths) {
        scene.image.clone_from(path);
    }

    project.images.0 = paths;

    Ok(())
}

/// **Let an AI service write the script of a video project**
///
/// The service sees the pictures and the description of the project and
/// returns scenes and, when wanted, a narration. With a `wish` it changes the
/// current script instead of writing a new one.
///
/// A project without pictures gets a script from its description alone, and
/// its pictures are made here: drawn by the AI service for pictures, or plain
/// backdrops without one. Without an AI service for the script, every
/// sentence of the description becomes a scene.
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/video/1/3/script -H 'Content-Type: application/json' \
/// -d '{ "narration": true, "wish": "" }' -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn write_video_script(
    State(state): State<AppState>,
    Path((channel, id)): Path<(i32, i32)>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(options): Json<ScriptOptions>,
) -> Result<Json<VideoProjectView>, ServiceError> {
    authorize(&user, &details, channel)?;

    let mut project = project_of(&state, channel, id).await?;

    let settings = handles::select_ai_settings(&state.pool).await?;
    let text_only = project.images.is_empty();

    if text_only && project.briefing.trim().is_empty() {
        return Err(ServiceError::BadRequest(
            "add at least one picture or describe the video first".to_string(),
        ));
    }

    if text_only && settings.script_service().is_none() {
        let script = plain_script(&project.briefing, project.seconds, options.narration)?;

        project.audio.narration.clone_from(&script.narration);
        picture_scenes(&state, &mut project, script, &settings).await?;
        project.validate().map_err(ServiceError::BadRequest)?;

        let project = handles::update_video_project(&state.pool, channel, id, project)
            .await?
            .ok_or_else(|| not_found(channel, id))?;

        return Ok(Json(view(&state, project).await?));
    }

    let service = required_service(settings.script_service(), "script")?;
    let root = storage_root(&state, channel).await?;
    let pictures = pictures_for_model(&root, &project.images).await?;
    let wish = options.wish.trim();
    let revision = (!wish.is_empty() && !project.scenes.is_empty()).then(|| ScriptRevision {
        scenes: project.scenes.0.clone(),
        narration: project.audio.narration.clone(),
        wish: wish.to_string(),
    });
    let request = ScriptRequest {
        name: project.name.clone(),
        briefing: project.briefing.clone(),
        seconds: project.seconds,
        images: project.images.0.clone(),
        pictures,
        narration: options.narration,
        revision,
    };
    let script = write_script(&service, &AiEndpoints::default(), &request).await?;

    project.audio.narration.clone_from(&script.narration);

    if text_only {
        picture_scenes(&state, &mut project, script, &settings).await?;
    } else {
        project.scenes.0 = script.scenes;
    }

    project.validate().map_err(ServiceError::BadRequest)?;

    let project = handles::update_video_project(&state.pool, channel, id, project)
        .await?
        .ok_or_else(|| not_found(channel, id))?;

    Ok(Json(view(&state, project).await?))
}

/// **Let an AI service generate the clips of a video project**
///
/// The video model films the description of the project as one or more
/// clips, which become the scenes of the project. This runs in the
/// background and takes minutes; the status tells how far it is, with the
/// stage `clips`. Every clip is charged by the provider. With an AI service
/// for the script, it plans the clips and, when wanted, writes a narration.
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/video/1/3/clips -H 'Content-Type: application/json' \
/// -d '{ "narration": false }' -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn generate_video_clips(
    State(state): State<AppState>,
    Path((channel, id)): Path<(i32, i32)>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(options): Json<ScriptOptions>,
) -> Result<Json<RenderStatus>, ServiceError> {
    authorize(&user, &details, channel)?;

    let project = project_of(&state, channel, id).await?;
    let settings = handles::select_ai_settings(&state.pool).await?;
    let services = ClipServices {
        video: required_service(settings.video_service(), "video clips")?,
        script: settings.script_service(),
        endpoints: AiEndpoints::default(),
        patience: ClipPatience::default(),
    };
    let manager = channel_manager(&state, channel).await?;
    let (root, format) = {
        let config = manager.config.read().await;

        (
            config.channel.storage.clone(),
            RenderFormat::of_channel(&config),
        )
    };

    start_clips(
        state.pool.clone(),
        root,
        format,
        project,
        services,
        options.narration,
    )
    .await?;

    Ok(Json(render_status(channel, id)))
}

/// **Let an AI voice speak the narration of a video project**
///
/// Speaks the stored narration text with the stored voice and uses the
/// result as the spoken track of the video.
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/video/1/3/voice -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn speak_video_narration(
    State(state): State<AppState>,
    Path((channel, id)): Path<(i32, i32)>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<VideoProjectView>, ServiceError> {
    authorize(&user, &details, channel)?;

    let mut project = project_of(&state, channel, id).await?;
    let settings = handles::select_ai_settings(&state.pool).await?;
    let service = required_service(settings.voice_service(), "narration")?;
    let audio = speak(
        &service,
        &AiEndpoints::default(),
        &project.audio.narration,
        &project.audio.voice,
    )
    .await?;
    let root = storage_root(&state, channel).await?;
    let folder = project_folder(id);
    let directory = root.join(&folder);

    tokio::fs::create_dir_all(&directory).await?;
    tokio::fs::write(directory.join(NARRATION_FILE), &audio).await?;

    project.audio.voice_file = format!("{folder}/{NARRATION_FILE}");
    project.audio.spoken_narration = project.audio.narration.clone();

    let project = handles::update_video_project(&state.pool, channel, id, project)
        .await?
        .ok_or_else(|| not_found(channel, id))?;

    Ok(Json(view(&state, project).await?))
}

/// **Render a video project**
///
/// Starts the render in the background, in the picture and sound format of
/// the channel. The status tells how far it is. The finished video is a
/// media file of the channel, named in `output` of the project.
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/video/1/3/render -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn render_video_project(
    State(state): State<AppState>,
    Path((channel, id)): Path<(i32, i32)>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<RenderStatus>, ServiceError> {
    authorize(&user, &details, channel)?;

    let project = project_of(&state, channel, id).await?;
    let manager = channel_manager(&state, channel).await?;
    let (root, format) = {
        let config = manager.config.read().await;

        (
            config.channel.storage.clone(),
            RenderFormat::of_channel(&config),
        )
    };

    start_render(state.pool.clone(), root, format, project).await?;

    Ok(Json(render_status(channel, id)))
}

/// **Get the render status of a video project**
///
/// ```BASH
/// curl -X GET http://127.0.0.1:8787/api/video/1/3/status -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_video_render_status(
    State(state): State<AppState>,
    Path((channel, id)): Path<(i32, i32)>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<RenderStatus>, ServiceError> {
    authorize(&user, &details, channel)?;
    // A status is only told for a project of this channel.
    project_of(&state, channel, id).await?;

    Ok(Json(render_status(channel, id)))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn ai_settings_response_excludes_the_keys() {
        let settings = AiSettings {
            anthropic_key: "anthropic-secret".to_string(),
            openrouter_key: "openrouter-secret".to_string(),
            script_provider: "anthropic".to_string(),
            script_model: "model".to_string(),
            ..AiSettings::default()
        };

        let value = serde_json::to_value(AiSettingsResponse::from(settings)).unwrap();

        assert!(!value.to_string().contains("secret"));
        assert_eq!(value["anthropic_key_set"], true);
        assert_eq!(value["openai_key_set"], false);
        assert_eq!(value["openrouter_key_set"], true);
        assert_eq!(value["script_model"], "model");
    }

    #[test]
    fn ai_settings_update_rejects_unknown_fields() {
        let request = json!({"script_provider": "anthropic", "secret": "x"});

        assert!(serde_json::from_value::<UpdateAiSettings>(request).is_err());
    }
}
