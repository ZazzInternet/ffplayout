//! The video generator: files of a project and the render that turns a
//! project into a media file of its channel.

use std::{
    collections::HashMap,
    env, io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{LazyLock, Mutex as StdMutex, PoisonError},
    time::Duration,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use ff_engine::{
    Slide, SlideMotion, SlideText, SlideTextPosition, SlideTextSize, SlideTransition,
    SlideshowAudio, SlideshowCommand, SlideshowSpec, available_font_families,
    slideshow_progress_seconds,
};
use log::*;
use sanitize_filename::sanitize;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use tokio::{
    fs,
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::Command,
    time::timeout,
};
use uuid::Uuid;

use crate::{
    db::{
        handles,
        models::{
            AiService, MAX_VIDEO_SECONDS, MIN_VIDEO_SECONDS, SceneMotion, SceneTextPosition,
            SceneTextSize, SceneTransition, VIDEO_FOLDER, VideoProject, VideoScene,
        },
    },
    file::norm_abs_path,
    player::{
        output::web_geometry,
        utils::{file_extension, probe_media},
    },
    utils::{
        ai::{
            AiEndpoints, ChatImage, ClipPatience, ClipRequest, RevisionLimits, ScenePlan, ShotPlan,
            clip_model, generate_clip, revise_shots, write_shots,
        },
        config::PlayoutConfig,
        errors::ServiceError,
        find_program,
    },
};

pub const IMAGE_EXTENSIONS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];
pub const AUDIO_EXTENSIONS: [&str; 6] = ["mp3", "wav", "m4a", "aac", "ogg", "flac"];
const MAX_IMAGE_BYTES: usize = 25 * 1024 * 1024;
const MAX_AUDIO_BYTES: usize = 60 * 1024 * 1024;
/// Largest request that brings a picture or an audio file of a project.
pub const MAX_ASSET_REQUEST_SIZE: usize = MAX_AUDIO_BYTES + 1024 * 1024;

/// Longest side of a picture as a model sees it. Enough to read the text of
/// an advertisement, small enough to keep a request cheap.
const MODEL_PICTURE_SIZE: u32 = 1024;
const PICTURE_TIMEOUT: Duration = Duration::from_secs(30);
/// A render that takes longer than this hangs and is stopped.
const RENDER_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const TRANSITION_SECONDS: f64 = 0.6;
const PREFERRED_FONT: &str = "DejaVu Sans";
const MAX_RENDER_ERROR_LENGTH: usize = 600;
const STAGE_VIDEO: &str = "video";
const STAGE_CLIPS: &str = "clips";
/// Most clips of one video. Each clip is paid for by the second.
pub const MAX_CLIPS: usize = 6;
/// Most scenes of one video.
pub const MAX_SCENES: usize = 12;
/// Most reference pictures sent with a clip.
const MAX_REFERENCES: usize = 4;
/// A reference picture up to this size is sent as it is.
const MAX_REFERENCE_BYTES: u64 = 4 * 1024 * 1024;
/// Length assumed for the clips of a model that names none.
const DEFAULT_CLIP_SECONDS: u32 = 8;

/// What a file is used for in a project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssetKind {
    Image,
    Voice,
    Music,
    /// A recording of a voice for the AI narration to speak with.
    Sample,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RenderState {
    #[default]
    Idle,
    Rendering,
    Done,
    Failed,
}

/// Where the render of a project stands.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct RenderStatus {
    pub state: RenderState,
    /// What is being made: `clips` while an AI service generates video
    /// clips, `video` while the video is put together.
    pub stage: String,
    /// Share of the video that is finished, from 0.0 to 1.0.
    pub progress: f64,
    /// Why the last render failed.
    pub error: String,
}

/// Renders by channel and project. A status stays until the next render of
/// its project, so a finished or failed render can still be shown.
static RENDERS: LazyLock<StdMutex<HashMap<(i32, i32), RenderStatus>>> =
    LazyLock::new(|| StdMutex::new(HashMap::new()));

/// Picture and sound format of a channel, which its videos are rendered in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderFormat {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub loudness_target_lufs: f64,
    pub true_peak_ceiling_dbtp: f64,
}

impl RenderFormat {
    pub fn of_channel(config: &PlayoutConfig) -> Self {
        let geometry = web_geometry(config);

        Self {
            width: geometry.width,
            height: geometry.height,
            fps: geometry.fps,
            // The limits are those of the loudness filter of FFmpeg.
            loudness_target_lufs: config.audio.loudness_target_lufs.clamp(-70.0, -5.0),
            true_peak_ceiling_dbtp: config
                .audio
                .loudness_true_peak_ceiling_dbtp
                .clamp(-9.0, 0.0),
        }
    }
}

/// Folder of the pictures and spoken tracks of a project, below the storage.
pub fn project_folder(project_id: i32) -> String {
    format!("{VIDEO_FOLDER}/projects/{project_id}")
}

/// Folder of the music all projects of a channel share, below the storage.
/// Music outlives the project it was uploaded for, so the next video can use
/// it again.
pub fn music_folder() -> String {
    format!("{VIDEO_FOLDER}/music")
}

/// Folder of the voice recordings of a channel, below the storage. Like
/// music, a recording is kept for the next videos.
pub fn sample_folder() -> String {
    format!("{VIDEO_FOLDER}/voices")
}

/// Lists the music of a channel as paths below the storage.
pub async fn list_music(root: &Path) -> Result<Vec<String>, ServiceError> {
    list_audio(root, music_folder()).await
}

/// Lists the voice recordings of a channel as paths below the storage.
pub async fn list_samples(root: &Path) -> Result<Vec<String>, ServiceError> {
    list_audio(root, sample_folder()).await
}

/// A voice recording as a data URL for a speech model: its first half
/// minute, in mono, which is what a model needs to take up a voice.
pub async fn sample_data_url(root: &Path, sample: &str) -> Result<String, ServiceError> {
    let ffmpeg = ffmpeg_program()?;
    let path = stored_file(root, sample)?;
    let run = Command::new(&ffmpeg)
        .args(["-hide_banner", "-nostdin", "-loglevel", "error", "-i"])
        .arg(&path)
        .args(["-vn", "-t", "30", "-ac", "1", "-ar", "24000"])
        .args(["-f", "wav", "pipe:1"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = timeout(PICTURE_TIMEOUT, run).await.map_err(|_| {
        ServiceError::BadRequest("reading the voice recording took too long".into())
    })??;

    if !output.status.success() || output.stdout.len() < 1_000 {
        return Err(ServiceError::BadRequest(
            "the voice recording could not be read".to_string(),
        ));
    }

    Ok(format!(
        "data:audio/wav;base64,{}",
        STANDARD.encode(&output.stdout)
    ))
}

async fn list_audio(root: &Path, folder: String) -> Result<Vec<String>, ServiceError> {
    let (directory, _, _) = norm_abs_path(root, &folder)?;
    let mut entries = match fs::read_dir(&directory).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut music = Vec::new();

    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_audio = file_extension(Path::new(&name))
            .map(str::to_lowercase)
            .is_some_and(|extension| AUDIO_EXTENSIONS.contains(&extension.as_str()));

        if is_audio && entry.file_type().await?.is_file() {
            music.push(format!("{folder}/{name}"));
        }
    }

    music.sort_by_key(|path| path.to_lowercase());

    Ok(music)
}

/// Resolves a path below the storage to an existing file.
pub fn stored_file(root: &Path, relative: &str) -> Result<PathBuf, ServiceError> {
    let (path, _, _) = norm_abs_path(root, relative)?;

    if !path.is_file() {
        return Err(ServiceError::BadRequest(format!(
            "file not found: {relative}"
        )));
    }

    Ok(path)
}

/// Stores a picture or an audio file of a project and returns its path below
/// the storage. A file that FFmpeg cannot read is refused.
pub async fn store_asset(
    root: &Path,
    project_id: i32,
    kind: AssetKind,
    file_name: &str,
    content: &[u8],
) -> Result<String, ServiceError> {
    let (extensions, limit): (&[&str], usize) = match kind {
        AssetKind::Image => (&IMAGE_EXTENSIONS, MAX_IMAGE_BYTES),
        AssetKind::Voice | AssetKind::Music | AssetKind::Sample => {
            (&AUDIO_EXTENSIONS, MAX_AUDIO_BYTES)
        }
    };
    let clean_name = sanitize(file_name);
    let extension = file_extension(Path::new(&clean_name))
        .map(str::to_lowercase)
        .filter(|extension| extensions.contains(&extension.as_str()))
        .ok_or_else(|| {
            ServiceError::BadRequest(format!(
                "this file type is not supported; use {}",
                extensions.join(", ")
            ))
        })?;

    if content.is_empty() || content.len() > limit {
        return Err(ServiceError::BadRequest(format!(
            "the file must not be empty or larger than {} MB",
            limit / (1024 * 1024)
        )));
    }

    let folder = match kind {
        AssetKind::Image | AssetKind::Voice => project_folder(project_id),
        AssetKind::Music => music_folder(),
        AssetKind::Sample => sample_folder(),
    };
    let (directory, _, _) = norm_abs_path(root, &folder)?;

    fs::create_dir_all(&directory).await?;

    let stem = Path::new(&clean_name)
        .file_stem()
        // A leading dot would hide the file from the media browser.
        .map(|stem| stem.to_string_lossy().trim_start_matches('.').to_string())
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| "file".to_string());
    let mut name = format!("{stem}.{extension}");
    let mut copy = 1;

    while fs::try_exists(directory.join(&name)).await? {
        copy += 1;
        name = format!("{stem}-{copy}.{extension}");
    }

    let path = directory.join(&name);

    fs::write(&path, content).await?;

    if !is_readable(&path, kind).await {
        let _ = fs::remove_file(&path).await;

        return Err(ServiceError::BadRequest(
            "the file could not be read; it may be damaged".to_string(),
        ));
    }

    Ok(format!("{folder}/{name}"))
}

/// Whether a stored file really is what its name says: a picture with a size
/// or audio with a sample rate. The name alone proves nothing.
async fn is_readable(path: &Path, kind: AssetKind) -> bool {
    let Ok(probe) = probe_media(path).await else {
        return false;
    };

    match kind {
        AssetKind::Image => probe.video.iter().any(|stream| {
            stream.width.is_some_and(|width| width > 0)
                && stream.height.is_some_and(|height| height > 0)
        }),
        AssetKind::Voice | AssetKind::Music | AssetKind::Sample => probe
            .audio
            .iter()
            .any(|stream| stream.sample_rate.is_some_and(|rate| rate > 0)),
    }
}

/// Removes the pictures and spoken tracks of a project. Its rendered video
/// stays: it is a media file of the channel and may be in use by playlists.
pub async fn remove_project_files(root: &Path, project_id: i32) -> Result<(), ServiceError> {
    let (directory, _, _) = norm_abs_path(root, &project_folder(project_id))?;

    match fs::remove_dir_all(&directory).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// Length of a media file in seconds.
pub async fn media_seconds(path: &Path) -> Option<f64> {
    probe_media(path).await.ok()?.format.duration
}

fn ffmpeg_program() -> Result<PathBuf, ServiceError> {
    find_program("ffmpeg").ok_or_else(|| {
        ServiceError::ServiceUnavailable("ffmpeg was not found on this server".to_string())
    })
}

/// Prepares the pictures of a project for a model: small JPEG copies.
pub async fn pictures_for_model(
    root: &Path,
    images: &[String],
) -> Result<Vec<ChatImage>, ServiceError> {
    let ffmpeg = ffmpeg_program()?;
    let mut pictures = Vec::with_capacity(images.len());

    for image in images {
        let path = stored_file(root, image)?;
        let scale = format!(
            "scale='min({MODEL_PICTURE_SIZE},iw)':'min({MODEL_PICTURE_SIZE},ih)'\
             :force_original_aspect_ratio=decrease"
        );
        let run = Command::new(&ffmpeg)
            .args(["-hide_banner", "-nostdin", "-loglevel", "error", "-i"])
            .arg(&path)
            .args(["-vf", &scale, "-frames:v", "1", "-q:v", "5"])
            .args(["-f", "image2pipe", "-c:v", "mjpeg", "pipe:1"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output();
        let output = timeout(PICTURE_TIMEOUT, run)
            .await
            .map_err(|_| ServiceError::BadRequest(format!("reading {image} took too long")))??;

        if !output.status.success() || output.stdout.is_empty() {
            return Err(ServiceError::BadRequest(format!(
                "the picture could not be read: {image}"
            )));
        }

        pictures.push(ChatImage {
            media_type: "image/jpeg".to_string(),
            data: STANDARD.encode(&output.stdout),
        });
    }

    Ok(pictures)
}

pub fn render_status(channel_id: i32, project_id: i32) -> RenderStatus {
    RENDERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&(channel_id, project_id))
        .cloned()
        .unwrap_or_default()
}

/// Drops the render status of a project that is new or was deleted, so it
/// never shows the status of another project that had its id.
pub fn forget_render(channel_id: i32, project_id: i32) {
    RENDERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&(channel_id, project_id));
}

fn set_render_status(channel_id: i32, project_id: i32, status: RenderStatus) {
    RENDERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert((channel_id, project_id), status);
}

/// Marks the project as rendering unless its channel already renders a video.
/// One render at a time leaves the processor to the channel that is on air.
fn claim_render(channel_id: i32, project_id: i32, stage: &str) -> Result<(), ServiceError> {
    let mut renders = RENDERS.lock().unwrap_or_else(PoisonError::into_inner);
    let busy = renders.iter().any(|((channel, _), status)| {
        *channel == channel_id && status.state == RenderState::Rendering
    });

    if busy {
        return Err(ServiceError::Conflict(
            "this channel is already rendering a video; wait for it to finish".to_string(),
        ));
    }

    renders.insert(
        (channel_id, project_id),
        RenderStatus {
            state: RenderState::Rendering,
            stage: stage.to_string(),
            ..RenderStatus::default()
        },
    );

    Ok(())
}

fn font_family() -> String {
    let families = available_font_families();

    if families.iter().any(|family| family == PREFERRED_FONT) {
        return PREFERRED_FONT.to_string();
    }

    families
        .into_iter()
        .next()
        .unwrap_or_else(|| "Sans".to_string())
}

/// Whether a file of a project is a video clip rather than a still picture.
pub fn is_clip(path: &str) -> bool {
    file_extension(Path::new(path)).is_some_and(|extension| extension.eq_ignore_ascii_case("mp4"))
}

/// Describes the video of a project for the engine. Every file the project
/// names must exist below the storage.
pub fn slideshow_spec(
    project: &VideoProject,
    root: &Path,
    format: RenderFormat,
    output: PathBuf,
) -> Result<SlideshowSpec, ServiceError> {
    if project.scenes.is_empty() {
        return Err(ServiceError::BadRequest(
            "the video has no scenes yet".to_string(),
        ));
    }

    let mut slides = Vec::with_capacity(project.scenes.len());

    for scene in project.scenes.iter() {
        let text = scene.text.trim();
        let color = scene.color().unwrap_or((255, 255, 255));

        slides.push(Slide {
            image: stored_file(root, &scene.image)?,
            clip: is_clip(&scene.image),
            seconds: scene.seconds,
            motion: match scene.motion {
                SceneMotion::None => SlideMotion::None,
                SceneMotion::ZoomIn => SlideMotion::ZoomIn,
                SceneMotion::ZoomOut => SlideMotion::ZoomOut,
                SceneMotion::PanLeft => SlideMotion::PanLeft,
                SceneMotion::PanRight => SlideMotion::PanRight,
            },
            transition: match scene.transition {
                SceneTransition::Cut => SlideTransition::Cut,
                SceneTransition::Fade => SlideTransition::Fade,
                SceneTransition::Slide => SlideTransition::Slide,
                SceneTransition::Wipe => SlideTransition::Wipe,
                SceneTransition::Zoom => SlideTransition::Zoom,
            },
            text: (!text.is_empty()).then(|| SlideText {
                content: text.to_string(),
                position: match scene.text_position {
                    SceneTextPosition::Top => SlideTextPosition::Top,
                    SceneTextPosition::Center => SlideTextPosition::Center,
                    SceneTextPosition::Bottom => SlideTextPosition::Bottom,
                },
                size: match scene.text_size {
                    SceneTextSize::Small => SlideTextSize::Small,
                    SceneTextSize::Medium => SlideTextSize::Medium,
                    SceneTextSize::Large => SlideTextSize::Large,
                },
                color,
                boxed: scene.text_boxed,
            }),
        });
    }

    let audio_file = |relative: &str| -> Result<Option<PathBuf>, ServiceError> {
        if relative.is_empty() {
            return Ok(None);
        }

        stored_file(root, relative).map(Some)
    };

    Ok(SlideshowSpec {
        width: format.width,
        height: format.height,
        fps: format.fps,
        slides,
        transition_seconds: TRANSITION_SECONDS,
        audio: SlideshowAudio {
            voice: audio_file(&project.audio.voice_file)?,
            music: audio_file(&project.audio.music)?,
            music_volume: project.audio.music_volume,
        },
        font_family: font_family(),
        loudness_target_lufs: Some(format.loudness_target_lufs),
        true_peak_ceiling_dbtp: format.true_peak_ceiling_dbtp,
        output,
    })
}

/// Path of the rendered video of a project below the storage. Two projects
/// with the same name do not share a file.
async fn output_path(pool: &SqlitePool, project: &VideoProject) -> Result<String, ServiceError> {
    let name = sanitize(project.name.trim());
    let name = if name.is_empty() { "video" } else { &name };
    let path = format!("{VIDEO_FOLDER}/{name}.mp4");
    let taken = handles::select_video_projects(pool, project.channel_id)
        .await?
        .iter()
        .any(|other| other.id != project.id && other.output == path);

    if taken {
        return Ok(format!("{VIDEO_FOLDER}/{name}-{}.mp4", project.id));
    }

    Ok(path)
}

/// Starts rendering a project in the background. `render_status` tells how
/// far it is; the finished file is stored as the output of the project.
pub async fn start_render(
    pool: SqlitePool,
    root: PathBuf,
    format: RenderFormat,
    project: VideoProject,
) -> Result<(), ServiceError> {
    let ffmpeg = ffmpeg_program()?;
    let relative_output = output_path(&pool, &project).await?;
    let (output, _, _) = norm_abs_path(&root, &relative_output)?;
    // The video is written beside its final place and moved there when it is
    // complete, so a playout never reads a half-written file and a video that
    // is on air is replaced in one step.
    let unfinished = output.with_extension(format!("{}.part", Uuid::new_v4().simple()));
    let work_dir = env::temp_dir().join(format!("ffplayout-video-{}", Uuid::new_v4().simple()));
    let spec = slideshow_spec(&project, &root, format, unfinished.clone())?;
    let command = spec
        .command(&work_dir)
        .map_err(|error| ServiceError::BadRequest(error.to_string()))?;
    let (channel_id, project_id) = (project.channel_id, project.id);

    claim_render(channel_id, project_id, STAGE_VIDEO)?;

    tokio::spawn(async move {
        let result = render(&ffmpeg, &command, &work_dir, &unfinished, |progress| {
            set_render_status(
                channel_id,
                project_id,
                RenderStatus {
                    state: RenderState::Rendering,
                    stage: STAGE_VIDEO.to_string(),
                    progress,
                    error: String::new(),
                },
            );
        })
        .await;
        let result = match result {
            Ok(()) => publish(&pool, &project, &unfinished, &output, &relative_output).await,
            Err(error) => Err(error),
        };

        let _ = fs::remove_dir_all(&work_dir).await;
        let _ = fs::remove_file(&unfinished).await;

        finish_job(channel_id, project_id, STAGE_VIDEO, result);
    });

    Ok(())
}

/// Stores how a background job of a project ended.
fn finish_job(channel_id: i32, project_id: i32, stage: &str, result: Result<(), String>) {
    let status = match result {
        Ok(()) => RenderStatus {
            state: RenderState::Done,
            stage: stage.to_string(),
            progress: 1.0,
            error: String::new(),
        },
        Err(error) => {
            error!(
                "Making the {stage} of video project {project_id} of channel {channel_id} failed: {error}"
            );

            RenderStatus {
                state: RenderState::Failed,
                stage: stage.to_string(),
                progress: 0.0,
                error,
            }
        }
    };

    set_render_status(channel_id, project_id, status);
}

/// File name prefix of clips the generator had filmed.
pub const GENERATED_PREFIX: &str = "generated-";

/// The services a video made of generated clips uses.
#[derive(Clone, Debug)]
pub struct ClipServices {
    pub video: AiService,
    /// Plans the clips, writes the narration and turns wishes into changes;
    /// without it every clip is ordered with the words of the author.
    pub script: Option<AiService>,
    pub endpoints: AiEndpoints,
    pub patience: ClipPatience,
}

/// What is to be filmed for a project.
#[derive(Clone, Debug, PartialEq)]
pub enum ClipJob {
    /// The whole video, from the description of the project. Replaces all
    /// scenes.
    Whole { narration: bool },
    /// One clip from a description: a new scene at `position`, or in place
    /// of the scene there. `seconds` is the wanted length of the clip.
    Scene {
        prompt: String,
        position: usize,
        replace: bool,
        seconds: Option<f64>,
    },
    /// What a wish of the author needs: an AI service decides which scenes
    /// stay and which clips are filmed.
    Wish { wish: String },
}

/// Number of clips that fill a video, and the length to order each in.
pub fn clip_plan(seconds: f64, clip_seconds: Option<u32>) -> (usize, f64) {
    let each = f64::from(clip_seconds.unwrap_or(DEFAULT_CLIP_SECONDS));
    let count = ((seconds / each).ceil() as usize).clamp(1, MAX_CLIPS);

    (count, each)
}

/// Starts filming for a project in the background. `render_status` tells
/// how far it is, with the stage `clips`. The finished clips are scenes of
/// the project; rendering the video is a separate step, so a narration can
/// be spoken in between.
pub async fn start_clips(
    pool: SqlitePool,
    root: PathBuf,
    format: RenderFormat,
    project: VideoProject,
    services: ClipServices,
    job: ClipJob,
) -> Result<(), ServiceError> {
    ffmpeg_program()?;

    let scenes = project.scenes.len();

    match &job {
        ClipJob::Whole { .. } if project.briefing.trim().is_empty() => {
            return Err(ServiceError::BadRequest(
                "describe what the video shows first".to_string(),
            ));
        }
        ClipJob::Scene { prompt, .. } if prompt.trim().is_empty() => {
            return Err(ServiceError::BadRequest(
                "describe what the scene shows first".to_string(),
            ));
        }
        ClipJob::Scene {
            position, replace, ..
        } if (*replace && *position >= scenes) || *position > scenes => {
            return Err(ServiceError::BadRequest(
                "the video has no such scene".to_string(),
            ));
        }
        ClipJob::Scene { replace: false, .. } if scenes >= MAX_SCENES => {
            return Err(ServiceError::BadRequest(format!(
                "a video has at most {MAX_SCENES} scenes"
            )));
        }
        ClipJob::Wish { wish } if wish.trim().is_empty() || scenes == 0 => {
            return Err(ServiceError::BadRequest(
                "say what to change in the video first".to_string(),
            ));
        }
        ClipJob::Wish { .. } if services.script.is_none() => {
            return Err(ServiceError::BadRequest(
                "changing a video by a wish needs the AI service for the script".to_string(),
            ));
        }
        _ => {}
    }

    let (channel_id, project_id) = (project.channel_id, project.id);

    claim_render(channel_id, project_id, STAGE_CLIPS)?;

    tokio::spawn(async move {
        let result = make_clips(&pool, &root, format, project, &services, job)
            .await
            .map_err(|error| error.to_string());

        finish_job(channel_id, project_id, STAGE_CLIPS, result);
    });

    Ok(())
}

/// The reference pictures of a project as data URLs for the video model.
/// A large picture is sent as a smaller copy.
async fn reference_urls(root: &Path, images: &[String]) -> Result<Vec<String>, ServiceError> {
    let mut urls = Vec::new();

    for image in images.iter().take(MAX_REFERENCES) {
        let path = stored_file(root, image)?;
        let size = fs::metadata(&path).await?.len();
        let media_type = match file_extension(&path).map(str::to_lowercase).as_deref() {
            Some("png") => Some("image/png"),
            Some("jpg" | "jpeg") => Some("image/jpeg"),
            Some("webp") => Some("image/webp"),
            _ => None,
        };

        // The original keeps a logo sharp and its transparency intact.
        if let Some(media_type) = media_type.filter(|_| size <= MAX_REFERENCE_BYTES) {
            let content = fs::read(&path).await?;

            urls.push(format!(
                "data:{media_type};base64,{}",
                STANDARD.encode(content)
            ));

            continue;
        }

        let copies = pictures_for_model(root, std::slice::from_ref(image)).await?;

        for copy in copies {
            urls.push(format!("data:{};base64,{}", copy.media_type, copy.data));
        }
    }

    Ok(urls)
}

/// Settles what is filmed and what stays, and the narration when the whole
/// video is planned with one.
async fn scene_plan(
    root: &Path,
    project: &VideoProject,
    services: &ClipServices,
    job: &ClipJob,
    clip_seconds: Option<u32>,
) -> Result<(Vec<ScenePlan>, Option<String>), ServiceError> {
    let existing = project.scenes.len();

    match job {
        ClipJob::Whole { narration } => {
            let (count, _) = clip_plan(project.seconds, clip_seconds);
            let plan = match &services.script {
                Some(script) => {
                    let references = pictures_for_model(root, &project.images).await?;

                    write_shots(
                        script,
                        &services.endpoints,
                        &project.briefing,
                        &references,
                        count,
                        project.seconds,
                        *narration,
                    )
                    .await?
                }
                None => ShotPlan {
                    shots: vec![project.briefing.trim().to_string(); count],
                    narration: String::new(),
                },
            };
            let narration = Some(plan.narration).filter(|text| !text.is_empty());

            Ok((
                plan.shots.into_iter().map(ScenePlan::Film).collect(),
                narration,
            ))
        }
        ClipJob::Scene {
            prompt,
            position,
            replace,
            ..
        } => {
            let mut plan: Vec<ScenePlan> = (0..existing).map(ScenePlan::Keep).collect();
            let film = ScenePlan::Film(prompt.trim().to_string());

            if *replace {
                plan[*position] = film;
            } else {
                plan.insert(*position, film);
            }

            Ok((plan, None))
        }
        ClipJob::Wish { wish } => {
            let script = services.script.as_ref().ok_or_else(|| {
                ServiceError::BadRequest("the AI service for the script is not set up".to_string())
            })?;
            let references = pictures_for_model(root, &project.images).await?;
            let described: Vec<String> = project
                .scenes
                .iter()
                .map(|scene| scene.prompt.clone())
                .collect();
            let plan = revise_shots(
                script,
                &services.endpoints,
                &project.briefing,
                &described,
                wish,
                &references,
                RevisionLimits {
                    new_clips: MAX_CLIPS,
                    scenes: MAX_SCENES,
                },
            )
            .await?;

            Ok((plan, None))
        }
    }
}

async fn make_clips(
    pool: &SqlitePool,
    root: &Path,
    format: RenderFormat,
    mut project: VideoProject,
    services: &ClipServices,
    job: ClipJob,
) -> Result<(), ServiceError> {
    let (channel_id, project_id) = (project.channel_id, project.id);
    let model = clip_model(&services.video, &services.endpoints).await?;
    let wanted_seconds = match &job {
        ClipJob::Scene {
            seconds: Some(seconds),
            ..
        } => *seconds,
        ClipJob::Whole { .. } => project.seconds,
        // A new scene is as long as the model likes to film, like the others.
        _ => f64::from(model.longest().unwrap_or(DEFAULT_CLIP_SECONDS)),
    };
    let clip_seconds = model.duration_for(wanted_seconds);
    let each = f64::from(clip_seconds.unwrap_or(DEFAULT_CLIP_SECONDS));
    let (plan, narration) = scene_plan(root, &project, services, &job, clip_seconds).await?;
    let to_film = plan
        .iter()
        .filter(|scene| matches!(scene, ScenePlan::Film(_)))
        .count();
    let references = reference_urls(root, &project.images).await?;
    let aspect_ratio = if format.width * 5 > format.height * 6 {
        "16:9"
    } else if format.height * 5 > format.width * 6 {
        "9:16"
    } else {
        "1:1"
    };
    let folder = project_folder(project_id);
    let (directory, _, _) = norm_abs_path(root, &folder)?;
    let report = |progress: f64| {
        set_render_status(
            channel_id,
            project_id,
            RenderStatus {
                state: RenderState::Rendering,
                stage: STAGE_CLIPS.to_string(),
                progress: progress.clamp(0.0, 0.99),
                error: String::new(),
            },
        );
    };
    let mut scenes: Vec<VideoScene> = Vec::with_capacity(plan.len());
    let mut filmed = 0;

    fs::create_dir_all(&directory).await?;

    for scene in plan {
        let prompt = match scene {
            ScenePlan::Keep(index) => {
                scenes.push(project.scenes[index].clone());

                continue;
            }
            ScenePlan::Film(prompt) => prompt,
        };
        // Without reference pictures a clip starts from the last picture of
        // the scene before it, where the model can do that, so the clips
        // join without a jump. With references they keep the look instead.
        let first_frame = match scenes.last() {
            Some(before) if references.is_empty() && model.first_frame => {
                last_frame(&stored_file(root, &before.image)?).await
            }
            _ => None,
        };
        let request = ClipRequest {
            prompt: prompt.clone(),
            seconds: clip_seconds,
            aspect_ratio: aspect_ratio.to_string(),
            first_frame,
            references: references.clone(),
        };
        let clip = generate_clip(
            &services.video,
            &services.endpoints,
            &model,
            &request,
            services.patience,
            |progress| report((filmed as f64 + progress) / to_film as f64),
        )
        .await?;
        // The clip is paid for from here on, whatever happens to it next.
        let estimate = model.price_per_second.map(|price| price * each);

        handles::insert_video_cost(
            pool,
            channel_id,
            project_id,
            &services.video.model,
            each,
            clip.cost.or(estimate).unwrap_or(0.0),
            clip.cost.is_none(),
        )
        .await?;

        let name = format!("{GENERATED_PREFIX}{}.mp4", Uuid::new_v4().simple());
        let path = directory.join(&name);

        fs::write(&path, &clip.video).await?;

        if !is_readable(&path, AssetKind::Image).await {
            let _ = fs::remove_file(&path).await;

            return Err(ServiceError::ServiceUnavailable(
                "the provider returned a clip that cannot be played".to_string(),
            ));
        }

        // The clip can turn out shorter or longer than ordered.
        let seconds = media_seconds(&path).await.filter(|seconds| *seconds >= 0.5);

        scenes.push(VideoScene {
            image: format!("{folder}/{name}"),
            prompt,
            seconds: seconds.unwrap_or(each),
            motion: SceneMotion::None,
            transition: SceneTransition::Cut,
            ..VideoScene::default()
        });
        filmed += 1;
        report(filmed as f64 / to_film as f64);

        // Each finished clip is stored with the project at once: when a later
        // clip fails, the ones that were paid for are not lost.
        let mut partial = project.clone();

        if matches!(job, ClipJob::Whole { .. }) {
            partial.scenes.0.clone_from(&scenes);
            store_scenes(pool, partial).await?;
        }
    }

    let replaced: Vec<String> = project
        .scenes
        .iter()
        .map(|scene| scene.image.clone())
        .filter(|clip| !scenes.iter().any(|scene| &scene.image == clip))
        .collect();

    project.scenes.0 = scenes;

    if let Some(narration) = narration {
        project.audio.narration = narration;
    }

    store_scenes(pool, project).await?;

    for clip in replaced.iter().filter(|clip| is_generated_clip(clip)) {
        if let Ok(path) = stored_file(root, clip) {
            let _ = fs::remove_file(path).await;
        }
    }

    Ok(())
}

/// Stores the scenes of a project; the video is as long as its scenes.
async fn store_scenes(pool: &SqlitePool, mut project: VideoProject) -> Result<(), ServiceError> {
    project.seconds = project
        .scenes
        .iter()
        .map(|scene| scene.seconds)
        .sum::<f64>()
        .clamp(MIN_VIDEO_SECONDS, MAX_VIDEO_SECONDS);
    project.validate().map_err(ServiceError::BadRequest)?;

    let (channel_id, project_id) = (project.channel_id, project.id);

    handles::update_video_project(pool, channel_id, project_id, project)
        .await?
        .ok_or_else(|| ServiceError::NotFound("the video project was deleted".to_string()))?;

    Ok(())
}

/// Whether a path names a clip the generator had filmed for a project.
fn is_generated_clip(path: &str) -> bool {
    let name = Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();

    name.starts_with(GENERATED_PREFIX) && is_clip(path)
}

/// The last picture of a clip as a data URL, for the next clip to start
/// from. Without it the next clip simply starts on its own.
async fn last_frame(clip: &Path) -> Option<String> {
    let ffmpeg = ffmpeg_program().ok()?;
    let run = Command::new(&ffmpeg)
        .args(["-hide_banner", "-nostdin", "-loglevel", "error"])
        .args(["-sseof", "-0.5", "-i"])
        .arg(clip)
        // Every picture of the last half second replaces the one before, so
        // the last one remains.
        .args([
            "-update",
            "1",
            "-q:v",
            "3",
            "-f",
            "image2pipe",
            "-c:v",
            "mjpeg",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = timeout(PICTURE_TIMEOUT, run).await.ok()?.ok()?;

    // The pipe holds several pictures one after the other; the last one
    // starts at the last JPEG marker.
    let start = output
        .stdout
        .windows(3)
        .rposition(|bytes| bytes == [0xff, 0xd8, 0xff])?;

    Some(format!(
        "data:image/jpeg;base64,{}",
        STANDARD.encode(&output.stdout[start..])
    ))
}

/// Moves a finished render to its place and stores it with the project.
async fn publish(
    pool: &SqlitePool,
    project: &VideoProject,
    unfinished: &Path,
    output: &Path,
    relative_output: &str,
) -> Result<(), String> {
    fs::rename(unfinished, output)
        .await
        .map_err(|error| format!("the video could not be stored: {error}"))?;
    handles::update_video_project_output(pool, project.channel_id, project.id, relative_output)
        .await
        .map_err(|error| error.to_string())?;

    Ok(())
}

/// Runs FFmpeg and reports the share of the video that is finished.
async fn render(
    ffmpeg: &Path,
    command: &SlideshowCommand,
    work_dir: &Path,
    unfinished: &Path,
    on_progress: impl Fn(f64),
) -> Result<(), String> {
    // The texts of a video may be confidential until it is published.
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(work_dir)
        .map_err(|error| format!("no working folder: {error}"))?;

    for (path, content) in &command.text_files {
        fs::write(path, content)
            .await
            .map_err(|error| format!("no working file: {error}"))?;
    }

    if let Some(directory) = unfinished.parent() {
        fs::create_dir_all(directory)
            .await
            .map_err(|error| format!("the video folder could not be created: {error}"))?;
    }

    // A lower priority keeps the processor free for the channels on air.
    let mut process = match find_program("nice") {
        Some(nice) => {
            let mut process = Command::new(nice);

            process.args(["-n", "10"]).arg(ffmpeg);

            process
        }
        None => Command::new(ffmpeg),
    };
    let mut child = process
        .args(&command.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| format!("ffmpeg could not be started: {error}"))?;
    let stdout = child.stdout.take().ok_or("ffmpeg has no output")?;
    let mut stderr = child.stderr.take().ok_or("ffmpeg has no error output")?;
    let errors = tokio::spawn(async move {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text).await;

        text
    });
    let seconds = command.seconds;
    let run = async {
        let mut lines = BufReader::new(stdout).lines();

        while let Ok(Some(line)) = lines.next_line().await {
            if let Some(finished) = slideshow_progress_seconds(&line) {
                on_progress((finished / seconds).clamp(0.0, 0.99));
            }
        }

        child.wait().await
    };
    let status = timeout(RENDER_TIMEOUT, run)
        .await
        .map_err(|_| "rendering took too long and was stopped".to_string())?
        .map_err(|error| format!("ffmpeg stopped unexpectedly: {error}"))?;

    if status.success() {
        return Ok(());
    }

    let errors = errors.await.unwrap_or_default();
    let tail: String = errors
        .trim()
        .chars()
        .rev()
        .take(MAX_RENDER_ERROR_LENGTH)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();

    Err(format!("ffmpeg could not render the video: {tail}"))
}

#[cfg(test)]
mod tests {
    use sqlx::types::Json;

    use super::*;
    use crate::db::models::{VideoAudio, VideoScene};

    fn storage() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests_assets/storage")
    }

    fn format() -> RenderFormat {
        RenderFormat {
            width: 320,
            height: 180,
            fps: 25,
            loudness_target_lufs: -23.0,
            true_peak_ceiling_dbtp: -2.0,
        }
    }

    fn project() -> VideoProject {
        VideoProject {
            id: 7,
            name: "Promoção".to_string(),
            seconds: 6.0,
            scenes: Json(vec![VideoScene {
                image: "media_images/lower-third.png".to_string(),
                seconds: 6.0,
                text: " R$ 79,90 ".to_string(),
                text_color: "#ffdc00".to_string(),
                ..VideoScene::default()
            }]),
            ..VideoProject::default()
        }
    }

    #[test]
    fn project_becomes_a_slideshow_in_the_format_of_the_channel() {
        let spec = slideshow_spec(&project(), &storage(), format(), "/tmp/out.mp4".into()).unwrap();
        let text = spec.slides[0].text.as_ref().unwrap();

        assert_eq!((spec.width, spec.height, spec.fps), (320, 180, 25));
        assert_eq!(spec.loudness_target_lufs, Some(-23.0));
        assert_eq!(text.content, "R$ 79,90");
        assert_eq!(text.color, (255, 220, 0));
        assert!(
            spec.slides[0]
                .image
                .ends_with("media_images/lower-third.png")
        );
        assert!(spec.audio.voice.is_none());
    }

    #[test]
    fn missing_files_and_empty_projects_are_reported() {
        let mut missing = project();

        missing.scenes[0].image = "media_images/none.png".to_string();

        assert!(slideshow_spec(&missing, &storage(), format(), "/tmp/out.mp4".into()).is_err());

        let mut no_music = project();

        no_music.audio = Json(VideoAudio {
            music: "none.mp3".to_string(),
            ..VideoAudio::default()
        });

        assert!(slideshow_spec(&no_music, &storage(), format(), "/tmp/out.mp4".into()).is_err());

        let mut empty = project();

        empty.scenes.clear();

        assert!(slideshow_spec(&empty, &storage(), format(), "/tmp/out.mp4".into()).is_err());
    }

    #[test]
    fn a_channel_renders_one_video_at_a_time() {
        // Channel ids no other test uses keep this test independent.
        claim_render(9_001, 1, STAGE_VIDEO).unwrap();

        assert!(claim_render(9_001, 2, STAGE_CLIPS).is_err());
        assert!(claim_render(9_002, 1, STAGE_VIDEO).is_ok());
        assert_eq!(render_status(9_001, 1).state, RenderState::Rendering);
        assert_eq!(render_status(9_001, 2).state, RenderState::Idle);

        set_render_status(9_001, 1, RenderStatus::default());

        assert!(claim_render(9_001, 2, STAGE_CLIPS).is_ok());
        assert_eq!(render_status(9_001, 2).stage, "clips");
        assert_eq!(clip_plan(30.0, Some(8)), (4, 8.0));
        assert_eq!(clip_plan(5.0, Some(8)), (1, 8.0));
        assert_eq!(clip_plan(600.0, Some(4)), (MAX_CLIPS, 4.0));
        assert_eq!(clip_plan(16.0, None), (2, 8.0));
    }

    #[tokio::test]
    async fn clips_are_filmed_kept_and_paid_for_scene_by_scene() {
        use axum::http::StatusCode;
        use serde_json::{Value, json};
        use sqlx::sqlite::SqlitePoolOptions;

        use crate::{
            db::models::AiProvider,
            utils::ai::test_server::{Reply, TestServer},
        };

        let root = env::temp_dir().join(format!("ffplayout-video-clips-{}", Uuid::new_v4()));
        let sample = root.join("sample.mp4");

        fs::create_dir_all(&root).await.unwrap();

        let made = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .args(["testsrc2=s=160x90:r=24:d=2", "-pix_fmt", "yuv420p"])
            .arg(&sample)
            .status()
            .await
            .unwrap();

        assert!(made.success());

        let models = Reply::json(
            json!({"data": [{"id": "maker/video-1", "supported_durations": [4],
            "supported_aspect_ratios": ["16:9"], "supported_frame_images": ["first_frame"],
            "pricing_skus": {"duration_seconds_without_audio": "0.25"}}]}),
        );
        let job = Reply::json(json!({"id": "job", "polling_url": "{origin}/videos/job"}));
        let done = Reply::json(json!({"status": "completed", "usage": {"cost": 0.9},
            "unsigned_urls": ["{origin}/videos/job/content?index=0"]}));
        // The provider names no cost for this clip.
        let done_unpriced = Reply::json(json!({"status": "completed",
            "unsigned_urls": ["{origin}/videos/job/content?index=0"]}));
        let clip = Reply {
            status: StatusCode::OK,
            content_type: "video/mp4",
            body: fs::read(&sample).await.unwrap(),
        };
        let server = TestServer::start(vec![
            // The whole video: two clips.
            models.clone(),
            job.clone(),
            done.clone(),
            clip.clone(),
            job.clone(),
            done.clone(),
            clip.clone(),
            // One more scene, with a reference picture.
            models,
            job,
            done_unpriced,
            clip,
        ])
        .await;
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();

        handles::db_migrate(&pool).await.unwrap();

        let stored = handles::insert_video_project(
            &pool,
            VideoProject {
                name: "Macaco no NOC".to_string(),
                seconds: 7.0,
                briefing: "um macaco monitorando a rede".to_string(),
                ..VideoProject::default()
            },
        )
        .await
        .unwrap();
        let (channel, id) = (stored.channel_id, stored.id);
        let services = ClipServices {
            video: AiService {
                provider: AiProvider::Openrouter,
                model: "maker/video-1".to_string(),
                key: "secret".to_string(),
            },
            script: None,
            endpoints: server.endpoints.clone(),
            patience: ClipPatience {
                poll_every: Duration::from_millis(5),
                give_up_after: Duration::from_secs(10),
            },
        };

        make_clips(
            &pool,
            &root,
            format(),
            stored,
            &services,
            ClipJob::Whole { narration: true },
        )
        .await
        .unwrap();

        let mut project = handles::select_video_project(&pool, channel, id)
            .await
            .unwrap()
            .unwrap();
        let requests = server.requests();
        let first: Value = serde_json::from_str(&requests[1].body).unwrap();
        let second: Value = serde_json::from_str(&requests[4].body).unwrap();
        let first_clip = project.scenes[0].image.clone();

        // Seven seconds need two clips; each is as long as it turned out.
        assert_eq!(project.scenes.len(), 2);
        assert_eq!(project.scenes[0].seconds, 2.0);
        assert_eq!(project.seconds, 4.0);
        assert_eq!(project.scenes[0].prompt, "um macaco monitorando a rede");
        assert!(project.images.is_empty());
        assert!(root.join(&first_clip).is_file());
        assert_eq!(first["duration"], 4);
        assert!(first.get("frame_images").is_none());
        assert!(first.get("input_references").is_none());
        // The second clip starts from the last picture of the first.
        assert!(
            second["frame_images"][0]["image_url"]["url"]
                .as_str()
                .unwrap()
                .starts_with("data:image/jpeg;base64,/9j/")
        );

        // A logo is added, and a new scene replaces the first one.
        let logo = fs::read(storage().join("media_images/lower-third.png"))
            .await
            .unwrap();

        project.images.0 = vec![
            store_asset(&root, id, AssetKind::Image, "logo.png", &logo)
                .await
                .unwrap(),
        ];

        make_clips(
            &pool,
            &root,
            format(),
            project,
            &services,
            ClipJob::Scene {
                prompt: " o macaco aponta para o logo ".to_string(),
                position: 0,
                replace: true,
                seconds: Some(4.0),
            },
        )
        .await
        .unwrap();

        let project = handles::select_video_project(&pool, channel, id)
            .await
            .unwrap()
            .unwrap();
        let requests = server.requests();
        let third: Value = serde_json::from_str(&requests[8].body).unwrap();
        let costs = handles::select_video_costs(&pool, channel).await.unwrap();
        let estimated: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM video_costs WHERE estimated = 1")
                .fetch_one(&pool)
                .await
                .unwrap();

        assert_eq!(project.scenes.len(), 2);
        assert_eq!(project.scenes[0].prompt, "o macaco aponta para o logo");
        assert_eq!(project.scenes[1].prompt, "um macaco monitorando a rede");
        // The replaced clip is gone, the kept one was not filmed again.
        assert!(!root.join(&first_clip).exists());
        assert_eq!(requests.len(), 11);
        assert!(
            third["input_references"][0]["image_url"]["url"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
        // With references the look comes from them, not from a first picture.
        assert!(third.get("frame_images").is_none());
        // Two clips at the price the provider named, one at its list price.
        assert_eq!(costs.len(), 1);
        assert!((costs[0].cost - (0.9 + 0.9 + 1.0)).abs() < 1e-9);
        assert_eq!(estimated, 1);
        assert!(
            (handles::select_video_cost_of_month(&pool, channel)
                .await
                .unwrap()
                - 2.8)
                .abs()
                < 1e-9
        );

        let spec = slideshow_spec(&project, &root, format(), root.join("out.mp4")).unwrap();

        assert!(spec.slides.iter().all(|slide| slide.clip));

        fs::remove_dir_all(&root).await.unwrap();
    }

    #[tokio::test]
    async fn unsupported_and_unreadable_files_are_refused() {
        let root = env::temp_dir().join(format!("ffplayout-video-assets-{}", Uuid::new_v4()));

        fs::create_dir_all(&root).await.unwrap();

        let wrong_type = store_asset(&root, 1, AssetKind::Image, "notes.txt", b"hello").await;
        let not_a_picture = store_asset(&root, 1, AssetKind::Image, "art.png", b"hello").await;
        let picture = fs::read(storage().join("media_images/lower-third.png"))
            .await
            .unwrap();
        let first = store_asset(&root, 1, AssetKind::Image, "../My Art.PNG", &picture)
            .await
            .unwrap();
        let second = store_asset(&root, 1, AssetKind::Image, "My Art.png", &picture)
            .await
            .unwrap();

        assert!(wrong_type.is_err());
        assert!(not_a_picture.is_err());
        assert_eq!(first, "video-generator/projects/1/My Art.png");
        assert_eq!(second, "video-generator/projects/1/My Art-2.png");
        assert!(is_generated_clip(
            "video-generator/projects/1/generated-ab12.mp4"
        ));
        assert!(!is_generated_clip("videos/programme.mp4"));
        assert!(!is_generated_clip(
            "video-generator/projects/1/generated-logo.png"
        ));
        assert!(root.join(&first).is_file());

        let sound = fs::read(storage().join("media_mix/audio.mp3"))
            .await
            .unwrap();
        let not_music = store_asset(&root, 1, AssetKind::Music, "Jingle.mp3", b"no sound").await;
        let music = store_asset(&root, 1, AssetKind::Music, "Jingle.mp3", &sound)
            .await
            .unwrap();

        // A file that only claims to be audio is refused.
        assert!(not_music.is_err());
        assert_eq!(music, "video-generator/music/Jingle.mp3");

        let sample = store_asset(&root, 1, AssetKind::Sample, "Locutor.mp3", &sound)
            .await
            .unwrap();
        let url = sample_data_url(&root, &sample).await.unwrap();

        assert_eq!(sample, "video-generator/voices/Locutor.mp3");
        assert_eq!(list_samples(&root).await.unwrap(), vec![sample]);
        // A WAV file starts with "RIFF", which is "UklGR" in base64.
        assert!(url.starts_with("data:audio/wav;base64,UklGR"));

        fs::write(root.join("video-generator/music/a-theme.WAV"), b"x")
            .await
            .unwrap();
        fs::write(root.join("video-generator/music/notes.txt"), b"x")
            .await
            .unwrap();

        assert_eq!(
            list_music(&root).await.unwrap(),
            vec![
                "video-generator/music/a-theme.WAV",
                "video-generator/music/Jingle.mp3"
            ]
        );

        remove_project_files(&root, 1).await.unwrap();

        assert!(!root.join("video-generator/projects/1").exists());
        // Music belongs to the channel, not to one project.
        assert!(root.join(&music).exists());

        fs::remove_dir_all(&root).await.unwrap();
    }
}
