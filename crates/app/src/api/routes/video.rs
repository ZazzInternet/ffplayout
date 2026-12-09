use std::path::PathBuf;

use axum::{
    Json,
    extract::{Multipart, Path, Query, State},
};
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
            AiEndpoints, AiFunction, AiModel, ClipPatience, Speech, clip_model, list_models,
            required_service, speak, voice_model,
        },
        errors::ServiceError,
        video::{
            AssetKind, ClipJob, ClipServices, MAX_CLIPS, MAX_SCENES, RenderFormat, RenderStatus,
            forget_render, list_music, list_samples, media_seconds, project_folder,
            remove_project_files, render_status, sample_data_url, start_clips, start_render,
            store_asset, stored_file,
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
    /// What the clips of the project have cost so far, in US dollars.
    cost: f64,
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
    /// An AI service films video clips from a description.
    video: bool,
    /// Clip lengths in seconds the video model offers; empty when unknown.
    clip_seconds: Vec<u32>,
    /// US dollars per second of video, from the price list of the provider.
    clip_price: Option<f64>,
    /// Most clips that are filmed in one go.
    max_clips: usize,
    /// Most scenes of one video.
    max_scenes: usize,
    /// What the clips of this channel have cost this month, in US dollars.
    cost_month: f64,
    voices: Vec<String>,
    /// The speech model follows instructions on how to speak.
    voice_style: bool,
    /// The speech model can speak with the voice of a recording.
    voice_cloning: bool,
    /// Languages the provider documents for the speech model; empty when it
    /// names none.
    voice_languages: Vec<String>,
    /// Voice recordings of the channel as paths below its storage.
    samples: Vec<String>,
    /// Music of the channel as paths below its storage.
    music: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct DeleteQuery {
    /// Delete the rendered video of the project as well.
    remove_video: bool,
}

#[derive(Debug, Deserialize)]
pub struct AssetQuery {
    kind: AssetKind,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ClipOptions {
    /// Whether a narration is written for the video.
    narration: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct SceneOptions {
    /// What the clip shows.
    prompt: String,
    /// Index of the scene, counted from 0; left out, the end of the video.
    position: Option<usize>,
    /// Put the clip in place of the scene instead of adding one.
    replace: bool,
    /// Wanted length of the clip in seconds.
    seconds: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct WishOptions {
    /// What to change in the video.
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

    let cost = handles::select_video_costs(&state.pool, project.channel_id)
        .await?
        .iter()
        .find(|cost| cost.project_id == project.id)
        .map_or(0.0, |cost| cost.cost);

    Ok(VideoProjectView {
        render: render_status(project.channel_id, project.id),
        voice_seconds,
        cost,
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
/// A video project is filmed by an AI video model from a description and
/// becomes a media file of the channel. Reference pictures, such as a logo,
/// guide what the model films; texts, a narration and music are added by
/// ffplayout.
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

    let films = AiProvider::parse(&data.video_provider).is_none_or(AiProvider::films);

    if !films {
        return Err(ServiceError::BadRequest(format!(
            "{} generates no video here; use openrouter",
            data.video_provider
        )));
    }

    let models = [&data.script_model, &data.voice_model, &data.video_model];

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
        Some(service) => voice_model(service, &AiEndpoints::default())
            .await
            .unwrap_or_default(),
        None => Default::default(),
    };

    let root = storage_root(&state, channel).await?;
    let video_service = settings.video_service();
    // A provider that is unreachable must not block the generator; filming
    // then reports the problem when it is asked for.
    let model = match &video_service {
        Some(service) => clip_model(service, &AiEndpoints::default())
            .await
            .unwrap_or_default(),
        None => Default::default(),
    };

    Ok(Json(VideoOptions {
        script: settings.script_service().is_some(),
        voice: voice_service.is_some(),
        video: video_service.is_some(),
        clip_seconds: model.durations,
        clip_price: model.price_per_second,
        max_clips: MAX_CLIPS,
        max_scenes: MAX_SCENES,
        cost_month: handles::select_video_cost_of_month(&state.pool, channel).await?,
        voices: voices.voices,
        voice_style: voices.style,
        voice_cloning: voices.cloning,
        voice_languages: voices.languages,
        samples: list_samples(&root).await?,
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
    let costs = handles::select_video_costs(&state.pool, channel).await?;
    let views = projects
        .into_iter()
        .map(|project| VideoProjectView {
            cost: costs
                .iter()
                .find(|cost| cost.project_id == project.id)
                .map_or(0.0, |cost| cost.cost),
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
/// A video with scenes is as long as its scenes together; `seconds` only
/// counts before the first clips are filmed.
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

    // A video is as long as its scenes: removing one makes it shorter.
    if !data.scenes.is_empty() {
        data.seconds = data.scenes.iter().map(|scene| scene.seconds).sum();
    }

    data.validate().map_err(ServiceError::BadRequest)?;

    let project = handles::update_video_project(&state.pool, channel, id, data)
        .await?
        .ok_or_else(|| not_found(channel, id))?;

    Ok(Json(view(&state, project).await?))
}

/// **Delete a video project**
///
/// Removes the project with its clips, pictures and narration. The video
/// that was rendered from it stays in the media of the channel, unless
/// `remove_video=true` asks to delete that file as well; playlists that use
/// it then miss it.
///
/// ```BASH
/// curl -X DELETE 'http://127.0.0.1:8787/api/video/1/3?remove_video=true' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn delete_video_project(
    State(state): State<AppState>,
    Path((channel, id)): Path<(i32, i32)>,
    Query(query): Query<DeleteQuery>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<&'static str, ServiceError> {
    authorize(&user, &details, channel)?;

    let root = storage_root(&state, channel).await?;
    let project = project_of(&state, channel, id).await?;
    let result = handles::delete_video_project(&state.pool, channel, id).await?;

    if result.rows_affected() != 1 {
        return Err(not_found(channel, id));
    }

    forget_render(channel, id);
    remove_project_files(&root, id).await?;

    if query.remove_video && !project.output.is_empty() {
        // A video that was already moved or deleted by hand is not an error.
        if let Ok(video) = stored_file(&root, &project.output) {
            tokio::fs::remove_file(video).await?;
        }
    }

    Ok("Delete Success")
}

/// **Add a picture or an audio file to a video project**
///
/// `kind` is `image` (a reference picture for the video model, such as a
/// logo), `voice` (a recording that replaces the narration), `sample` (a
/// recording of a voice for the AI narration to speak with) or `music`.
/// Music and voice recordings are kept for all videos of the channel. The
/// file is sent as the multipart field `file`.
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
        AssetKind::Sample => project.audio.voice_sample = path,
    }

    let project = handles::update_video_project(&state.pool, channel, id, project)
        .await?
        .ok_or_else(|| not_found(channel, id))?;

    Ok(Json(view(&state, project).await?))
}

/// Starts filming for a project with the configured AI services.
async fn film(
    state: &AppState,
    channel: i32,
    id: i32,
    job: ClipJob,
) -> Result<Json<RenderStatus>, ServiceError> {
    let project = project_of(state, channel, id).await?;
    let settings = handles::select_ai_settings(&state.pool).await?;
    let services = ClipServices {
        video: required_service(settings.video_service(), "video clips")?,
        script: settings.script_service(),
        endpoints: AiEndpoints::default(),
        patience: ClipPatience::default(),
    };
    let manager = channel_manager(state, channel).await?;
    let (root, format) = {
        let config = manager.config.read().await;

        (
            config.channel.storage.clone(),
            RenderFormat::of_channel(&config),
        )
    };

    start_clips(state.pool.clone(), root, format, project, services, job).await?;

    Ok(Json(render_status(channel, id)))
}

/// **Let an AI service film the whole video of a project**
///
/// The video model films the description of the project as one or more
/// clips, which replace the scenes of the project. This runs in the
/// background and takes minutes; the status tells how far it is, with the
/// stage `clips`. Every clip is charged by the provider. With an AI service
/// for the script, it plans the clips and, when wanted, writes a narration.
/// The reference pictures of the project are sent with every clip.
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
    Json(options): Json<ClipOptions>,
) -> Result<Json<RenderStatus>, ServiceError> {
    authorize(&user, &details, channel)?;

    let job = ClipJob::Whole {
        narration: options.narration,
    };

    film(&state, channel, id, job).await
}

/// **Film one scene of a video project**
///
/// Films one clip from `prompt` and adds it as a scene at `position`
/// (counted from 0; left out, at the end), or puts it in place of the scene
/// there with `replace`. The other scenes stay as they are and are not
/// charged again. `seconds` is the wanted length of the clip.
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/video/1/3/scene -H 'Content-Type: application/json' \
/// -d '{ "prompt": "the monkey waves at the camera", "position": 2 }' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn film_video_scene(
    State(state): State<AppState>,
    Path((channel, id)): Path<(i32, i32)>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(scene): Json<SceneOptions>,
) -> Result<Json<RenderStatus>, ServiceError> {
    authorize(&user, &details, channel)?;

    let scenes = project_of(&state, channel, id).await?.scenes.len();
    let job = ClipJob::Scene {
        prompt: scene.prompt,
        position: scene.position.unwrap_or(scenes),
        replace: scene.replace,
        seconds: scene.seconds.filter(|seconds| seconds.is_finite()),
    };

    film(&state, channel, id, job).await
}

/// **Change a video project by a wish**
///
/// The AI service for the script reads the wish and decides which scenes
/// stay, which are filmed anew and where scenes are added or removed. Only
/// the clips that change are filmed and charged.
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/video/1/3/revise -H 'Content-Type: application/json' \
/// -d '{ "wish": "add a closing scene with the logo" }' -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn revise_video(
    State(state): State<AppState>,
    Path((channel, id)): Path<(i32, i32)>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(options): Json<WishOptions>,
) -> Result<Json<RenderStatus>, ServiceError> {
    authorize(&user, &details, channel)?;

    film(&state, channel, id, ClipJob::Wish { wish: options.wish }).await
}

/// **Let an AI voice speak the narration of a video project**
///
/// Speaks the stored narration text and uses the result as the spoken track
/// of the video: with the stored voice, in the stored style where the model
/// follows instructions, or with the voice of the stored recording where the
/// model clones voices.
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
    let root = storage_root(&state, channel).await?;
    let endpoints = AiEndpoints::default();
    let model = voice_model(&service, &endpoints).await?;
    let sample = if project.audio.voice_sample.is_empty() {
        None
    } else {
        Some(sample_data_url(&root, &project.audio.voice_sample).await?)
    };
    let speech = Speech {
        text: project.audio.narration.clone(),
        voice: project.audio.voice.clone(),
        style: project.audio.voice_style.clone(),
        sample,
    };
    let audio = speak(&service, &endpoints, &model, &speech).await?;
    let folder = project_folder(id);
    let directory = root.join(&folder);

    tokio::fs::create_dir_all(&directory).await?;
    tokio::fs::write(directory.join(NARRATION_FILE), &audio).await?;

    project.audio.voice_file = format!("{folder}/{NARRATION_FILE}");
    project.audio.spoken_narration = project.audio.narration.clone();
    project.audio.spoken_as = project.audio.speaking();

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
