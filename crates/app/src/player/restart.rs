//! Which saved settings a running channel can adopt, and at what cost.

use crate::utils::config::{EncodingSource, PlayoutConfig};

fn recording_encoder_key(config: &PlayoutConfig, id: Option<i32>) -> Option<String> {
    let output = config.output_source(id)?;
    let output = config.effective_output(output).ok()?;

    Some(
        serde_json::json!({
            "owner": config.encoding_source(&output).ok()?.0.id,
            "width": output.width, "height": output.height, "fps": output.fps,
            "video_codec": output.video_codec, "video_options": output.video_options,
            "audio_codec": output.audio_codec, "audio_options": output.audio_options,
            "audio_bitrate": output.audio_bitrate, "variants": output.hls_variants,
            "segment_seconds": output.hls_segment_duration,
        })
        .to_string(),
    )
}

/// Outputs use independent live workers. Program format, desktop and recording
/// changes still require a fresh engine; audio/mail/listener controls remain live.
pub(crate) fn requires_playout_restart(current: &PlayoutConfig, updated: &PlayoutConfig) -> bool {
    if current.recording.enable {
        let id = if current.recording.source == EncodingSource::Encode {
            Some(current.output.id)
        } else {
            current.recording.source_output_id
        };
        if recording_encoder_key(current, id) != recording_encoder_key(updated, id) {
            return true;
        }
    }
    let Ok(mut current) = serde_json::to_value(current) else {
        return true;
    };
    let Ok(mut updated) = serde_json::to_value(updated) else {
        return true;
    };

    for config in [&mut current, &mut updated] {
        let Some(config) = config.as_object_mut() else {
            return true;
        };

        let outputs: Vec<_> = config
            .get("output")
            .into_iter()
            .chain(
                config
                    .get("outputs")
                    .and_then(serde_json::Value::as_array)
                    .into_iter()
                    .flatten(),
            )
            .cloned()
            .collect();
        let default_program = outputs.first().map(|output| {
            serde_json::json!({
                "width": output["width"], "height": output["height"], "fps": output["fps"],
            })
        });
        if config.get("program").is_none_or(serde_json::Value::is_null) {
            config.insert("program".into(), default_program.unwrap_or_default());
        }
        let desktops: Vec<_> = outputs
            .into_iter()
            .filter(|output| output["mode"] == "desktop" && output["enabled"] == true)
            .map(|output| {
                serde_json::json!({
                    "id": output["id"], "width": output["width"], "height": output["height"],
                    "inherit_resolution": output["inherit_resolution"],
                    "fullscreen": output["desktop_fullscreen"],
                })
            })
            .collect();
        config.insert("desktop_outputs".into(), serde_json::json!(desktops));
        config.remove("output");
        config.remove("outputs");
        config.remove("mail");
        config.remove("notification");
        config.remove("ingest");
        if let Some(logging) = config
            .get_mut("logging")
            .and_then(serde_json::Value::as_object_mut)
        {
            logging.remove("ingest_level");
        }

        if let Some(processing) = config
            .get_mut("processing")
            .and_then(serde_json::Value::as_object_mut)
        {
            for key in [
                "add_logo",
                "logo",
                "logo_scale",
                "logo_opacity",
                "logo_position",
                "logo_high_quality",
                "graphics_cache_mib",
            ] {
                processing.remove(key);
            }
        }

        if let Some(audio) = config
            .get_mut("audio")
            .and_then(serde_json::Value::as_object_mut)
        {
            let scope = audio.get("loudness_scope").cloned();
            audio.clear();
            audio.insert("loudness_scope".to_string(), scope.unwrap_or_default());
        }
    }

    current != updated
}

/// Whether adopting `updated` needs a fresh engine, which closes the outputs.
///
/// Scheduling settings such as the playlist day, the storage and the filler
/// only steer which clip plays next. The play loop adopts them while the
/// engine keeps encoding, so the transmission is not interrupted.
pub(crate) fn requires_engine_restart(current: &PlayoutConfig, updated: &PlayoutConfig) -> bool {
    let mut engine_view = updated.clone();

    engine_view.general = current.general.clone();
    engine_view.playlist = current.playlist.clone();
    engine_view.storage = current.storage.clone();
    engine_view.task = current.task.clone();
    engine_view.text = current.text.clone();
    engine_view.processing.mode = current.processing.mode.clone();

    requires_playout_restart(current, &engine_view)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheduling_settings_reload_without_a_fresh_engine() {
        let current = PlayoutConfig::default();
        let mut updated = current.clone();

        updated.playlist.day_start = "06:00:00".to_string();
        updated.playlist.infinit = !current.playlist.infinit;
        updated.storage.filler = "filler/other.mp4".to_string();
        updated.storage.shuffle = !current.storage.shuffle;
        updated.task.enable = !current.task.enable;

        assert!(requires_playout_restart(&current, &updated));
        assert!(!requires_engine_restart(&current, &updated));
    }

    #[test]
    fn program_and_subtitle_settings_still_need_a_fresh_engine() {
        let current = PlayoutConfig::default();
        let mut subtitles = current.clone();
        let mut loudness = current.clone();

        subtitles.processing.vtt_enable = !current.processing.vtt_enable;
        loudness.audio.loudness_scope = "all".to_string();

        assert!(requires_engine_restart(&current, &subtitles));
        assert!(requires_engine_restart(&current, &loudness));
    }
}
