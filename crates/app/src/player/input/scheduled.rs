//! Plays the prepared playlists of a channel as its calendar asks for them.
//!
//! Before every clip the calendar decides the source: the entry that is on
//! air now, otherwise the default playlist, otherwise the filler. A playlist
//! plays one clip after the other. An entry that starts or ends while a clip
//! is on air either cuts that clip at the exact time or waits for its end.

use std::{
    path::Path,
    sync::{Arc, atomic::Ordering},
};

use jiff::{SignedDuration, Timestamp};
use log::*;
use tokio::{
    task::JoinHandle,
    time::{Duration, sleep},
};

use crate::{
    db::models::{StoredPlaylist, program_length},
    player::{
        controller::ChannelManager,
        schedule::{OnAir, ScheduleData, SourceKey},
        utils::{JsonPlaylist, Media, is_remote, normalize_live_source_timing, time_in_seconds},
    },
    utils::{config::PlayoutConfig, library, schedule::Occurrence, time_machine::time_now},
};

use super::playlist::{apply_init_seek, playable_source};

/// A source that would start within this time is selected already, so a clip
/// that ends just before a change is not followed by a fragment of the next.
const LOOKAHEAD: SignedDuration = SignedDuration::from_secs(1);
/// How far the status looks for the next change of the source on air.
const STATUS_HORIZON: SignedDuration = SignedDuration::from_hours(24 * 62);
const WATCH_INTERVAL: Duration = Duration::from_millis(500);
/// Pause after a playlist had nothing but clips that are too short to play.
const UNPLAYABLE_PAUSE: Duration = Duration::from_secs(1);

/// Stops the calendar watcher together with the play loop that started it.
#[derive(Debug)]
struct Watcher(JoinHandle<()>);

impl Drop for Watcher {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[derive(Debug)]
pub struct ScheduledProgram {
    channel_id: i32,
    config: PlayoutConfig,
    manager: ChannelManager,
    /// Source and playlist revision of the list that is loaded.
    loaded: Option<(SourceKey, i64)>,
    skipped_in_a_row: usize,
    _watcher: Watcher,
}

impl ScheduledProgram {
    pub async fn new(manager: ChannelManager) -> Self {
        let config = manager.config.read().await.clone();
        let channel_id = config.general.channel_id;

        if let Err(error) = library::prepare(&manager).await {
            error!(channel = channel_id; "Unable to read the playlist calendar: {error}");
        }

        Self {
            channel_id,
            config,
            loaded: None,
            skipped_in_a_row: 0,
            _watcher: Watcher(tokio::spawn(watch_calendar(manager.clone()))),
            manager,
        }
    }

    fn now(&self) -> Timestamp {
        time_now(&self.config.channel.timezone).timestamp()
    }

    pub async fn next(&mut self) -> Option<Media> {
        // A playout that (re)starts joins its playlist at the current time,
        // also when the first one it asks for turns out to be through.
        let init = self.manager.list_init.swap(false, Ordering::SeqCst);

        loop {
            let data = self.manager.schedule.data();
            let now = self.now();

            self.manager.schedule.forget_past(&data.calendar, now);

            let (key, occurrence) = self.manager.schedule.source_at(&data, now + LOOKAHEAD);
            let playlist = match key {
                SourceKey::Slot { .. } => occurrence
                    .as_ref()
                    .and_then(|occurrence| data.playlists.get(&occurrence.playlist_id)),
                SourceKey::Default { playlist_id } => data.playlists.get(&playlist_id),
                SourceKey::Filler => None,
            };
            let Some(playlist) = playlist.cloned() else {
                return Some(self.filler(&data, now).await);
            };

            match self
                .playlist_clip(&data, key, occurrence.as_ref(), &playlist, now, init)
                .await
            {
                Some(node) => return Some(node),
                // The playlist of this occurrence is through; ask again.
                None => continue,
            }
        }
    }

    /// The filler, while neither an entry nor a default has something to play.
    async fn filler(&mut self, data: &ScheduleData, now: Timestamp) -> Media {
        if self.loaded.map(|(key, _)| key) != Some(SourceKey::Filler) {
            info!(channel = self.channel_id; "Nothing is scheduled and no default playlist is set; play the filler");

            self.manager.current_list.lock().await.clear();
            self.manager.current_index.store(0, Ordering::SeqCst);
            self.loaded = Some((SourceKey::Filler, 0));
        }

        // A clip without a source becomes the next filler clip, or black and
        // silence when no filler is configured.
        let shift = self.manager.channel.lock().await.time_shift;
        let empty = Media {
            begin: Some(time_in_seconds(&self.config.channel.timezone) + shift),
            ..Media::default()
        };
        let mut node = playable_source(&self.manager, &self.config, empty, 0).await;

        // The filler is no playlist that would have to be read again.
        self.manager.list_init.store(false, Ordering::SeqCst);
        self.cut_for_calendar(data, None, &mut node, now);
        self.report(data, SourceKey::Filler, None, None, now).await;

        node
    }

    /// The next clip of `playlist`, or `None` when it played once and is through.
    async fn playlist_clip(
        &mut self,
        data: &ScheduleData,
        key: SourceKey,
        occurrence: Option<&Occurrence>,
        playlist: &Arc<StoredPlaylist>,
        now: Timestamp,
        init: bool,
    ) -> Option<Media> {
        let changed = self.loaded.map(|(loaded, _)| loaded) != Some(key);
        let looped = playlist.looped || occurrence.is_none();
        let length = playlist.program.len();
        let mut init_offset = 0.0;

        if changed || init || self.loaded != Some((key, playlist.revision)) {
            self.load(key, playlist, changed).await;
        }

        if changed || init {
            let mut cursor = self.manager.schedule.cursor(key).unwrap_or(0);

            // A (re)started playout joins a scheduled playlist where it would
            // be had it played since the start of its occurrence.
            if let Some(occurrence) = occurrence.filter(|_| init) {
                let elapsed = now.duration_since(occurrence.start).as_secs_f64();

                match position_at(&playlist.program, elapsed.max(0.0), looped) {
                    Some((index, offset)) => (cursor, init_offset) = (index, offset),
                    None => {
                        self.manager.schedule.mark_finished(occurrence);

                        return None;
                    }
                }
            }

            self.manager.current_index.store(cursor, Ordering::SeqCst);
        }

        // The cursor is shared with the playout control, which moves it back.
        let mut cursor = self.manager.current_index.load(Ordering::SeqCst);

        if cursor >= length {
            if !looped && let Some(occurrence) = occurrence {
                info!(
                    channel = self.channel_id;
                    "Playlist <span class=\"log-addr\">{}</span> is through",
                    playlist.name
                );
                self.manager.schedule.mark_finished(occurrence);

                return None;
            }

            cursor = 0;
        }

        let mut node = {
            let list = self.manager.current_list.lock().await;
            let mut node = list.get(cursor)?.clone();

            node.next_ad = list.get(cursor + 1).is_some_and(|next| next.ad);
            node.last_ad = cursor > 0 && list[cursor - 1].ad;

            node
        };
        let shift = self.manager.channel.lock().await.time_shift;

        node.index = Some(cursor);
        node.begin = Some(time_in_seconds(&self.config.channel.timezone) + shift - init_offset);

        if init_offset > 0.0 {
            apply_init_seek(&mut node, init_offset);
        }

        self.cut_for_calendar(data, occurrence, &mut node, now);
        self.manager
            .current_index
            .store(cursor + 1, Ordering::SeqCst);
        self.manager.schedule.set_cursor(key, cursor + 1);

        let mut node = playable_source(&self.manager, &self.config, node, length - 1).await;

        self.pause_when_unplayable(&mut node, length).await;
        self.report(data, key, occurrence, Some(playlist.id), now)
            .await;

        Some(node)
    }

    /// Puts the clips of `playlist` into the list the playout plays from.
    async fn load(&mut self, key: SourceKey, playlist: &Arc<StoredPlaylist>, changed: bool) {
        let mut program = playlist.program.0.clone();

        for (index, item) in program.iter_mut().enumerate() {
            normalize_live_source_timing(item);
            item.index = Some(index);

            for path in [&mut item.source, &mut item.audio] {
                if !path.is_empty() && !is_remote(path) && Path::new(path).is_relative() {
                    *path = self
                        .config
                        .storage
                        .path
                        .join(&*path)
                        .to_string_lossy()
                        .to_string();
                }
            }
        }

        if changed {
            info!(
                channel = self.channel_id;
                "Play playlist <span class=\"log-addr\">{}</span>",
                playlist.name
            );
        } else if self
            .loaded
            .is_some_and(|(_, revision)| revision != playlist.revision)
        {
            info!(
                channel = self.channel_id;
                "Reload playlist <span class=\"log-addr\">{}</span>",
                playlist.name
            );
        }

        self.manager.current_list.lock().await.clone_from(&program);

        if !self.config.general.skip_validation {
            // The validator reports clips by their time of day and expects a
            // playlist that fills a day. Neither applies to a prepared
            // playlist: check every clip and never ask for more of them.
            let mut config = self.config.clone();
            let tomorrow = time_now(&config.channel.timezone)
                .date()
                .tomorrow()
                .map(|date| date.to_string())
                .unwrap_or_default();

            config.playlist.infinit = true;

            let list = JsonPlaylist {
                date: tomorrow,
                program,
                ..JsonPlaylist::default()
            };

            self.manager
                .spawn_validation(
                    config,
                    self.manager.current_list.clone(),
                    list,
                    self.manager.is_alive.clone(),
                )
                .await;
        }

        self.loaded = Some((key, playlist.revision));
    }

    /// Shortens the clip so that it ends when the calendar cuts to another
    /// source.
    fn cut_for_calendar(
        &self,
        data: &ScheduleData,
        occurrence: Option<&Occurrence>,
        node: &mut Media,
        now: Timestamp,
    ) {
        let playtime = node.out - node.seek;

        if !playtime.is_finite() || playtime <= 0.0 {
            return;
        }

        let Ok(clip_end) = now.checked_add(SignedDuration::from_secs_f64(playtime)) else {
            return;
        };
        let Some(cut) = data
            .calendar
            .next_hard_cut(occurrence, now + LOOKAHEAD, clip_end)
        else {
            return;
        };

        node.out = node.seek + cut.duration_since(now).as_secs_f64();
    }

    /// A playlist with nothing but clips too short to play must not spin.
    async fn pause_when_unplayable(&mut self, node: &mut Media, length: usize) {
        if !node.skip {
            self.skipped_in_a_row = 0;

            return;
        }

        self.skipped_in_a_row += 1;

        if self.skipped_in_a_row >= length {
            self.skipped_in_a_row = 0;
            sleep(UNPLAYABLE_PAUSE).await;
        }
    }

    /// Tells the watcher and the status which source the next clip is from.
    async fn report(
        &self,
        data: &ScheduleData,
        key: SourceKey,
        occurrence: Option<&Occurrence>,
        playlist_id: Option<i32>,
        now: Timestamp,
    ) {
        let on_air = OnAir {
            key,
            playlist_id,
            hard_cut: occurrence.is_some_and(|occurrence| occurrence.hard_cut),
            until: next_change(data, now),
        };
        // The watcher interrupts under this lock. Its request was meant for
        // the previous clip and must not skip the one that starts now.
        let control = self.manager.playback_control.lock().await;

        if self.manager.schedule.set_on_air(on_air) {
            control.clear_skip_current();
        }
    }
}

impl Drop for ScheduledProgram {
    fn drop(&mut self) {
        self.manager.schedule.clear_on_air();
    }
}

/// Index of the clip that plays `elapsed` seconds after the start of a
/// playlist, and how far into that clip. `None`: the playlist is through.
pub(crate) fn position_at(program: &[Media], elapsed: f64, looped: bool) -> Option<(usize, f64)> {
    let length = program_length(program);

    if length <= 0.0 {
        return None;
    }

    // The last second of a playlist is not worth joining.
    if !looped && elapsed >= length - 1.0 {
        return None;
    }

    let mut offset = if looped { elapsed % length } else { elapsed };

    for (index, item) in program.iter().enumerate() {
        let playtime = item.out - item.seek;

        if offset < playtime {
            return Some((index, offset));
        }

        offset -= playtime;
    }

    Some((0, 0.0))
}

/// When the calendar next puts another source on air.
fn next_change(data: &ScheduleData, now: Timestamp) -> Option<Timestamp> {
    let horizon = now.checked_add(STATUS_HORIZON).ok()?;
    let timeline = data.calendar.timeline(now, horizon);

    // A single segment means nothing changes within the horizon.
    (timeline.len() > 1).then(|| timeline[0].end)
}

/// Interrupts the clip on air when the calendar asks for another source and
/// that change does not wait: an entry was added, moved or removed, or a
/// clip was not cut for a change that did not exist when it started.
async fn watch_calendar(manager: ChannelManager) {
    loop {
        sleep(WATCH_INTERVAL).await;

        if !manager.is_alive.load(Ordering::SeqCst) || manager.is_paused() {
            continue;
        }

        let timezone = manager.config.read().await.channel.timezone.clone();
        let now = time_now(&timezone).timestamp();
        let control = manager.playback_control.lock().await;

        // A live input is on air instead of the playlist; the calendar is
        // asked again when it ends.
        if control.live_active() || !manager.schedule.needs_interruption(now, LOOKAHEAD) {
            continue;
        }

        info!(channel = manager.id; "The playlist calendar changes the programme now");

        manager.schedule.mark_interrupted();
        control.skip_current();
    }
}

#[cfg(test)]
mod tests {
    use jiff::tz::TimeZone;
    use serde_json::json;
    use sqlx::SqlitePool;
    use tokio::runtime::{Builder, Runtime};

    use super::*;
    use crate::{
        db::models::ScheduleEntry, test_support::channel_manager,
        utils::time_machine::with_mock_time,
    };

    fn clip(seek: f64, out: f64) -> Media {
        Media {
            seek,
            out,
            duration: out,
            ..Media::default()
        }
    }

    /// A channel in UTC whose playout is driven clip by clip at chosen times.
    struct Channel {
        runtime: Runtime,
        manager: ChannelManager,
        _pool: SqlitePool,
    }

    impl Channel {
        fn new() -> Self {
            let runtime = Builder::new_current_thread().enable_all().build().unwrap();
            let (manager, pool) = runtime.block_on(async {
                let (manager, pool) = channel_manager().await;
                let mut config = manager.config.write().await;

                config.channel.timezone = Some(TimeZone::UTC);
                config.general.skip_validation = true;
                drop(config);

                (manager, pool)
            });

            Self {
                runtime,
                manager,
                _pool: pool,
            }
        }

        /// Stores a playlist of live sources, which need no file to play.
        fn playlist(&self, name: &str, looped: bool, clips: &[(&str, f64)]) -> i32 {
            let program: Vec<_> = clips
                .iter()
                .map(|(clip, seconds)| {
                    json!({
                        "source": format!("rtmp://example.invalid/{clip}"),
                        "in": 0.0,
                        "out": seconds,
                        "duration": seconds,
                    })
                })
                .collect();
            let playlist = serde_json::from_value(json!({
                "name": name,
                "looped": looped,
                "program": program,
            }))
            .unwrap();

            self.runtime
                .block_on(library::create_playlist(&self.manager, playlist))
                .unwrap()
                .id
        }

        fn set_default(&self, id: Option<i32>) {
            self.runtime
                .block_on(library::set_default(&self.manager, id))
                .unwrap();
        }

        fn schedule(&self, playlist_id: i32, start: &str, end: &str, hard_cut: bool) -> i32 {
            let entry = ScheduleEntry {
                playlist_id,
                start_at: start.to_string(),
                end_at: end.to_string(),
                hard_cut,
                ..ScheduleEntry::default()
            };

            self.runtime
                .block_on(library::create_entry(&self.manager, entry))
                .unwrap()
                .id
        }

        fn start(&self, time: &str) -> ScheduledProgram {
            with_mock_time(time, || {
                self.runtime
                    .block_on(ScheduledProgram::new(self.manager.clone()))
            })
        }

        /// Name and playtime of the clip that starts at `time`.
        fn play(&self, program: &mut ScheduledProgram, time: &str) -> (String, f64) {
            let node = with_mock_time(time, || self.runtime.block_on(program.next())).unwrap();
            let name = node.source.rsplit('/').next().unwrap_or_default();

            // The mocked clock keeps running while the test does.
            let playtime = ((node.out - node.seek) * 10.0).round() / 10.0;

            (name.to_string(), playtime)
        }

        fn needs_interruption(&self, time: &str) -> bool {
            with_mock_time(time, || {
                let now = time_now(&Some(TimeZone::UTC)).timestamp();

                self.manager.schedule.needs_interruption(now, LOOKAHEAD)
            })
        }

        fn on_air(&self) -> (&'static str, Option<String>) {
            let status = self.manager.schedule.status().unwrap();

            (status.source, status.playlist_name)
        }
    }

    impl Drop for Channel {
        fn drop(&mut self) {
            let storage = self
                .runtime
                .block_on(self.manager.config.read())
                .channel
                .storage
                .clone();
            let _ = std::fs::remove_dir_all(storage);
        }
    }

    fn played(name: &str, seconds: f64) -> (String, f64) {
        (name.to_string(), seconds)
    }

    #[test]
    fn a_restarted_playout_joins_a_playlist_at_the_elapsed_time() {
        let program = [clip(0.0, 60.0), clip(10.0, 40.0), clip(0.0, 30.0)];

        // 60 + 30 + 30 seconds.
        assert_eq!(position_at(&program, 0.0, false), Some((0, 0.0)));
        assert_eq!(position_at(&program, 59.0, false), Some((0, 59.0)));
        assert_eq!(position_at(&program, 60.0, false), Some((1, 0.0)));
        assert_eq!(position_at(&program, 100.0, false), Some((2, 10.0)));
        // A playlist that plays once is through, a looped one starts over.
        assert_eq!(position_at(&program, 119.5, false), None);
        assert_eq!(position_at(&program, 500.0, false), None);
        assert_eq!(position_at(&program, 125.0, true), Some((0, 5.0)));
        assert_eq!(
            position_at(&program, 120.0 * 7.0 + 61.0, true),
            Some((1, 1.0))
        );
        assert_eq!(position_at(&[], 10.0, true), None);
        assert_eq!(position_at(&[clip(5.0, 5.0)], 10.0, true), None);
    }

    #[test]
    fn an_entry_cuts_the_default_and_the_default_continues_where_it_stopped() {
        let channel = Channel::new();
        let default =
            channel.playlist("Default", true, &[("a", 600.0), ("b", 600.0), ("c", 600.0)]);
        let special = channel.playlist("Special", true, &[("s1", 300.0), ("s2", 300.0)]);

        channel.set_default(Some(default));
        channel.schedule(special, "2026-12-02T14:00:00", "2026-12-02T14:10:00", true);

        let mut program = channel.start("2026-12-02T13:45:00+00:00");

        assert_eq!(
            channel.play(&mut program, "2026-12-02T13:45:00+00:00"),
            played("a", 600.0)
        );
        assert_eq!(channel.on_air(), ("default", Some("Default".to_string())));
        // The clip would play until 14:05 and is cut for the entry at 14:00.
        assert_eq!(
            channel.play(&mut program, "2026-12-02T13:55:00+00:00"),
            played("b", 300.0)
        );
        assert!(!channel.needs_interruption("2026-12-02T13:59:00+00:00"));
        // The engine may ask for the next clip a moment early.
        assert_eq!(
            channel.play(&mut program, "2026-12-02T13:59:59.500+00:00"),
            played("s1", 300.0)
        );
        assert_eq!(channel.on_air(), ("schedule", Some("Special".to_string())));
        assert!(!channel.needs_interruption("2026-12-02T13:59:59.700+00:00"));
        assert!(!channel.needs_interruption("2026-12-02T14:03:00+00:00"));
        assert_eq!(
            channel.play(&mut program, "2026-12-02T14:05:00+00:00"),
            played("s2", 300.0)
        );
        // Back to the default after the clip that was on air before.
        assert_eq!(
            channel.play(&mut program, "2026-12-02T14:10:00+00:00"),
            played("c", 600.0)
        );
        assert_eq!(channel.on_air(), ("default", Some("Default".to_string())));
        assert_eq!(
            channel.play(&mut program, "2026-12-02T14:20:00+00:00"),
            played("a", 600.0)
        );
    }

    #[test]
    fn a_looped_entry_is_cut_at_its_end() {
        let channel = Channel::new();
        let special = channel.playlist("Special", true, &[("s1", 400.0)]);

        channel.schedule(special, "2026-12-02T14:00:00", "2026-12-02T14:10:00", true);

        let mut program = channel.start("2026-12-02T14:00:00+00:00");

        assert_eq!(
            channel.play(&mut program, "2026-12-02T14:00:00+00:00"),
            played("s1", 400.0)
        );
        assert_eq!(
            channel.play(&mut program, "2026-12-02T14:06:40+00:00"),
            played("s1", 200.0)
        );

        // Without a default playlist the filler follows.
        let (source, _) = channel.play(&mut program, "2026-12-02T14:10:00+00:00");

        assert_eq!(source, "");
        assert_eq!(channel.on_air(), ("filler", None));
    }

    #[test]
    fn an_entry_that_waits_lets_the_clip_on_air_finish() {
        let channel = Channel::new();
        let default = channel.playlist("Default", true, &[("a", 600.0), ("b", 600.0)]);
        let special = channel.playlist("Special", true, &[("s1", 400.0)]);

        channel.set_default(Some(default));
        channel.schedule(special, "2026-12-02T14:00:00", "2026-12-02T14:10:00", false);

        let mut program = channel.start("2026-12-02T13:55:00+00:00");

        assert_eq!(
            channel.play(&mut program, "2026-12-02T13:55:00+00:00"),
            played("a", 600.0)
        );
        assert!(!channel.needs_interruption("2026-12-02T14:02:00+00:00"));
        // Neither is the last clip of the entry cut at its end.
        assert_eq!(
            channel.play(&mut program, "2026-12-02T14:05:00+00:00"),
            played("s1", 400.0)
        );
        assert!(!channel.needs_interruption("2026-12-02T14:11:00+00:00"));
        assert_eq!(
            channel.play(&mut program, "2026-12-02T14:11:40+00:00"),
            played("b", 600.0)
        );
    }

    #[test]
    fn a_playlist_that_plays_once_hands_over_to_the_default() {
        let channel = Channel::new();
        let default = channel.playlist("Default", true, &[("a", 600.0)]);
        let once = channel.playlist("Once", false, &[("f1", 120.0), ("f2", 120.0)]);

        channel.set_default(Some(default));
        channel.schedule(once, "2026-12-02T14:00:00", "2026-12-02T15:00:00", true);

        let mut program = channel.start("2026-12-02T14:00:00+00:00");

        assert_eq!(
            channel.play(&mut program, "2026-12-02T14:00:00+00:00"),
            played("f1", 120.0)
        );
        assert_eq!(
            channel.play(&mut program, "2026-12-02T14:02:00+00:00"),
            played("f2", 120.0)
        );
        // The last clip is not interrupted when it ends a moment late.
        assert!(!channel.needs_interruption("2026-12-02T14:04:00.300+00:00"));
        assert_eq!(
            channel.play(&mut program, "2026-12-02T14:04:00.300+00:00"),
            played("a", 600.0)
        );
        assert_eq!(channel.on_air(), ("default", Some("Default".to_string())));
        // It does not start again within the same occurrence.
        assert_eq!(
            channel.play(&mut program, "2026-12-02T14:14:00+00:00"),
            played("a", 600.0)
        );
    }

    #[test]
    fn a_restarted_playout_continues_an_entry_at_the_current_time() {
        let channel = Channel::new();
        let default = channel.playlist("Default", true, &[("a", 600.0)]);
        let once = channel.playlist("Once", false, &[("f1", 120.0), ("f2", 120.0)]);
        let looped = channel.playlist("Looped", true, &[("l1", 120.0), ("l2", 120.0)]);

        channel.set_default(Some(default));
        channel.schedule(once, "2026-12-02T14:00:00", "2026-12-02T15:00:00", true);
        channel.schedule(looped, "2026-12-02T16:00:00", "2026-12-02T17:00:00", true);

        for (time, expected) in [
            ("2026-12-02T14:01:00+00:00", played("f1", 60.0)),
            ("2026-12-02T14:03:30+00:00", played("f2", 30.0)),
            // The playlist was through before the playout started.
            ("2026-12-02T14:10:00+00:00", played("a", 600.0)),
            // 310 seconds into a loop of 240: 70 seconds into the first clip.
            ("2026-12-02T16:05:10+00:00", played("l1", 50.0)),
            ("2026-12-02T16:07:30+00:00", played("l2", 30.0)),
        ] {
            channel.manager.list_init.store(true, Ordering::SeqCst);

            let mut program = channel.start(time);

            assert_eq!(channel.play(&mut program, time), expected, "{time}");
        }
    }

    #[test]
    fn calendar_changes_reach_the_clip_on_air() {
        let channel = Channel::new();
        let mut program = channel.start("2026-12-02T13:00:00+00:00");

        // Nothing to play: the filler, until a default playlist is set.
        let (source, _) = channel.play(&mut program, "2026-12-02T13:00:00+00:00");

        assert_eq!(source, "");
        assert!(!channel.needs_interruption("2026-12-02T13:00:05+00:00"));

        let default = channel.playlist("Default", true, &[("a", 600.0), ("b", 600.0)]);

        channel.set_default(Some(default));

        assert!(channel.needs_interruption("2026-12-02T13:00:05+00:00"));
        assert_eq!(
            channel.play(&mut program, "2026-12-02T13:00:05+00:00"),
            played("a", 600.0)
        );

        // An entry that starts right away interrupts the clip, one that
        // waits does not.
        let special = channel.playlist("Special", true, &[("s1", 300.0), ("s2", 300.0)]);
        let waiting =
            channel.schedule(special, "2026-12-02T13:01:00", "2026-12-02T14:00:00", false);

        assert!(!channel.needs_interruption("2026-12-02T13:02:00+00:00"));

        channel
            .runtime
            .block_on(library::delete_entry(&channel.manager, waiting))
            .unwrap();

        let entry = channel.schedule(special, "2026-12-02T13:01:00", "2026-12-02T14:00:00", true);

        assert!(channel.needs_interruption("2026-12-02T13:02:00+00:00"));
        assert_eq!(
            channel.play(&mut program, "2026-12-02T13:02:00+00:00"),
            played("s1", 300.0)
        );

        // An edited playlist continues behind the clip on air.
        let edited = serde_json::from_value(json!({
            "name": "Special",
            "looped": true,
            "program": [
                {"source": "rtmp://example.invalid/n1", "in": 0.0, "out": 100.0, "duration": 100.0},
                {"source": "rtmp://example.invalid/n2", "in": 0.0, "out": 100.0, "duration": 100.0},
                {"source": "rtmp://example.invalid/n3", "in": 0.0, "out": 100.0, "duration": 100.0},
            ],
        }))
        .unwrap();

        channel
            .runtime
            .block_on(library::update_playlist(&channel.manager, special, edited))
            .unwrap();

        assert!(!channel.needs_interruption("2026-12-02T13:03:00+00:00"));
        assert_eq!(
            channel.play(&mut program, "2026-12-02T13:07:00+00:00"),
            played("n2", 100.0)
        );

        // Removing the entry on air returns to the default at once.
        channel
            .runtime
            .block_on(library::delete_entry(&channel.manager, entry))
            .unwrap();

        assert!(channel.needs_interruption("2026-12-02T13:08:00+00:00"));
        assert_eq!(
            channel.play(&mut program, "2026-12-02T13:08:00+00:00"),
            played("b", 600.0)
        );
    }
}
