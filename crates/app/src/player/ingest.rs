//! Live inputs as scheduled media: validity windows and playlist slots.
//!
//! A live input is published to a link of its own. The link can be limited to
//! a validity window, outside of which its listener is closed. A playlist
//! entry with the source `ingest://<id>` puts the input on air for the slot of
//! that entry; an operator can extend a running slot and the window.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use ff_engine::{AsyncPlayout, ClipPlaybackOptions, ClipResult};
use jiff::{SignedDuration, Timestamp};
use log::*;
use serde::Serialize;
use tokio::time::{MissedTickBehavior, interval, sleep};
use tokio_util::sync::{CancellationToken, DropGuard};

use crate::{
    db::handles,
    player::{controller::ChannelManager, utils::Media},
    utils::{
        config::{LiveInput, PlayoutConfig},
        errors::ServiceError,
        time_machine::time_now,
    },
};

/// Playlist scheme that references a live input by id: `ingest://<id>`.
pub const INGEST_SOURCE_SCHEME: &str = "ingest://";

/// Longest extension a single request may add.
pub const MAX_EXTENSION_MINUTES: u32 = 720;

const VALIDITY_CHECK_INTERVAL: Duration = Duration::from_secs(1);
const SLOT_CHECK_INTERVAL: Duration = Duration::from_millis(250);
/// The playlist reader skips entries shorter than this, so a slot that ends
/// this close to its schedule needs no new playlist position.
const SLOT_TOLERANCE_SECONDS: f64 = 1.0;
const SLOT_MIN_STEP_SECONDS: f64 = 0.05;
/// A waiting clip that returns faster than this did not play; pause before
/// the next attempt instead of spinning.
const SLOT_FAILED_STEP: Duration = Duration::from_millis(20);
const SLOT_RETRY_PAUSE: Duration = Duration::from_millis(200);

/// Returns the listener id of an `ingest://<id>` playlist source.
pub fn ingest_source_id(source: &str) -> Option<i32> {
    let scheme = source.get(..INGEST_SOURCE_SCHEME.len())?;

    if !scheme.eq_ignore_ascii_case(INGEST_SOURCE_SCHEME) {
        return None;
    }

    source[INGEST_SOURCE_SCHEME.len()..]
        .trim_end_matches('/')
        .parse()
        .ok()
        .filter(|id| *id > 0)
}

pub fn is_ingest_source(source: &str) -> bool {
    source
        .get(..INGEST_SOURCE_SCHEME.len())
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case(INGEST_SOURCE_SCHEME))
}

/// The time validity windows are compared with. It follows the mock clock.
pub fn validity_now() -> Timestamp {
    time_now(&None).timestamp()
}

fn open_listener_ids(listeners: &[LiveInput], now: Timestamp) -> Vec<i32> {
    let mut ids: Vec<_> = listeners
        .iter()
        .filter(|input| input.accepts_at(now))
        .map(|input| input.id)
        .collect();

    ids.sort_unstable();

    ids
}

#[derive(Debug)]
struct SlotState {
    listener_id: i32,
    ends_at: Instant,
}

/// The slot of the playlist entry that currently shows a live input.
#[derive(Clone, Debug, Default)]
pub struct IngestSlot(Arc<Mutex<Option<SlotState>>>);

impl IngestSlot {
    fn begin(&self, listener_id: i32, seconds: f64) {
        let ends_at = Instant::now() + Duration::from_secs_f64(seconds.max(0.0));

        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(SlotState {
            listener_id,
            ends_at,
        });
    }

    fn clear(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Listener and remaining seconds of the running slot. A slot whose time
    /// is up is over, even while a live input that takes over by itself
    /// stays on air past it and holds the playlist.
    pub fn status(&self) -> Option<(i32, f64)> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|slot| {
                let remaining = slot.ends_at.saturating_duration_since(Instant::now());

                (slot.listener_id, remaining.as_secs_f64())
            })
            .filter(|(_, remaining)| *remaining > 0.0)
    }

    fn remaining(&self) -> f64 {
        self.status().map_or(0.0, |(_, remaining)| remaining)
    }

    /// Lengthens the running slot of `listener_id`; `false` without one.
    fn extend(&self, listener_id: i32, extension: Duration) -> bool {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);

        match slot.as_mut() {
            Some(slot) if slot.listener_id == listener_id && slot.ends_at > Instant::now() => {
                slot.ends_at = slot.ends_at.max(Instant::now()) + extension;

                true
            }
            _ => false,
        }
    }
}

struct SlotGuard(IngestSlot);

impl Drop for SlotGuard {
    fn drop(&mut self) {
        self.0.clear();
    }
}

/// Opens and closes listeners as their validity windows begin and end, while
/// the channel plays. The returned guard stops the watch.
pub(crate) fn watch_validity(manager: ChannelManager) -> DropGuard {
    let token = CancellationToken::new();
    let cancelled = token.clone();

    tokio::spawn(async move {
        let mut applied = open_listener_ids(
            &manager.config.read().await.ingest.listeners,
            validity_now(),
        );
        let mut ticks = interval(VALIDITY_CHECK_INTERVAL);

        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);

        loop {
            tokio::select! {
                () = cancelled.cancelled() => break,
                _ = ticks.tick() => {}
            }

            let config = manager.config.read().await;
            let open = open_listener_ids(&config.ingest.listeners, validity_now());

            if open == applied {
                continue;
            }

            match manager.live_listener_configs(&config) {
                Ok(listeners) => {
                    manager
                        .playback_control
                        .lock()
                        .await
                        .live_ingest()
                        .update_listeners(listeners);
                    log_validity_change(manager.id, &applied, &open);
                    applied = open;
                }
                Err(error) => {
                    warn!(channel = manager.id; "Live listener validity update failed: {error}");
                }
            }
        }
    });

    token.drop_guard()
}

fn log_validity_change(channel_id: i32, before: &[i32], after: &[i32]) {
    for id in after.iter().filter(|id| !before.contains(id)) {
        info!(channel = channel_id; "Live listener #{id} opened");
    }

    for id in before.iter().filter(|id| !after.contains(id)) {
        info!(channel = channel_id; "Live listener #{id} closed");
    }
}

/// Shows a live input for the playlist slot described by `options`.
///
/// Until the publisher sends a picture, and after it stops, the program shows
/// the configured filler, or black without one. The slot keeps its length, so
/// the schedule stays in time; only an extension makes it end late, and then
/// the playlist continues at the entry scheduled for that moment.
pub(crate) async fn play_ingest_slot(
    manager: &ChannelManager,
    playout: &AsyncPlayout,
    config: &PlayoutConfig,
    listener_id: i32,
    options: &ClipPlaybackOptions,
) -> Result<ClipResult, ServiceError> {
    let scheduled = options.duration_seconds.unwrap_or(0.0);
    let started = Instant::now();

    manager.ingest_slot.begin(listener_id, scheduled);
    report_slot_input(manager, config, listener_id);

    let _slot = SlotGuard(manager.ingest_slot.clone());
    let _director = direct_slot(manager.clone(), listener_id);
    let waiting = waiting_clip(manager, config).await;

    loop {
        let remaining = manager.ingest_slot.remaining();

        if remaining < SLOT_MIN_STEP_SECONDS {
            break;
        }

        let (source, length) = waiting.clone().unwrap_or((String::new(), remaining));
        let step = ClipPlaybackOptions {
            duration_seconds: Some(remaining.min(length)),
            ..ClipPlaybackOptions::default()
        };
        let step_started = Instant::now();

        match playout
            .play_clip(source, step)
            .await
            .map_err(|error| ServiceError::Conflict(error.to_string()))?
        {
            ClipResult::Played | ClipResult::Fallback { .. } | ClipResult::LiveEnded => {}
            interrupted => return Ok(interrupted),
        }

        if step_started.elapsed() < SLOT_FAILED_STEP {
            sleep(SLOT_RETRY_PAUSE).await;
        }
    }

    if started.elapsed().as_secs_f64() > scheduled + SLOT_TOLERANCE_SECONDS {
        return Ok(ClipResult::LiveEnded);
    }

    Ok(ClipResult::Played)
}

/// Says in the log why a playlist entry cannot put its live input on air, so
/// that an entry that only shows the filler can be told apart from one that
/// waits for its publisher.
fn report_slot_input(manager: &ChannelManager, config: &PlayoutConfig, listener_id: i32) {
    let id = manager.id;
    let Some(input) = config
        .ingest
        .listeners
        .iter()
        .find(|input| input.id == listener_id)
    else {
        warn!(channel = id;
            "Live input #{listener_id} of this playlist entry does not exist; the filler plays instead. Was it deleted and created again? Add the live input to the playlist anew"
        );

        return;
    };
    let name = if input.name.trim().is_empty() {
        format!("#{listener_id}")
    } else {
        format!("#{listener_id} ({})", input.name.trim())
    };

    if !input.enabled {
        warn!(channel = id; "Live input {name} is disabled; the filler plays instead");
    } else if !input.accepts_at(validity_now()) {
        warn!(channel = id;
            "Live input {name} is outside its validity window; the filler plays until it opens"
        );
    } else if input.auto_takeover {
        info!(channel = id;
            "Live input {name} goes on air as soon as it connects; this playlist entry only reserves its time"
        );
    } else {
        info!(channel = id; "Waiting for live input {name}; the filler plays until it sends a picture");
    }
}

/// Puts the listener of a slot on air once it has a picture and takes it off
/// when the slot ends. Listeners that take over on their own need neither.
fn direct_slot(manager: ChannelManager, listener_id: i32) -> DropGuard {
    let token = CancellationToken::new();
    let cancelled = token.clone();

    tokio::spawn(async move {
        let mut ticks = interval(SLOT_CHECK_INTERVAL);
        // A session an operator took off air stays off; only a new
        // connection of the publisher is taken again.
        let mut taken_session: Option<String> = None;
        // A failure is reported once per connection, not on every check.
        let mut failed_session: Option<String> = None;

        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);

        loop {
            let ended = tokio::select! {
                () = cancelled.cancelled() => true,
                _ = ticks.tick() => manager.ingest_slot.remaining() <= 0.0,
            };
            let ingest = manager.playback_control.lock().await.live_ingest();
            let status = ingest
                .snapshot()
                .into_iter()
                .find(|status| status.id == listener_id && !status.auto_takeover);

            if let Some(status) = status {
                if ended && status.selected {
                    let _ = ingest.select(listener_id, &status.session, false);
                } else if !ended
                    && status.ready
                    && !status.selected
                    && taken_session.as_deref() != Some(status.session.as_str())
                {
                    match ingest.select(listener_id, &status.session, true) {
                        Ok(()) => {
                            info!(channel = manager.id;
                                "Live input #{listener_id} goes on air for its playlist entry"
                            );
                            taken_session = Some(status.session);
                        }
                        Err(error)
                            if failed_session.as_deref() != Some(status.session.as_str()) =>
                        {
                            warn!(channel = manager.id;
                                "Live input #{listener_id} could not go on air for its playlist entry: {error}"
                            );
                            failed_session = Some(status.session);
                        }
                        Err(_) => {}
                    }
                }
            }

            if ended {
                break;
            }
        }
    });

    token.drop_guard()
}

/// The clip shown while a slot waits for its publisher, with its length.
async fn waiting_clip(manager: &ChannelManager, config: &PlayoutConfig) -> Option<(String, f64)> {
    let filler = &config.storage.filler_path;
    let source = if filler.is_file() {
        filler.to_string_lossy().to_string()
    } else {
        manager.filler_list.lock().await.first()?.source.clone()
    };
    let media = Media::new(0, &source, true).await;

    (media.probe.is_some() && media.duration >= SLOT_TOLERANCE_SECONDS)
        .then_some((source, media.duration))
}

/// What an extension changed.
#[derive(Debug, Serialize)]
pub struct IngestExtension {
    /// New end of the validity window; `None` for a link without an end.
    pub valid_until: Option<Timestamp>,
    /// Remaining seconds of the playlist slot, when one is running.
    pub slot_remaining: Option<f64>,
}

/// Gives a live input `minutes` more: its validity window ends later, and so
/// does the playlist slot that shows it right now.
pub async fn extend(
    manager: &ChannelManager,
    listener_id: i32,
    minutes: u32,
) -> Result<IngestExtension, ServiceError> {
    if !(1..=MAX_EXTENSION_MINUTES).contains(&minutes) {
        return Err(ServiceError::BadRequest(format!(
            "extension must be between 1 and {MAX_EXTENSION_MINUTES} minutes"
        )));
    }

    let extension = Duration::from_secs(u64::from(minutes) * 60);
    let mut config = manager.config.write().await;
    let config_id = config.general.id;
    let listener = config
        .ingest
        .listeners
        .iter_mut()
        .find(|input| input.id == listener_id)
        .ok_or_else(|| ServiceError::NotFound("live input not found".to_string()))?;
    let slot_extended = manager.ingest_slot.extend(listener_id, extension);

    if listener.valid_until.is_none() && !slot_extended {
        return Err(ServiceError::Conflict(
            "live input has neither an end time nor a running playlist slot".to_string(),
        ));
    }

    if let Some(until) = listener.valid_until {
        // An expired link is extended from now: the time since it ended
        // would otherwise use up the extension.
        let extended = until
            .max(validity_now())
            .saturating_add(SignedDuration::from_secs(i64::from(minutes) * 60))
            .map_err(|error| ServiceError::BadRequest(error.to_string()))?;

        handles::update_live_input_valid_until(&manager.db_pool, config_id, listener_id, extended)
            .await?;

        listener.valid_until = Some(extended);
    }

    let valid_until = listener.valid_until;

    drop(config);

    if slot_extended && let Some(media) = manager.current_media.lock().await.as_mut() {
        media.out += extension.as_secs_f64();
        media.duration += extension.as_secs_f64();
    }

    info!(channel = manager.id; "Live listener #{listener_id} extended by {minutes} minute(s)");

    Ok(IngestExtension {
        valid_until,
        slot_remaining: manager
            .ingest_slot
            .status()
            .filter(|(id, _)| *id == listener_id)
            .map(|(_, remaining)| remaining),
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use jiff::Timestamp;

    use crate::utils::config::LiveInput;

    use super::{IngestSlot, ingest_source_id, is_ingest_source, open_listener_ids};

    #[test]
    fn ingest_sources_name_a_listener() {
        assert_eq!(ingest_source_id("ingest://12"), Some(12));
        assert_eq!(ingest_source_id("INGEST://12/"), Some(12));
        assert_eq!(ingest_source_id("ingest://0"), None);
        assert_eq!(ingest_source_id("ingest://-3"), None);
        assert_eq!(ingest_source_id("ingest://studio"), None);
        assert_eq!(ingest_source_id("web://12"), None);
        assert_eq!(ingest_source_id("in"), None);
        assert!(is_ingest_source("Ingest://7"));
        assert!(!is_ingest_source("/media/ingest/clip.mp4"));
    }

    #[test]
    fn only_listeners_inside_their_window_are_open() {
        let at = |time: &str| time.parse::<Timestamp>().unwrap();
        let listener = |id, from: Option<&str>, until: Option<&str>| LiveInput {
            id,
            enabled: true,
            valid_from: from.map(at),
            valid_until: until.map(at),
            ..LiveInput::default()
        };
        let listeners = [
            listener(4, None, None),
            listener(2, Some("2026-12-01T20:00:00Z"), None),
            listener(3, None, Some("2026-12-01T20:00:00Z")),
            LiveInput {
                enabled: false,
                ..listener(1, None, None)
            },
        ];

        assert_eq!(
            open_listener_ids(&listeners, at("2026-12-01T19:00:00Z")),
            [3, 4]
        );
        assert_eq!(
            open_listener_ids(&listeners, at("2026-12-01T20:00:00Z")),
            [2, 4]
        );
    }

    #[test]
    fn a_slot_is_extended_only_for_its_own_listener() {
        let slot = IngestSlot::default();

        assert!(slot.status().is_none());
        assert!(!slot.extend(5, Duration::from_secs(60)));

        slot.begin(5, 10.0);

        assert!(!slot.extend(6, Duration::from_secs(60)));
        assert!(slot.remaining() <= 10.0);
        assert!(slot.extend(5, Duration::from_secs(60)));

        let (listener_id, remaining) = slot.status().unwrap();

        assert_eq!(listener_id, 5);
        assert!(remaining > 60.0 && remaining <= 70.0);

        slot.clear();

        assert_eq!(slot.remaining(), 0.0);

        // A slot whose time is up is over, although its play loop may still
        // be held by a live input that took over by itself.
        slot.begin(5, 0.0);

        assert!(slot.status().is_none());
        assert!(!slot.extend(5, Duration::from_secs(60)));
    }
}
