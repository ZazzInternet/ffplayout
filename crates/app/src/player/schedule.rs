//! The calendar of a running channel: what it has loaded and what is on air.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex as StdMutex, PoisonError, RwLock as StdRwLock},
};

use jiff::{SignedDuration, Timestamp, tz::TimeZone};
use serde::Serialize;
use sqlx::SqlitePool;

use crate::{
    db::{handles, models::StoredPlaylist},
    utils::{
        errors::ProcessError,
        schedule::{Calendar, Occurrence},
        time_machine::default_channel_timezone,
    },
};

/// Where the clips on air come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceKey {
    /// One occurrence of a calendar entry, identified by its start, and the
    /// playlist it puts on air.
    Slot {
        entry_id: i32,
        start_ms: i64,
        playlist_id: i32,
    },
    /// The default playlist, while nothing is scheduled.
    Default { playlist_id: i32 },
    /// Neither an entry nor a default playlist has something to play.
    Filler,
}

impl SourceKey {
    pub fn slot(occurrence: &Occurrence) -> Self {
        let (entry_id, start_ms) = occurrence.key();

        Self::Slot {
            entry_id,
            start_ms,
            playlist_id: occurrence.playlist_id,
        }
    }
}

/// The source of the clip on air, as the play loop selected it.
#[derive(Clone, Debug, PartialEq)]
pub struct OnAir {
    pub key: SourceKey,
    pub playlist_id: Option<i32>,
    /// A calendar entry that cuts the clip on air at its start and end.
    pub hard_cut: bool,
    /// When the calendar puts another source on air.
    pub until: Option<Timestamp>,
}

/// What the status reports about the source on air.
#[derive(Clone, Debug, Serialize)]
pub struct OnAirStatus {
    /// `schedule`, `default` or `filler`.
    pub source: &'static str,
    pub entry_id: Option<i32>,
    pub playlist_id: Option<i32>,
    pub playlist_name: Option<String>,
    /// Wall-clock time of the channel (`YYYY-MM-DDTHH:MM:SS`) at which the
    /// calendar puts another source on air.
    pub until: Option<String>,
}

/// Playlists and calendar entries of a channel as they were last stored.
#[derive(Debug, Default)]
pub struct ScheduleData {
    pub calendar: Calendar,
    pub playlists: HashMap<i32, Arc<StoredPlaylist>>,
}

#[derive(Debug, Default)]
struct RuntimeState {
    /// The source of the clip on air, until the calendar interrupts it.
    on_air: Option<OnAir>,
    /// The source the status names; it stays while one clip replaces another.
    shown: Option<OnAir>,
    /// The next clip of every source that has been on air.
    cursors: HashMap<SourceKey, usize>,
    /// Occurrences whose playlist played once and is through.
    finished: HashSet<(i32, i64)>,
    /// The calendar interrupted the clip on air.
    interrupted: bool,
}

/// Calendar state shared by the play loop, its watcher and the API.
#[derive(Debug, Default)]
pub struct ScheduleRuntime {
    data: StdRwLock<Arc<ScheduleData>>,
    state: StdMutex<RuntimeState>,
}

impl ScheduleRuntime {
    /// Reads the stored playlists and calendar entries of the channel.
    pub async fn reload(
        &self,
        pool: &SqlitePool,
        channel_id: i32,
        timezone: &Option<TimeZone>,
    ) -> Result<(), ProcessError> {
        let playlists = handles::select_stored_playlists(pool, channel_id).await?;
        let entries = handles::select_schedule(pool, channel_id).await?;
        let timezone = timezone.clone().unwrap_or_else(default_channel_timezone);
        let data = ScheduleData {
            calendar: Calendar::new(Some(timezone), &playlists, entries),
            playlists: playlists
                .into_iter()
                .map(|playlist| (playlist.id, Arc::new(playlist)))
                .collect(),
        };

        *self.data.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(data);

        Ok(())
    }

    pub fn data(&self) -> Arc<ScheduleData> {
        self.data
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn state(&self) -> std::sync::MutexGuard<'_, RuntimeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn on_air(&self) -> Option<OnAir> {
        self.state().on_air.clone()
    }

    /// Records the source of the clip that starts now. Returns whether the
    /// calendar had interrupted the previous clip.
    pub fn set_on_air(&self, on_air: OnAir) -> bool {
        let mut state = self.state();

        state.shown = Some(on_air.clone());
        state.on_air = Some(on_air);

        std::mem::take(&mut state.interrupted)
    }

    /// The play loop no longer plays from the calendar.
    pub fn clear_on_air(&self) {
        let mut state = self.state();

        state.on_air = None;
        state.shown = None;
    }

    /// Whether the play loop plays the prepared playlists by calendar.
    pub fn is_active(&self) -> bool {
        self.state().shown.is_some()
    }

    /// The watcher interrupted the clip on air. Until the play loop reports
    /// its next clip there is nothing left to interrupt.
    pub fn mark_interrupted(&self) {
        let mut state = self.state();

        state.on_air = None;
        state.interrupted = true;
    }

    pub fn cursor(&self, key: SourceKey) -> Option<usize> {
        self.state().cursors.get(&key).copied()
    }

    pub fn set_cursor(&self, key: SourceKey, next_index: usize) {
        self.state().cursors.insert(key, next_index);
    }

    pub fn is_finished(&self, occurrence: &Occurrence) -> bool {
        self.state().finished.contains(&occurrence.key())
    }

    pub fn mark_finished(&self, occurrence: &Occurrence) {
        self.state().finished.insert(occurrence.key());
    }

    /// Forgets occurrences that ended before `now`.
    pub fn forget_past(&self, calendar: &Calendar, now: Timestamp) {
        let mut state = self.state();

        if state.finished.is_empty() && state.cursors.len() < 64 {
            return;
        }

        let current: HashSet<(i32, i64)> = calendar
            .candidates_at(now)
            .iter()
            .map(Occurrence::key)
            .collect();

        state.finished.retain(|key| current.contains(key));
        state.cursors.retain(|key, _| match key {
            SourceKey::Slot {
                entry_id, start_ms, ..
            } => current.contains(&(*entry_id, *start_ms)),
            SourceKey::Default { .. } | SourceKey::Filler => true,
        });
    }

    /// The occurrence that should be on air at `at`: the one that started
    /// last, has something to play and is not through.
    pub fn occurrence_at(&self, data: &ScheduleData, at: Timestamp) -> Option<Occurrence> {
        data.calendar
            .candidates_at(at)
            .into_iter()
            .find(|occurrence| {
                data.playlists
                    .get(&occurrence.playlist_id)
                    .is_some_and(|playlist| !playlist.program.is_empty())
                    && !self.is_finished(occurrence)
            })
    }

    /// The source that should be on air at `at`.
    pub fn source_at(&self, data: &ScheduleData, at: Timestamp) -> (SourceKey, Option<Occurrence>) {
        if let Some(occurrence) = self.occurrence_at(data, at) {
            return (SourceKey::slot(&occurrence), Some(occurrence));
        }

        let default = data
            .calendar
            .default_playlist()
            .filter(|id| {
                data.playlists
                    .get(id)
                    .is_some_and(|playlist| !playlist.program.is_empty())
            })
            .map(|playlist_id| SourceKey::Default { playlist_id });

        (default.unwrap_or(SourceKey::Filler), None)
    }

    /// Whether the clip on air has to be interrupted now, because the
    /// calendar wants another source and does not wait for the clip to end.
    ///
    /// The play loop selects a source up to `tolerance` before its start, so
    /// the source wanted then is as right as the one wanted now. A clip that
    /// was cut for a change ends by itself within the same time after it;
    /// only a clip that keeps playing is interrupted.
    pub fn needs_interruption(&self, now: Timestamp, tolerance: SignedDuration) -> bool {
        let Some(on_air) = self.on_air() else {
            return false;
        };
        let data = self.data();
        let (wanted, occurrence) = self.source_at(&data, now);
        let still_right = |at: Timestamp| self.source_at(&data, at).0 == on_air.key;

        if wanted == on_air.key || still_right(now + tolerance) || still_right(now - tolerance) {
            return false;
        }

        match (on_air.key, occurrence) {
            // The filler is no programme anyone wants to see the end of.
            (SourceKey::Filler, _) => true,
            (_, Some(occurrence)) => occurrence.hard_cut,
            (_, None) => on_air.hard_cut,
        }
    }

    pub fn status(&self) -> Option<OnAirStatus> {
        let on_air = self.state().shown.clone()?;
        let data = self.data();
        let (source, entry_id) = match on_air.key {
            SourceKey::Slot { entry_id, .. } => ("schedule", Some(entry_id)),
            SourceKey::Default { .. } => ("default", None),
            SourceKey::Filler => ("filler", None),
        };

        Some(OnAirStatus {
            source,
            entry_id,
            playlist_id: on_air.playlist_id,
            playlist_name: on_air
                .playlist_id
                .and_then(|id| data.playlists.get(&id))
                .map(|playlist| playlist.name.clone()),
            until: on_air.until.map(|until| data.calendar.wall_clock(until)),
        })
    }
}
