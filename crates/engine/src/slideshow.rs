//! Builds the FFmpeg command that renders still images, text and audio into
//! one video file.
//!
//! This module only describes the work: it returns the arguments and the text
//! files of one `ffmpeg` run. Running the process and following its progress
//! belongs to the caller.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

use anyhow::{Result, bail};

/// How far a picture grows or travels during its scene, as a share of its size.
const MOTION_AMOUNT: f64 = 0.08;
/// Seconds a text needs to appear and to disappear.
const TEXT_FADE_SECONDS: f64 = 0.35;
/// Seconds after the start of a scene before its text appears.
const TEXT_DELAY_SECONDS: f64 = 0.25;
/// Line height as a multiple of the font size.
const LINE_HEIGHT: f64 = 1.35;
/// Average glyph width of a bold sans-serif font as a share of its size.
const GLYPH_WIDTH: f64 = 0.58;
/// Share of the picture width a line of text may use.
const TEXT_WIDTH: f64 = 0.86;
const MAX_TEXT_LINES: usize = 4;
/// Seconds of silence before the voice starts.
const VOICE_DELAY_MS: u32 = 300;
/// Seconds the sound takes to fade out at the end of the video.
const AUDIO_FADE_OUT_SECONDS: f64 = 1.0;
const AUDIO_SAMPLE_RATE: u32 = 48_000;

/// Movement of a picture while its scene is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SlideMotion {
    None,
    #[default]
    ZoomIn,
    ZoomOut,
    PanLeft,
    PanRight,
}

/// How a scene replaces the one before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SlideTransition {
    Cut,
    #[default]
    Fade,
    Slide,
    Wipe,
    Zoom,
}

impl SlideTransition {
    /// Name of the `xfade` transition; a cut needs none.
    fn xfade_name(self) -> Option<&'static str> {
        match self {
            Self::Cut => None,
            Self::Fade => Some("fade"),
            Self::Slide => Some("slideleft"),
            Self::Wipe => Some("wipeleft"),
            Self::Zoom => Some("zoomin"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SlideTextPosition {
    Top,
    Center,
    #[default]
    Bottom,
}

impl SlideTextPosition {
    /// Vertical centre of the text block as a share of the picture height.
    fn anchor(self) -> f64 {
        match self {
            Self::Top => 0.17,
            Self::Center => 0.5,
            Self::Bottom => 0.8,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SlideTextSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl SlideTextSize {
    /// Font size as a share of the picture height.
    fn height_share(self) -> f64 {
        match self {
            Self::Small => 0.045,
            Self::Medium => 0.06,
            Self::Large => 0.08,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SlideText {
    pub content: String,
    pub position: SlideTextPosition,
    pub size: SlideTextSize,
    /// Text colour as red, green and blue.
    pub color: (u8, u8, u8),
    /// Draws a dark box behind every line instead of an outline.
    pub boxed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slide {
    /// A still picture, or a video clip when `clip` is set.
    pub image: PathBuf,
    /// The file is a video clip: it plays in the scene, fills the picture
    /// and starts over when it is shorter than the scene. `motion` does not
    /// apply to it.
    pub clip: bool,
    /// Seconds the scene is on screen, counted from the middle of the
    /// transition into it to the middle of the transition out of it.
    pub seconds: f64,
    pub motion: SlideMotion,
    /// Transition from the previous scene; ignored for the first scene.
    pub transition: SlideTransition,
    pub text: Option<SlideText>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SlideshowAudio {
    /// Spoken track, played once at full level.
    pub voice: Option<PathBuf>,
    /// Music, repeated for the length of the video.
    pub music: Option<PathBuf>,
    /// Level of the music from 0.0 to 1.0. Under a voice the music is
    /// lowered further while someone speaks.
    pub music_volume: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SlideshowSpec {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub slides: Vec<Slide>,
    /// Seconds one transition takes.
    pub transition_seconds: f64,
    pub audio: SlideshowAudio,
    /// Font family for all texts, as known to fontconfig.
    pub font_family: String,
    /// Integrated loudness of the result in LUFS; `None` keeps the mix as is.
    pub loudness_target_lufs: Option<f64>,
    pub true_peak_ceiling_dbtp: f64,
    pub output: PathBuf,
}

/// One `ffmpeg` run: the text files it reads and its arguments.
#[derive(Clone, Debug, PartialEq)]
pub struct SlideshowCommand {
    /// Files to write before the run, with their content.
    pub text_files: Vec<(PathBuf, String)>,
    /// Arguments after the program name.
    pub args: Vec<String>,
    /// Length of the result in seconds.
    pub seconds: f64,
}

/// A scene as FFmpeg sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ClipTiming {
    /// Seconds of picture the scene delivers, including the part that is
    /// blended into the next scene.
    clip_seconds: f64,
    /// Seconds into the video at which the scene starts to appear.
    offset: f64,
    /// Seconds of the transition into this scene; zero for a cut.
    transition_seconds: f64,
}

impl SlideshowSpec {
    /// Length of the video in seconds.
    pub fn seconds(&self) -> f64 {
        self.slides.iter().map(|slide| slide.seconds).sum()
    }

    /// Builds the command. `work_dir` receives the text files and must be a
    /// directory chosen by the caller, not a path taken from a request.
    pub fn command(&self, work_dir: &Path) -> Result<SlideshowCommand> {
        self.validate()?;

        let timings = clip_timings(&self.slides, self.transition_seconds);
        let seconds = self.seconds();
        let mut text_files = Vec::new();
        let mut filter = String::new();

        for (index, (slide, timing)) in self.slides.iter().zip(&timings).enumerate() {
            let lines = slide
                .text
                .as_ref()
                .map(|text| wrap_text(&text.content, self.chars_per_line(text.size)))
                .unwrap_or_default();
            let mut line_files = Vec::with_capacity(lines.len());

            for (line_index, line) in lines.into_iter().enumerate() {
                let path = work_dir.join(format!("text-{index}-{line_index}.txt"));

                line_files.push(path.clone());
                text_files.push((path, line));
            }

            self.write_scene(&mut filter, index, slide, timing, &line_files);
        }

        self.write_joins(&mut filter, &timings);
        self.write_audio(&mut filter, seconds);

        let mut args: Vec<String> = ["-hide_banner", "-nostdin", "-y", "-loglevel", "error"]
            .map(String::from)
            .to_vec();

        for slide in &self.slides {
            if slide.clip {
                args.extend(["-stream_loop", "-1"].map(String::from));
            }

            args.push("-i".into());
            args.push(slide.image.to_string_lossy().into_owned());
        }

        if let Some(voice) = &self.audio.voice {
            args.push("-i".into());
            args.push(voice.to_string_lossy().into_owned());
        }

        if let Some(music) = &self.audio.music {
            args.extend(["-stream_loop", "-1", "-i"].map(String::from));
            args.push(music.to_string_lossy().into_owned());
        }

        args.extend(["-filter_complex".to_string(), filter]);
        args.extend(["-map", "[v]", "-map", "[a]"].map(String::from));
        args.extend(["-t".to_string(), format!("{seconds:.3}")]);
        args.extend(["-r".to_string(), self.fps.to_string()]);
        args.extend(
            [
                "-c:v",
                "libx264",
                "-preset",
                "medium",
                "-crf",
                "18",
                "-pix_fmt",
                "yuv420p",
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-c:a",
                "aac",
                "-b:a",
                "192k",
                "-ac",
                "2",
            ]
            .map(String::from),
        );
        args.extend(["-ar".to_string(), AUDIO_SAMPLE_RATE.to_string()]);
        args.extend(["-movflags", "+faststart", "-f", "mp4"].map(String::from));
        // Machine-readable progress on standard output, one key per line.
        args.extend(["-progress", "pipe:1", "-nostats"].map(String::from));
        args.push(self.output.to_string_lossy().into_owned());

        Ok(SlideshowCommand {
            text_files,
            args,
            seconds,
        })
    }

    fn validate(&self) -> Result<()> {
        if self.slides.is_empty() {
            bail!("a video needs at least one picture");
        }

        let even = self.width.is_multiple_of(2) && self.height.is_multiple_of(2);

        if self.width < 16 || self.height < 16 || !even {
            bail!("the picture size must be even and at least 16x16");
        }

        if self.fps == 0 || self.fps > 120 {
            bail!("the frame rate must be between 1 and 120");
        }

        if self
            .slides
            .iter()
            .any(|slide| !slide.seconds.is_finite() || slide.seconds < 0.5)
        {
            bail!("every scene must last at least half a second");
        }

        if !self.transition_seconds.is_finite() || self.transition_seconds < 0.0 {
            bail!("the transition length must not be negative");
        }

        Ok(())
    }

    fn chars_per_line(&self, size: SlideTextSize) -> usize {
        let font_size = self.font_size(size);
        let chars = f64::from(self.width) * TEXT_WIDTH / (font_size * GLYPH_WIDTH);

        (chars.floor() as usize).max(8)
    }

    fn font_size(&self, size: SlideTextSize) -> f64 {
        (f64::from(self.height) * size.height_share()).round()
    }

    /// Writes the chain that turns input `index` into the scene `[s<index>]`.
    fn write_scene(
        &self,
        filter: &mut String,
        index: usize,
        slide: &Slide,
        timing: &ClipTiming,
        line_files: &[PathBuf],
    ) {
        let (width, height, fps) = (self.width, self.height, self.fps);
        let seconds = timing.clip_seconds;
        let frames = (seconds * f64::from(fps)).ceil() as u64;
        // The blurred backdrop is computed on a small copy; it only fills the
        // bars around a picture whose shape differs from the video.
        let small_width = ((width / 8) & !1).max(2);
        let small_height = ((height / 8) & !1).max(2);

        if slide.clip {
            // A clip fills the picture; what does not fit is cut off at the
            // sides. Its own sound is not used.
            let _ = write!(
                filter,
                "[{index}:v]fps={fps},scale={width}:{height}:force_original_aspect_ratio=increase,\
                 crop={width}:{height},setsar=1,trim=duration={seconds:.3},setpts=PTS-STARTPTS"
            );

            if let Some(text) = &slide.text {
                self.write_text(filter, text, slide.seconds, line_files);
            }

            let _ = write!(filter, ",settb=AVTB,fps={fps},format=yuv420p[s{index}];");

            return;
        }

        // The picture is composed once and then repeated, so the scaling and
        // the blur of a large image are not paid for every frame.
        let _ = write!(
            filter,
            "[{index}:v]trim=end_frame=1,split[a{index}][b{index}];\
             [a{index}]scale={small_width}:{small_height}:force_original_aspect_ratio=increase,\
             crop={small_width}:{small_height},gblur=sigma=14,scale={width}:{height},\
             eq=brightness=-0.18:saturation=0.8[bg{index}];\
             [b{index}]scale={width}:{height}:force_original_aspect_ratio=decrease[fg{index}];\
             [bg{index}][fg{index}]overlay=(W-w)/2:(H-h)/2,format=yuv420p,setsar=1,\
             loop=loop={frames}:size=1:start=0,setpts=N/{fps}/TB,trim=duration={seconds:.3}"
        );

        let grown_width = even(f64::from(width) * (1.0 + MOTION_AMOUNT));
        let grown_height = even(f64::from(height) * (1.0 + MOTION_AMOUNT));
        let canvas = format!("color=black:s={width}x{height}:r={fps}:d={seconds:.3}[c{index}]");

        match slide.motion {
            SlideMotion::None => {}
            SlideMotion::ZoomIn | SlideMotion::ZoomOut => {
                let progress = if slide.motion == SlideMotion::ZoomIn {
                    format!("t/{seconds:.3}")
                } else {
                    format!("(1-t/{seconds:.3})")
                };

                let _ = write!(
                    filter,
                    ",scale=w='2*trunc({width}*(1+{MOTION_AMOUNT}*{progress})/2)'\
                     :h='2*trunc({height}*(1+{MOTION_AMOUNT}*{progress})/2)':eval=frame[z{index}];\
                     {canvas};[c{index}][z{index}]overlay=x='(W-w)/2':y='(H-h)/2':shortest=1"
                );
            }
            SlideMotion::PanLeft | SlideMotion::PanRight => {
                let progress = if slide.motion == SlideMotion::PanLeft {
                    format!("t/{seconds:.3}")
                } else {
                    format!("(1-t/{seconds:.3})")
                };

                let _ = write!(
                    filter,
                    ",scale={grown_width}:{grown_height}[z{index}];\
                     {canvas};[c{index}][z{index}]overlay=x='-(w-W)*{progress}':y='(H-h)/2'\
                     :shortest=1"
                );
            }
        }

        if let Some(text) = &slide.text {
            self.write_text(filter, text, slide.seconds, line_files);
        }

        let _ = write!(filter, ",settb=AVTB,fps={fps},format=yuv420p[s{index}];");
    }

    /// Writes one `drawtext` per line; the lines form a centred block.
    fn write_text(
        &self,
        filter: &mut String,
        text: &SlideText,
        visible_seconds: f64,
        line_files: &[PathBuf],
    ) {
        let font_size = self.font_size(text.size);
        let line_height = font_size * LINE_HEIGHT;
        let block_height = line_height * line_files.len() as f64;
        let top = f64::from(self.height) * text.position.anchor() - block_height / 2.0;
        let (red, green, blue) = text.color;
        let fade_out_start = (visible_seconds - TEXT_FADE_SECONDS - 0.1).max(TEXT_DELAY_SECONDS);
        let font = filter_quote(&format!("{}:bold", self.font_family));
        let decoration = if text.boxed {
            format!(
                "box=1:boxcolor=black@0.6:boxborderw={}",
                (font_size * 0.3).round()
            )
        } else {
            format!(
                "borderw={}:bordercolor=black@0.85:shadowx=2:shadowy=2:shadowcolor=black@0.5",
                (font_size * 0.06).ceil()
            )
        };

        for (line_index, file) in line_files.iter().enumerate() {
            let y = top + line_height * line_index as f64 + (line_height - font_size) / 2.0;
            let file = filter_quote(&file.to_string_lossy());

            // `expansion=none` prints the text as written, so a percent sign
            // or a backslash in an offer cannot be read as a command.
            let _ = write!(
                filter,
                ",drawtext=textfile={file}:expansion=none:font={font}:fontsize={font_size}\
                 :fontcolor=0x{red:02x}{green:02x}{blue:02x}:x=(w-text_w)/2:y={y:.0}:{decoration}\
                 :alpha='min(1,max(0,(t-{TEXT_DELAY_SECONDS})/{TEXT_FADE_SECONDS}))\
                 *min(1,max(0,({fade_out_start:.3}+{TEXT_FADE_SECONDS}-t)/{TEXT_FADE_SECONDS}))'"
            );
        }
    }

    /// Joins the scenes `[s0]`, `[s1]`, … into `[v]`.
    fn write_joins(&self, filter: &mut String, timings: &[ClipTiming]) {
        let fps = self.fps;
        let mut joined = "s0".to_string();

        for (index, timing) in timings.iter().enumerate().skip(1) {
            let transition = self.slides[index].transition.xfade_name();

            match transition {
                Some(name) if timing.transition_seconds > 0.0 => {
                    let _ = write!(
                        filter,
                        "[{joined}][s{index}]xfade=transition={name}:duration={:.3}:offset={:.3}",
                        timing.transition_seconds, timing.offset
                    );
                }
                _ => {
                    let _ = write!(
                        filter,
                        "[{joined}][s{index}]concat=n=2:v=1:a=0,settb=AVTB,fps={fps}"
                    );
                }
            }

            joined = format!("x{index}");

            let _ = write!(filter, "[{joined}];");
        }

        let _ = write!(filter, "[{joined}]format=yuv420p[v];");
    }

    /// Mixes voice and music into `[a]`; without either the video is silent.
    fn write_audio(&self, filter: &mut String, seconds: f64) {
        let voice_input = self.slides.len();
        let music_input = voice_input + usize::from(self.audio.voice.is_some());
        let music_volume = self.audio.music_volume.clamp(0.0, 1.0);
        let fade_start = (seconds - AUDIO_FADE_OUT_SECONDS).max(0.0);
        let voice =
            format!("[{voice_input}:a]aresample={AUDIO_SAMPLE_RATE},adelay={VOICE_DELAY_MS}:all=1");
        let music = format!("[{music_input}:a]aresample={AUDIO_SAMPLE_RATE},volume={music_volume}");

        match (&self.audio.voice, &self.audio.music) {
            (Some(_), Some(_)) => {
                // The voice also steers a compressor on the music, which
                // lowers the music while someone speaks.
                let _ = write!(
                    filter,
                    "{voice},apad,asplit[voice][key];{music}[music];\
                     [music][key]sidechaincompress=threshold=0.03:ratio=8:attack=20:release=400\
                     [ducked];[voice][ducked]amix=inputs=2:duration=first:normalize=0"
                );
            }
            (Some(_), None) => {
                let _ = write!(filter, "{voice},apad");
            }
            (None, Some(_)) => {
                let _ = write!(filter, "{music}");
            }
            (None, None) => {
                let _ = write!(
                    filter,
                    "anullsrc=channel_layout=stereo:sample_rate={AUDIO_SAMPLE_RATE}"
                );
            }
        }

        let _ = write!(
            filter,
            ",atrim=0:{seconds:.3},afade=t=out:st={fade_start:.3}:d={AUDIO_FADE_OUT_SECONDS}"
        );

        let has_sound = self.audio.voice.is_some() || self.audio.music.is_some();

        if let Some(target) = self.loudness_target_lufs.filter(|_| has_sound) {
            let _ = write!(
                filter,
                ",loudnorm=I={target:.1}:TP={:.1}:LRA=11",
                self.true_peak_ceiling_dbtp.min(0.0)
            );
        }

        // `loudnorm` works at a high sample rate; the file is written at 48 kHz.
        let _ = write!(filter, ",aresample={AUDIO_SAMPLE_RATE}[a]");
    }
}

/// Lays the scenes out on the timeline of the video.
///
/// A scene that is blended into the next one must deliver picture until the
/// transition ends, so its clip is longer than the scene by one transition.
fn clip_timings(slides: &[Slide], transition_seconds: f64) -> Vec<ClipTiming> {
    let mut timings = Vec::with_capacity(slides.len());
    let mut offset = 0.0;

    for (index, slide) in slides.iter().enumerate() {
        let transition_in = transition_length(slides, index, transition_seconds);
        let transition_out = transition_length(slides, index + 1, transition_seconds);

        timings.push(ClipTiming {
            clip_seconds: slide.seconds + transition_out,
            offset,
            transition_seconds: transition_in,
        });
        offset += slide.seconds;
    }

    timings
}

/// Seconds of the transition into scene `index`. A transition never takes
/// more than half of either scene it connects.
fn transition_length(slides: &[Slide], index: usize, transition_seconds: f64) -> f64 {
    if index == 0 || index >= slides.len() || slides[index].transition == SlideTransition::Cut {
        return 0.0;
    }

    let shorter_scene = slides[index - 1].seconds.min(slides[index].seconds);

    transition_seconds.min(shorter_scene / 2.0)
}

/// Breaks a text into lines of at most `width` characters. Line breaks in the
/// text are kept; lines beyond the limit of a scene are dropped.
fn wrap_text(content: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();

    for paragraph in content.lines() {
        let mut line = String::new();

        for word in paragraph.split_whitespace() {
            let needed =
                line.chars().count() + word.chars().count() + usize::from(!line.is_empty());

            if needed > width && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }

            if !line.is_empty() {
                line.push(' ');
            }

            line.push_str(word);
        }

        if !line.is_empty() {
            lines.push(line);
        }
    }

    lines.truncate(MAX_TEXT_LINES);

    lines
}

/// Quotes a value for use inside a filter description.
fn filter_quote(value: &str) -> String {
    format!(
        "'{}'",
        value
            .replace('\\', "\\\\")
            .replace('\'', "'\\''")
            .replace(':', "\\:")
    )
}

fn even(value: f64) -> u32 {
    ((value.round() as u32) & !1).max(2)
}

/// Reads the position of a running render from one line of `-progress`
/// output, in seconds of finished video.
pub fn slideshow_progress_seconds(line: &str) -> Option<f64> {
    let microseconds = line
        .trim()
        .strip_prefix("out_time_us=")?
        .parse::<f64>()
        .ok()?;

    (microseconds >= 0.0).then_some(microseconds / 1_000_000.0)
}

#[cfg(test)]
mod tests {
    use std::{fs, process::Command};

    use super::*;
    use crate::probe_media_info;

    fn slide(seconds: f64, transition: SlideTransition) -> Slide {
        Slide {
            image: PathBuf::from("/media/art.png"),
            clip: false,
            seconds,
            motion: SlideMotion::ZoomIn,
            transition,
            text: None,
        }
    }

    fn spec(slides: Vec<Slide>) -> SlideshowSpec {
        SlideshowSpec {
            width: 1920,
            height: 1080,
            fps: 30,
            slides,
            transition_seconds: 0.6,
            audio: SlideshowAudio::default(),
            font_family: "DejaVu Sans".into(),
            loudness_target_lufs: Some(-23.0),
            true_peak_ceiling_dbtp: -2.0,
            output: PathBuf::from("/media/out.mp4"),
        }
    }

    fn filter_of(command: &SlideshowCommand) -> &str {
        let position = command
            .args
            .iter()
            .position(|arg| arg == "-filter_complex")
            .unwrap();

        &command.args[position + 1]
    }

    #[test]
    fn scenes_add_up_to_the_video_length() {
        let slides = vec![
            slide(4.0, SlideTransition::Fade),
            slide(5.0, SlideTransition::Fade),
            slide(6.0, SlideTransition::Cut),
        ];
        let timings = clip_timings(&slides, 0.6);

        assert_eq!(timings[0].offset, 0.0);
        assert_eq!(timings[1].offset, 4.0);
        assert_eq!(timings[2].offset, 9.0);
        // The first scene is blended into the second, the second is cut.
        assert!((timings[0].clip_seconds - 4.6).abs() < 1e-9);
        assert!((timings[1].clip_seconds - 5.0).abs() < 1e-9);
        assert!((timings[2].clip_seconds - 6.0).abs() < 1e-9);
        assert_eq!(timings[0].transition_seconds, 0.0);
        assert_eq!(timings[2].transition_seconds, 0.0);

        let command = spec(slides).command(Path::new("/tmp/work")).unwrap();

        assert!((command.seconds - 15.0).abs() < 1e-9);
    }

    #[test]
    fn a_transition_takes_at_most_half_a_scene() {
        let slides = vec![
            slide(0.8, SlideTransition::Fade),
            slide(5.0, SlideTransition::Fade),
        ];
        let timings = clip_timings(&slides, 0.6);

        assert!((timings[1].transition_seconds - 0.4).abs() < 1e-9);
    }

    #[test]
    fn command_joins_scenes_with_fades_and_cuts() {
        let slides = vec![
            slide(4.0, SlideTransition::Fade),
            slide(5.0, SlideTransition::Slide),
            slide(6.0, SlideTransition::Cut),
        ];
        let command = spec(slides).command(Path::new("/tmp/work")).unwrap();
        let filter = filter_of(&command);

        assert!(filter.contains("[s0][s1]xfade=transition=slideleft:duration=0.600:offset=4.000"));
        assert!(filter.contains("[x1][s2]concat=n=2:v=1:a=0"));
        assert!(filter.contains("anullsrc"));
        assert!(!filter.contains("loudnorm"));
        assert_eq!(command.args.last().unwrap(), "/media/out.mp4");
    }

    #[test]
    fn music_is_lowered_under_a_voice() {
        let mut spec = spec(vec![slide(4.0, SlideTransition::Fade)]);

        spec.audio = SlideshowAudio {
            voice: Some(PathBuf::from("/media/voice.mp3")),
            music: Some(PathBuf::from("/media/music.mp3")),
            music_volume: 0.4,
        };

        let command = spec.command(Path::new("/tmp/work")).unwrap();
        let filter = filter_of(&command);

        assert!(filter.contains("[1:a]aresample=48000,adelay=300"));
        assert!(filter.contains("[2:a]aresample=48000,volume=0.4"));
        assert!(filter.contains("sidechaincompress"));
        assert!(filter.contains("loudnorm=I=-23.0:TP=-2.0"));

        let music_position = command
            .args
            .iter()
            .position(|arg| arg == "/media/music.mp3")
            .unwrap();

        assert_eq!(command.args[music_position - 3], "-stream_loop");
    }

    #[test]
    fn text_is_written_to_files_and_never_into_the_filter() {
        let mut slides = vec![slide(4.0, SlideTransition::Fade)];

        slides[0].text = Some(SlideText {
            content: "100% fibra: 'só' hoje;\n[R$ 79,90]".into(),
            position: SlideTextPosition::Bottom,
            size: SlideTextSize::Medium,
            color: (255, 255, 255),
            boxed: false,
        });

        let command = spec(slides).command(Path::new("/tmp/work")).unwrap();
        let filter = filter_of(&command);

        assert_eq!(command.text_files.len(), 2);
        assert_eq!(command.text_files[0].1, "100% fibra: 'só' hoje;");
        assert_eq!(command.text_files[1].1, "[R$ 79,90]");
        assert!(!filter.contains("fibra"));
        assert!(filter.contains("expansion=none"));
        assert!(filter.contains("fontcolor=0xffffff"));
    }

    #[test]
    fn long_text_wraps_at_word_boundaries() {
        let lines = wrap_text("Internet de fibra com instalação grátis", 16);

        assert_eq!(
            lines,
            vec!["Internet de", "fibra com", "instalação", "grátis"]
        );
        assert!(wrap_text("a b c d e f g h i j", 1).len() <= MAX_TEXT_LINES);
    }

    #[test]
    fn invalid_specs_are_rejected() {
        assert!(spec(Vec::new()).command(Path::new("/tmp")).is_err());
        assert!(
            spec(vec![slide(0.1, SlideTransition::Fade)])
                .command(Path::new("/tmp"))
                .is_err()
        );

        let mut odd = spec(vec![slide(4.0, SlideTransition::Fade)]);

        odd.width = 1919;

        assert!(odd.command(Path::new("/tmp")).is_err());
    }

    #[test]
    fn progress_lines_are_read_in_seconds() {
        assert_eq!(
            slideshow_progress_seconds("out_time_us=7933333"),
            Some(7.933333)
        );
        assert_eq!(slideshow_progress_seconds("progress=continue"), None);
        assert_eq!(slideshow_progress_seconds("out_time_us=N/A"), None);
    }

    fn run_ffmpeg(args: &[&str]) {
        let output = Command::new("ffmpeg").args(args).output().unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn rendered_video_has_the_requested_length_and_size() {
        let directory =
            std::env::temp_dir().join(format!("ff-engine-slideshow-{}", std::process::id()));
        let picture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests_assets/storage/media_images/lower-third.png");
        let upright = directory.join("upright.png");
        let voice = directory.join("voice.wav");
        let music = directory.join("music.wav");
        let output = directory.join("out.mp4");
        let clip = directory.join("clip.mp4");

        fs::create_dir_all(&directory).unwrap();
        run_ffmpeg(&[
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=160x120:r=24:d=1",
            "-pix_fmt",
            "yuv420p",
            &clip.to_string_lossy(),
        ]);
        run_ffmpeg(&[
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=180x320:d=1",
            "-frames:v",
            "1",
            &upright.to_string_lossy(),
        ]);
        run_ffmpeg(&[
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=f=440:d=2",
            &voice.to_string_lossy(),
        ]);
        run_ffmpeg(&[
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=f=220:d=1",
            &music.to_string_lossy(),
        ]);

        let text = SlideText {
            content: "Promoção 100%: 'só' hoje\nR$ 79,90".into(),
            position: SlideTextPosition::Bottom,
            size: SlideTextSize::Large,
            color: (255, 220, 0),
            boxed: true,
        };
        let slides = vec![
            Slide {
                image: picture.clone(),
                clip: false,
                seconds: 1.5,
                motion: SlideMotion::ZoomIn,
                transition: SlideTransition::Fade,
                text: Some(text),
            },
            Slide {
                image: upright.clone(),
                clip: false,
                seconds: 1.5,
                motion: SlideMotion::PanLeft,
                transition: SlideTransition::Slide,
                text: None,
            },
            Slide {
                image: picture,
                clip: false,
                seconds: 1.0,
                motion: SlideMotion::None,
                transition: SlideTransition::Cut,
                text: None,
            },
            Slide {
                image: upright,
                clip: false,
                seconds: 1.0,
                motion: SlideMotion::ZoomOut,
                transition: SlideTransition::Wipe,
                text: None,
            },
            // A clip of one second fills a scene of two by starting over.
            Slide {
                image: clip.clone(),
                clip: true,
                seconds: 2.0,
                motion: SlideMotion::ZoomIn,
                transition: SlideTransition::Cut,
                text: None,
            },
        ];
        let mut spec = spec(slides);

        spec.width = 320;
        spec.height = 180;
        spec.fps = 25;
        spec.output.clone_from(&output);
        spec.audio = SlideshowAudio {
            voice: Some(voice),
            music: Some(music),
            music_volume: 0.4,
        };

        let command = spec.command(&directory).unwrap();

        for (path, content) in &command.text_files {
            fs::write(path, content).unwrap();
        }

        let args: Vec<&str> = command.args.iter().map(String::as_str).collect();

        run_ffmpeg(&args);

        let info = probe_media_info(&output.to_string_lossy()).unwrap();
        let seconds = info.duration_seconds.unwrap();

        assert!((seconds - 7.0).abs() < 0.15, "length was {seconds}");
        assert_eq!(info.resolution, Some((320, 180)));

        fs::remove_dir_all(&directory).unwrap();
    }
}
