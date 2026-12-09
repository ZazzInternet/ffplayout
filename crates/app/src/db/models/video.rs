use std::path::{Component, Path};

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, types::Json};

/// Folder below the storage of a channel that holds the rendered videos, and
/// the pictures and audio of their projects.
pub const VIDEO_FOLDER: &str = "video-generator";

const MAX_NAME_LENGTH: usize = 100;
const MAX_BRIEFING_LENGTH: usize = 4_000;
const MAX_NARRATION_LENGTH: usize = 4_000;
const MAX_SCENE_TEXT_LENGTH: usize = 200;
const MAX_PROMPT_LENGTH: usize = 2_000;
const MAX_PATH_LENGTH: usize = 1_000;
/// Most reference pictures of a video.
pub const MAX_VIDEO_IMAGES: usize = 4;
const MAX_SCENES: usize = 40;
pub const MIN_VIDEO_SECONDS: f64 = 1.0;
pub const MAX_VIDEO_SECONDS: f64 = 600.0;
pub const MIN_SCENE_SECONDS: f64 = 1.0;

/// A service that offers AI models.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProvider {
    Anthropic,
    Openai,
    Openrouter,
}

impl AiProvider {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "anthropic" => Some(Self::Anthropic),
            "openai" => Some(Self::Openai),
            "openrouter" => Some(Self::Openrouter),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::Openai => "openai",
            Self::Openrouter => "openrouter",
        }
    }

    /// Whether the provider turns text into speech.
    pub fn speaks(self) -> bool {
        matches!(self, Self::Openai | Self::Openrouter)
    }

    /// Whether the provider generates video clips through this application.
    pub fn films(self) -> bool {
        self == Self::Openrouter
    }
}

/// Keys and models of the AI services, as stored. The keys are secrets.
#[derive(Clone, Debug, Default, FromRow)]
pub struct AiSettings {
    pub anthropic_key: String,
    pub openai_key: String,
    pub openrouter_key: String,
    pub script_provider: String,
    pub script_model: String,
    pub voice_provider: String,
    pub voice_model: String,
    pub video_provider: String,
    pub video_model: String,
}

/// What the clips of a video have cost, in US dollars.
#[derive(Clone, Copy, Debug, Default, PartialEq, FromRow)]
pub struct VideoCost {
    pub project_id: i32,
    pub cost: f64,
}

/// A provider with the model and key to use for one function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiService {
    pub provider: AiProvider,
    pub model: String,
    pub key: String,
}

impl AiSettings {
    pub fn key(&self, provider: AiProvider) -> &str {
        match provider {
            AiProvider::Anthropic => &self.anthropic_key,
            AiProvider::Openai => &self.openai_key,
            AiProvider::Openrouter => &self.openrouter_key,
        }
    }

    /// The service that writes scripts, when it is fully configured.
    pub fn script_service(&self) -> Option<AiService> {
        self.service(&self.script_provider, &self.script_model)
    }

    /// The service that speaks narrations, when it is fully configured.
    pub fn voice_service(&self) -> Option<AiService> {
        self.service(&self.voice_provider, &self.voice_model)
            .filter(|service| service.provider.speaks())
    }

    /// The service that generates video clips, when it is fully configured.
    pub fn video_service(&self) -> Option<AiService> {
        self.service(&self.video_provider, &self.video_model)
            .filter(|service| service.provider.films())
    }

    fn service(&self, provider: &str, model: &str) -> Option<AiService> {
        let provider = AiProvider::parse(provider)?;
        let key = self.key(provider);

        if key.is_empty() || model.trim().is_empty() {
            return None;
        }

        Some(AiService {
            provider,
            model: model.trim().to_string(),
            key: key.to_string(),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SceneMotion {
    None,
    #[default]
    ZoomIn,
    ZoomOut,
    PanLeft,
    PanRight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SceneTransition {
    Cut,
    #[default]
    Fade,
    Slide,
    Wipe,
    Zoom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SceneTextPosition {
    Top,
    Center,
    #[default]
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SceneTextSize {
    Small,
    #[default]
    Medium,
    Large,
}

/// One picture of a video with the text shown on it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoScene {
    /// Path of the clip below the storage of the channel.
    pub image: String,
    /// What the clip was filmed from.
    pub prompt: String,
    pub seconds: f64,
    pub motion: SceneMotion,
    /// Transition from the scene before; the first scene has none.
    pub transition: SceneTransition,
    /// Text on the picture; empty for none.
    pub text: String,
    pub text_position: SceneTextPosition,
    pub text_size: SceneTextSize,
    /// Text colour as `#rrggbb`.
    pub text_color: String,
    /// Dark box behind the text instead of an outline.
    pub text_boxed: bool,
}

impl Default for VideoScene {
    fn default() -> Self {
        Self {
            image: String::new(),
            prompt: String::new(),
            seconds: 5.0,
            motion: SceneMotion::default(),
            transition: SceneTransition::default(),
            text: String::new(),
            text_position: SceneTextPosition::default(),
            text_size: SceneTextSize::default(),
            text_color: "#ffffff".to_string(),
            text_boxed: false,
        }
    }
}

impl VideoScene {
    /// The text colour as red, green and blue.
    pub fn color(&self) -> Option<(u8, u8, u8)> {
        let hex = self.text_color.strip_prefix('#')?;

        if hex.len() != 6 || !hex.is_ascii() {
            return None;
        }

        let channel = |start: usize| u8::from_str_radix(&hex[start..start + 2], 16).ok();

        Some((channel(0)?, channel(2)?, channel(4)?))
    }
}

/// Sound of a video: a spoken track, music, or both.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoAudio {
    /// Text of the narration an AI voice speaks.
    pub narration: String,
    /// Name of the AI voice.
    pub voice: String,
    /// Spoken track below the storage: a generated narration or an uploaded
    /// recording. Empty for none.
    pub voice_file: String,
    /// The narration text `voice_file` was generated from; empty when the
    /// file was uploaded. Tells whether the narration must be spoken again.
    pub spoken_narration: String,
    /// How the AI voice speaks: language, accent, tone. Empty for none.
    pub voice_style: String,
    /// Recording below the storage whose voice the narration is spoken
    /// with; empty to use the named voice.
    pub voice_sample: String,
    /// Voice, style and sample `voice_file` was spoken with. Tells whether
    /// the narration must be spoken again when one of them changes.
    pub spoken_as: String,
    /// Music below the storage; empty for none.
    pub music: String,
    /// Level of the music from 0.0 to 1.0.
    pub music_volume: f64,
}

impl VideoAudio {
    /// What the narration is spoken with, as stored in `spoken_as`.
    pub fn speaking(&self) -> String {
        format!(
            "{}\n{}\n{}",
            self.voice, self.voice_style, self.voice_sample
        )
    }
}

impl Default for VideoAudio {
    fn default() -> Self {
        Self {
            narration: String::new(),
            voice: String::new(),
            voice_file: String::new(),
            spoken_narration: String::new(),
            voice_style: String::new(),
            voice_sample: String::new(),
            spoken_as: String::new(),
            music: String::new(),
            music_volume: 0.5,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, FromRow)]
#[serde(default)]
pub struct VideoProject {
    pub id: i32,
    pub channel_id: i32,
    pub name: String,
    /// Length of the video in seconds.
    pub seconds: f64,
    pub briefing: String,
    /// Pictures of the project below the storage of the channel.
    pub images: Json<Vec<String>>,
    pub scenes: Json<Vec<VideoScene>>,
    pub audio: Json<VideoAudio>,
    /// Rendered file below the storage; empty before the first render.
    #[serde(skip_deserializing)]
    pub output: String,
    #[serde(skip_deserializing)]
    pub updated_at: String,
}

impl Default for VideoProject {
    fn default() -> Self {
        Self {
            id: 0,
            channel_id: 1,
            name: String::new(),
            seconds: 16.0,
            briefing: String::new(),
            images: Json(Vec::new()),
            scenes: Json(Vec::new()),
            audio: Json(VideoAudio::default()),
            output: String::new(),
            updated_at: String::new(),
        }
    }
}

impl VideoProject {
    /// Checks the project and brings it into its stored form: trimmed texts
    /// and scenes that fill the length of the video exactly.
    pub fn validate(&mut self) -> Result<(), String> {
        self.name = self.name.trim().to_string();

        if self.name.is_empty() || self.name.chars().count() > MAX_NAME_LENGTH {
            return Err(format!(
                "the name must have 1 to {MAX_NAME_LENGTH} characters"
            ));
        }

        if !self.seconds.is_finite()
            || !(MIN_VIDEO_SECONDS..=MAX_VIDEO_SECONDS).contains(&self.seconds)
        {
            return Err(format!(
                "the length must be between {MIN_VIDEO_SECONDS} and {MAX_VIDEO_SECONDS} seconds"
            ));
        }

        if self.briefing.chars().count() > MAX_BRIEFING_LENGTH {
            return Err(format!(
                "the description has more than {MAX_BRIEFING_LENGTH} characters"
            ));
        }

        if self.images.len() > MAX_VIDEO_IMAGES {
            return Err(format!("a video uses at most {MAX_VIDEO_IMAGES} pictures"));
        }

        if self.scenes.len() > MAX_SCENES {
            return Err(format!("a video has at most {MAX_SCENES} scenes"));
        }

        for image in self.images.iter() {
            validate_storage_path(image)?;
        }

        for (index, scene) in self.scenes.iter().enumerate() {
            validate_scene(scene).map_err(|error| format!("scene {}: {error}", index + 1))?;
        }

        validate_audio(&self.audio)?;
        self.fit_scenes();

        Ok(())
    }

    /// Stretches or shortens the scenes so that together they last as long
    /// as the video, keeping their proportions.
    pub fn fit_scenes(&mut self) {
        let total: f64 = self.scenes.iter().map(|scene| scene.seconds).sum();

        if self.scenes.is_empty() || total <= 0.0 {
            return;
        }

        let factor = self.seconds / total;

        for scene in self.scenes.iter_mut() {
            scene.seconds = (scene.seconds * factor * 1000.0).round() / 1000.0;
        }
    }
}

fn validate_scene(scene: &VideoScene) -> Result<(), String> {
    validate_storage_path(&scene.image)?;

    if scene.image.is_empty() {
        return Err("a picture is needed".to_string());
    }

    if !scene.seconds.is_finite() || scene.seconds <= 0.0 {
        return Err("the length must be positive".to_string());
    }

    if scene.prompt.chars().count() > MAX_PROMPT_LENGTH {
        return Err("the description is too long".to_string());
    }

    if scene.text.chars().count() > MAX_SCENE_TEXT_LENGTH {
        return Err(format!(
            "the text has more than {MAX_SCENE_TEXT_LENGTH} characters"
        ));
    }

    if scene.color().is_none() {
        return Err("the text colour must look like #ffffff".to_string());
    }

    Ok(())
}

fn validate_audio(audio: &VideoAudio) -> Result<(), String> {
    if audio.narration.chars().count() > MAX_NARRATION_LENGTH {
        return Err(format!(
            "the narration has more than {MAX_NARRATION_LENGTH} characters"
        ));
    }

    if audio.voice.len() > 100 {
        return Err("the voice name is too long".to_string());
    }

    if !audio.music_volume.is_finite() || !(0.0..=1.0).contains(&audio.music_volume) {
        return Err("the music level must be between 0 and 1".to_string());
    }

    if audio.voice_style.chars().count() > 500 || audio.spoken_as.len() > 2_000 {
        return Err("the speaking style is too long".to_string());
    }

    validate_storage_path(&audio.voice_sample)?;
    validate_storage_path(&audio.voice_file)?;
    validate_storage_path(&audio.music)
}

/// A stored path must stay below the storage. Where it points to is checked
/// again against the real storage root before a file is read.
fn validate_storage_path(path: &str) -> Result<(), String> {
    if path.len() > MAX_PATH_LENGTH {
        return Err("a file path is too long".to_string());
    }

    let escapes = Path::new(path)
        .components()
        .any(|component| !matches!(component, Component::Normal(_) | Component::CurDir));

    if escapes {
        return Err(format!("file path is not allowed: {path}"));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(seconds: f64) -> VideoScene {
        VideoScene {
            image: "video-generator/projects/1/art.png".to_string(),
            seconds,
            ..VideoScene::default()
        }
    }

    fn project() -> VideoProject {
        VideoProject {
            name: " Promoção da semana ".to_string(),
            seconds: 30.0,
            scenes: Json(vec![scene(1.0), scene(2.0)]),
            ..VideoProject::default()
        }
    }

    #[test]
    fn scenes_are_fitted_to_the_length_of_the_video() {
        let mut project = project();

        project.validate().unwrap();

        assert_eq!(project.name, "Promoção da semana");
        assert_eq!(project.scenes[0].seconds, 10.0);
        assert_eq!(project.scenes[1].seconds, 20.0);
    }

    #[test]
    fn paths_outside_the_storage_are_rejected() {
        for path in ["../secret.png", "/etc/passwd", "a/../../b.png"] {
            let mut project = project();

            project.scenes[0].image = path.to_string();

            assert!(project.validate().is_err(), "{path}");
        }

        let mut project = project();

        project.audio.music = "../music.mp3".to_string();

        assert!(project.validate().is_err());
    }

    #[test]
    fn invalid_values_are_rejected() {
        let mut unnamed = project();

        unnamed.name = "  ".to_string();

        assert!(unnamed.validate().is_err());

        let mut too_long = project();

        too_long.seconds = 5_000.0;

        assert!(too_long.validate().is_err());

        let mut bad_colour = project();

        bad_colour.scenes[0].text_color = "white".to_string();

        assert!(bad_colour.validate().is_err());
    }

    #[test]
    fn a_function_needs_provider_model_and_key() {
        let mut settings = AiSettings {
            anthropic_key: "key".to_string(),
            script_provider: "anthropic".to_string(),
            script_model: "claude".to_string(),
            voice_provider: "anthropic".to_string(),
            voice_model: "voice".to_string(),
            ..AiSettings::default()
        };

        assert_eq!(
            settings.script_service().unwrap().provider,
            AiProvider::Anthropic
        );
        // Anthropic offers no speech.
        assert!(settings.voice_service().is_none());

        settings.script_model.clear();

        assert!(settings.script_service().is_none());

        settings.voice_provider = "openrouter".to_string();

        assert!(settings.voice_service().is_none());

        settings.openrouter_key = "key".to_string();

        assert!(settings.voice_service().is_some());
    }

    #[test]
    fn colours_are_read_from_hex() {
        let mut scene = scene(1.0);

        scene.text_color = "#ffdc00".to_string();

        assert_eq!(scene.color(), Some((255, 220, 0)));
    }
}
