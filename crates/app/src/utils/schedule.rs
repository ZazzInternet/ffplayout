//! Which prepared playlist is on air at which time.
//!
//! The calendar entries of a channel put playlists on air for a time span,
//! once or repeated on weekdays. Where entries overlap, the one that started
//! last is on air, so a short special sits on top of a long campaign. Outside
//! of all entries the default playlist plays, and without one the filler.

use std::collections::HashMap;

use jiff::{
    SignedDuration, Timestamp, ToSpan,
    civil::{Date, DateTime},
    tz::TimeZone,
};
use serde::Serialize;

use crate::db::models::{ScheduleEntry, StoredPlaylist};

/// A playlist as far as the calendar needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistInfo {
    pub name: String,
    pub looped: bool,
    /// Seconds one pass through the playlist takes.
    pub length: f64,
}

/// One time span in which a calendar entry puts its playlist on air.
#[derive(Clone, Debug, PartialEq)]
pub struct Occurrence {
    pub entry_id: i32,
    pub playlist_id: i32,
    pub start: Timestamp,
    pub end: Timestamp,
    pub hard_cut: bool,
}

impl Occurrence {
    pub fn contains(&self, at: Timestamp) -> bool {
        self.start <= at && at < self.end
    }

    /// Identifies this occurrence among the repetitions of its entry.
    pub fn key(&self) -> (i32, i64) {
        (self.entry_id, self.start.as_millisecond())
    }
}

/// What the timeline shows for a time span.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentKind {
    /// A calendar entry is on air.
    Schedule,
    /// Nothing is scheduled; the default playlist is on air.
    Default,
    /// Nothing is scheduled and no default exists.
    Filler,
}

/// A span of the timeline with one source on air.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub start: Timestamp,
    pub end: Timestamp,
    pub kind: SegmentKind,
    pub entry_id: Option<i32>,
    pub playlist_id: Option<i32>,
}

/// The calendar of one channel, ready to be asked about any point in time.
#[derive(Clone, Debug, Default)]
pub struct Calendar {
    timezone: Option<TimeZone>,
    entries: Vec<ScheduleEntry>,
    playlists: HashMap<i32, PlaylistInfo>,
    default_playlist: Option<i32>,
}

impl Calendar {
    pub fn new(
        timezone: Option<TimeZone>,
        playlists: &[StoredPlaylist],
        entries: Vec<ScheduleEntry>,
    ) -> Self {
        Self {
            timezone,
            entries,
            // An empty default has nothing to play: the filler plays instead.
            default_playlist: playlists
                .iter()
                .find(|playlist| playlist.is_default && !playlist.program.is_empty())
                .map(|playlist| playlist.id),
            playlists: playlists
                .iter()
                .map(|playlist| {
                    let info = PlaylistInfo {
                        name: playlist.name.clone(),
                        looped: playlist.looped,
                        length: playlist.length(),
                    };

                    (playlist.id, info)
                })
                .collect(),
        }
    }

    pub fn default_playlist(&self) -> Option<i32> {
        self.default_playlist
    }

    pub fn playlist(&self, id: i32) -> Option<&PlaylistInfo> {
        self.playlists.get(&id)
    }

    fn timezone(&self) -> TimeZone {
        self.timezone.clone().unwrap_or(TimeZone::UTC)
    }

    /// A point in time as the wall-clock time of the channel.
    pub fn wall_clock(&self, timestamp: Timestamp) -> String {
        timestamp
            .to_zoned_datetime(self.timezone())
            .strftime("%Y-%m-%dT%H:%M:%S")
            .to_string()
    }

    /// The point in time of a wall-clock time of the channel.
    pub fn instant(&self, wall_clock: DateTime) -> Option<Timestamp> {
        wall_clock
            .to_zoned_datetime(self.timezone())
            .ok()
            .map(|zoned| zoned.timestamp())
    }

    /// The occurrences of one entry that overlap `from..to`.
    fn entry_occurrences(
        &self,
        entry: &ScheduleEntry,
        from: Timestamp,
        to: Timestamp,
        found: &mut Vec<Occurrence>,
    ) {
        let (Some(start), Some(end)) = (entry.start(), entry.end()) else {
            return;
        };
        let mut add = |start: DateTime, end: DateTime| {
            let (Some(start), Some(end)) = (self.instant(start), self.instant(end)) else {
                return;
            };

            if start < to && from < end {
                found.push(Occurrence {
                    entry_id: entry.id,
                    playlist_id: entry.playlist_id,
                    start,
                    end,
                    hard_cut: entry.hard_cut,
                });
            }
        };

        if entry.weekdays.is_empty() {
            add(start, end);

            return;
        }

        // A repetition keeps its wall-clock times: it ends the same number of
        // days after its start, at the same time of day.
        let length_days = end.date().duration_since(start.date()).as_hours() / 24;
        let zone = self.timezone();
        let first_day = from
            .to_zoned_datetime(zone.clone())
            .date()
            .saturating_sub((length_days + 1).days())
            .max(start.date());
        let mut last_day = to.to_zoned_datetime(zone).date();

        if let Some(until) = entry.last_repeat_day() {
            last_day = last_day.min(until);
        }

        let mut day = first_day;

        while day <= last_day {
            if entry
                .weekdays
                .contains(&day.weekday().to_monday_one_offset())
            {
                let ends_on = day.saturating_add(length_days.days());

                add(
                    day.to_datetime(start.time()),
                    ends_on.to_datetime(end.time()),
                );
            }

            let Ok(next) = day.tomorrow() else {
                break;
            };

            day = next;
        }
    }

    /// All occurrences that overlap `from..to`.
    pub fn occurrences(&self, from: Timestamp, to: Timestamp) -> Vec<Occurrence> {
        let mut found = Vec::new();

        for entry in &self.entries {
            self.entry_occurrences(entry, from, to, &mut found);
        }

        found
    }

    /// The occurrences that cover `at`, the one that is on air first.
    pub fn candidates_at(&self, at: Timestamp) -> Vec<Occurrence> {
        let mut candidates = self.occurrences(at, at + SignedDuration::from_millis(1));

        candidates.retain(|occurrence| occurrence.contains(at));
        candidates.sort_by_key(|occurrence| std::cmp::Reverse(priority(occurrence)));

        candidates
    }

    /// When a playlist that plays once is through, if that is before the end
    /// of its occurrence.
    pub fn content_end(&self, occurrence: &Occurrence) -> Timestamp {
        let Some(playlist) = self.playlists.get(&occurrence.playlist_id) else {
            return occurrence.start;
        };

        if playlist.looped && playlist.length > 0.0 {
            return occurrence.end;
        }

        let through = occurrence
            .start
            .saturating_add(SignedDuration::from_secs_f64(playlist.length.max(0.0)))
            .unwrap_or(occurrence.end);

        through.min(occurrence.end)
    }

    /// The earliest moment in `after..until` at which the clip on air has to
    /// be cut: the end of the occurrence on air, or the start of another one.
    pub fn next_hard_cut(
        &self,
        on_air: Option<&Occurrence>,
        after: Timestamp,
        until: Timestamp,
    ) -> Option<Timestamp> {
        let own_end = on_air
            .filter(|occurrence| occurrence.hard_cut)
            .map(|occurrence| occurrence.end);
        let next_start = self
            .occurrences(after, until)
            .into_iter()
            .filter(|occurrence| occurrence.hard_cut && occurrence.start > after)
            .filter(|occurrence| self.content_end(occurrence) > occurrence.start)
            .map(|occurrence| occurrence.start)
            .min();

        [own_end, next_start]
            .into_iter()
            .flatten()
            .filter(|cut| *cut > after && *cut < until)
            .min()
    }

    /// What is on air in `from..to`, as consecutive segments without gaps.
    ///
    /// A playlist that plays once is shown from the start of its occurrence
    /// until it is through, as it plays on air.
    pub fn timeline(&self, from: Timestamp, to: Timestamp) -> Vec<Segment> {
        if from >= to {
            return Vec::new();
        }

        let occurrences: Vec<(Occurrence, Timestamp)> = self
            .occurrences(from, to)
            .into_iter()
            .map(|occurrence| {
                let end = self.content_end(&occurrence);

                (occurrence, end)
            })
            .filter(|(occurrence, end)| *end > occurrence.start)
            .collect();
        let mut marks: Vec<Timestamp> = occurrences
            .iter()
            .flat_map(|(occurrence, end)| [occurrence.start, *end])
            .filter(|mark| *mark > from && *mark < to)
            .collect();

        marks.push(from);
        marks.push(to);
        marks.sort_unstable();
        marks.dedup();

        let mut segments: Vec<Segment> = Vec::new();

        for span in marks.windows(2) {
            let (start, end) = (span[0], span[1]);
            let on_air = occurrences
                .iter()
                .filter(|(occurrence, content_end)| {
                    occurrence.start <= start && start < *content_end
                })
                .max_by_key(|(occurrence, _)| priority(occurrence));
            let segment = match on_air {
                Some((occurrence, _)) => Segment {
                    start,
                    end,
                    kind: SegmentKind::Schedule,
                    entry_id: Some(occurrence.entry_id),
                    playlist_id: Some(occurrence.playlist_id),
                },
                None => Segment {
                    start,
                    end,
                    kind: if self.default_playlist.is_some() {
                        SegmentKind::Default
                    } else {
                        SegmentKind::Filler
                    },
                    entry_id: None,
                    playlist_id: self.default_playlist,
                },
            };

            match segments.last_mut() {
                Some(last)
                    if continues(last, &segment, on_air.map(|(occurrence, _)| occurrence)) =>
                {
                    last.end = end;
                }
                _ => segments.push(segment),
            }
        }

        segments
    }
}

/// Later starts win; entries created later win among equal starts.
fn priority(occurrence: &Occurrence) -> (Timestamp, i32) {
    (occurrence.start, occurrence.entry_id)
}

/// Whether `next` shows the same source as `last` without a new start in
/// between, so both are one segment.
fn continues(last: &Segment, next: &Segment, occurrence: Option<&Occurrence>) -> bool {
    let same_source = last.kind == next.kind
        && last.entry_id == next.entry_id
        && last.playlist_id == next.playlist_id;
    let starts_anew = occurrence.is_some_and(|occurrence| occurrence.start == next.start);

    same_source && !starts_anew
}

/// The day of a wall-clock timestamp in the stored form, for tests and logs.
pub fn civil_day(timestamp: Timestamp, timezone: &Option<TimeZone>) -> Date {
    timestamp
        .to_zoned_datetime(timezone.clone().unwrap_or(TimeZone::UTC))
        .date()
}

#[cfg(test)]
mod tests {
    use sqlx::types::Json;

    use super::*;
    use crate::player::utils::Media;

    const ZONE: &str = "America/Sao_Paulo";

    fn zone() -> Option<TimeZone> {
        Some(TimeZone::get(ZONE).unwrap())
    }

    /// A wall-clock time of the channel as a point in time.
    fn at(wall_clock: &str) -> Timestamp {
        wall_clock
            .parse::<DateTime>()
            .unwrap()
            .to_zoned_datetime(zone().unwrap())
            .unwrap()
            .timestamp()
    }

    fn playlist(id: i32, looped: bool, length: f64, is_default: bool) -> StoredPlaylist {
        StoredPlaylist {
            id,
            name: format!("Playlist {id}"),
            looped,
            is_default,
            program: Json(vec![Media {
                out: length,
                duration: length,
                ..Media::default()
            }]),
            ..StoredPlaylist::default()
        }
    }

    fn entry(id: i32, playlist_id: i32, start: &str, end: &str) -> ScheduleEntry {
        ScheduleEntry {
            id,
            playlist_id,
            start_at: start.to_string(),
            end_at: end.to_string(),
            hard_cut: true,
            ..ScheduleEntry::default()
        }
    }

    fn weekly(mut entry: ScheduleEntry, weekdays: &[i8], until: Option<&str>) -> ScheduleEntry {
        entry.weekdays = Json(weekdays.to_vec());
        entry.repeat_until = until.map(str::to_string);

        entry
    }

    fn calendar(entries: Vec<ScheduleEntry>) -> Calendar {
        let playlists = [
            playlist(1, true, 600.0, true),
            playlist(2, true, 600.0, false),
            playlist(3, true, 600.0, false),
            // Plays once and takes one hour.
            playlist(4, false, 3600.0, false),
        ];

        Calendar::new(zone(), &playlists, entries)
    }

    fn on_air(calendar: &Calendar, wall_clock: &str) -> Option<i32> {
        calendar
            .candidates_at(at(wall_clock))
            .first()
            .map(|occurrence| occurrence.playlist_id)
    }

    #[test]
    fn an_entry_is_on_air_from_its_start_until_its_end() {
        let calendar = calendar(vec![entry(
            1,
            2,
            "2026-12-02T14:00:00",
            "2026-12-02T17:00:00",
        )]);

        assert_eq!(on_air(&calendar, "2026-12-02T13:59:59"), None);
        assert_eq!(on_air(&calendar, "2026-12-02T14:00:00"), Some(2));
        assert_eq!(on_air(&calendar, "2026-12-02T16:59:59"), Some(2));
        assert_eq!(on_air(&calendar, "2026-12-02T17:00:00"), None);
    }

    #[test]
    fn the_entry_that_started_last_is_on_air() {
        // Until Christmas one playlist, with a special on one afternoon.
        let calendar = calendar(vec![
            entry(1, 2, "2026-12-02T10:00:00", "2026-12-25T00:00:00"),
            entry(2, 3, "2026-12-05T14:00:00", "2026-12-05T17:00:00"),
        ]);

        assert_eq!(on_air(&calendar, "2026-12-05T13:00:00"), Some(2));
        assert_eq!(on_air(&calendar, "2026-12-05T15:00:00"), Some(3));
        assert_eq!(on_air(&calendar, "2026-12-05T17:00:00"), Some(2));
        assert_eq!(on_air(&calendar, "2026-12-25T00:00:00"), None);

        let candidates = calendar.candidates_at(at("2026-12-05T15:00:00"));

        assert_eq!(
            candidates
                .iter()
                .map(|occurrence| occurrence.entry_id)
                .collect::<Vec<_>>(),
            vec![2, 1]
        );
    }

    #[test]
    fn a_weekend_entry_repeats_every_week_until_its_last_day() {
        // 2026-12-05 is a Saturday. Saturday 00:00 until Monday 00:00.
        let weekend = weekly(
            entry(1, 2, "2026-12-05T00:00:00", "2026-12-07T00:00:00"),
            &[6],
            Some("2026-12-19"),
        );
        let calendar = calendar(vec![weekend]);

        assert_eq!(on_air(&calendar, "2026-12-04T23:59:59"), None);
        assert_eq!(on_air(&calendar, "2026-12-05T00:00:00"), Some(2));
        assert_eq!(on_air(&calendar, "2026-12-06T23:59:59"), Some(2));
        assert_eq!(on_air(&calendar, "2026-12-07T00:00:00"), None);
        assert_eq!(on_air(&calendar, "2026-12-13T12:00:00"), Some(2));
        // The last repetition starts on the 19th and still plays to its end.
        assert_eq!(on_air(&calendar, "2026-12-20T12:00:00"), Some(2));
        assert_eq!(on_air(&calendar, "2026-12-26T12:00:00"), None);
        // No repetition before the first one.
        assert_eq!(on_air(&calendar, "2026-11-28T12:00:00"), None);
    }

    #[test]
    fn a_daily_entry_can_run_over_midnight() {
        let nightly = weekly(
            entry(1, 2, "2026-12-01T22:00:00", "2026-12-02T02:00:00"),
            &[1, 2, 3, 4, 5, 6, 7],
            None,
        );
        let calendar = calendar(vec![nightly]);

        assert_eq!(on_air(&calendar, "2026-12-10T21:59:59"), None);
        assert_eq!(on_air(&calendar, "2026-12-10T23:00:00"), Some(2));
        assert_eq!(on_air(&calendar, "2026-12-11T01:59:59"), Some(2));
        assert_eq!(on_air(&calendar, "2026-12-11T02:00:00"), None);
    }

    #[test]
    fn the_timeline_falls_back_to_the_default_and_to_the_filler() {
        let entries = vec![entry(1, 2, "2026-12-02T14:00:00", "2026-12-02T17:00:00")];
        let day = (at("2026-12-02T00:00:00"), at("2026-12-03T00:00:00"));
        let kinds = |calendar: &Calendar| {
            calendar
                .timeline(day.0, day.1)
                .iter()
                .map(|segment| (segment.kind, segment.playlist_id))
                .collect::<Vec<_>>()
        };
        let with_default = calendar(entries.clone());

        assert_eq!(
            kinds(&with_default),
            vec![
                (SegmentKind::Default, Some(1)),
                (SegmentKind::Schedule, Some(2)),
                (SegmentKind::Default, Some(1)),
            ]
        );

        let segments = with_default.timeline(day.0, day.1);

        assert_eq!(segments[0].start, day.0);
        assert_eq!(segments[1].start, at("2026-12-02T14:00:00"));
        assert_eq!(segments[1].end, at("2026-12-02T17:00:00"));
        assert_eq!(segments[2].end, day.1);

        let mut empty_default = playlist(1, true, 600.0, true);

        empty_default.program = Json(vec![]);

        let with_empty_default = Calendar::new(
            zone(),
            &[empty_default, playlist(2, true, 600.0, false)],
            entries.clone(),
        );

        assert_eq!(kinds(&with_empty_default)[0], (SegmentKind::Filler, None));

        let without_default = Calendar::new(zone(), &[playlist(2, true, 600.0, false)], entries);

        assert_eq!(
            kinds(&without_default),
            vec![
                (SegmentKind::Filler, None),
                (SegmentKind::Schedule, Some(2)),
                (SegmentKind::Filler, None),
            ]
        );
    }

    #[test]
    fn the_timeline_returns_to_the_entry_below_a_special() {
        let calendar = calendar(vec![
            entry(1, 2, "2026-12-02T10:00:00", "2026-12-25T00:00:00"),
            entry(2, 3, "2026-12-05T14:00:00", "2026-12-05T17:00:00"),
        ]);
        let segments = calendar.timeline(at("2026-12-05T00:00:00"), at("2026-12-06T00:00:00"));

        assert_eq!(
            segments
                .iter()
                .map(|segment| segment.entry_id)
                .collect::<Vec<_>>(),
            vec![Some(1), Some(2), Some(1)]
        );
    }

    #[test]
    fn a_playlist_that_plays_once_frees_the_rest_of_its_time() {
        let calendar = calendar(vec![entry(
            1,
            4,
            "2026-12-02T14:00:00",
            "2026-12-02T17:00:00",
        )]);
        let segments = calendar.timeline(at("2026-12-02T13:00:00"), at("2026-12-02T18:00:00"));

        assert_eq!(segments.len(), 3);
        assert_eq!(segments[1].kind, SegmentKind::Schedule);
        assert_eq!(segments[1].end, at("2026-12-02T15:00:00"));
        assert_eq!(segments[2].kind, SegmentKind::Default);
        assert_eq!(segments[2].start, at("2026-12-02T15:00:00"));
    }

    #[test]
    fn repetitions_of_one_entry_are_separate_segments() {
        // Back to back: every day from midnight to midnight.
        let daily = weekly(
            entry(1, 2, "2026-12-01T00:00:00", "2026-12-02T00:00:00"),
            &[1, 2, 3, 4, 5, 6, 7],
            None,
        );
        let calendar = calendar(vec![daily]);
        let segments = calendar.timeline(at("2026-12-03T00:00:00"), at("2026-12-05T00:00:00"));

        assert_eq!(segments.len(), 2);
        assert_eq!(segments[1].start, at("2026-12-04T00:00:00"));
    }

    #[test]
    fn the_clip_on_air_is_cut_for_the_next_hard_start_or_the_own_end() {
        let mut soft = entry(2, 3, "2026-12-02T15:00:00", "2026-12-02T16:00:00");
        soft.hard_cut = false;

        let calendar = calendar(vec![
            entry(1, 2, "2026-12-02T14:00:00", "2026-12-02T17:00:00"),
            soft,
        ]);
        let cut = |on_air: Option<&Occurrence>, after: &str, until: &str| {
            calendar.next_hard_cut(on_air, at(after), at(until))
        };

        // The default is cut when the entry starts within the clip.
        assert_eq!(
            cut(None, "2026-12-02T13:50:00", "2026-12-02T14:10:00"),
            Some(at("2026-12-02T14:00:00"))
        );
        assert_eq!(
            cut(None, "2026-12-02T13:00:00", "2026-12-02T13:30:00"),
            None
        );

        let hard = calendar.candidates_at(at("2026-12-02T14:30:00"))[0].clone();

        // An entry that waits for the clip does not cut the one below it.
        assert_eq!(
            cut(Some(&hard), "2026-12-02T14:50:00", "2026-12-02T15:10:00"),
            None
        );
        assert_eq!(
            cut(Some(&hard), "2026-12-02T16:50:00", "2026-12-02T17:10:00"),
            Some(at("2026-12-02T17:00:00"))
        );

        let waiting = calendar.candidates_at(at("2026-12-02T15:30:00"))[0].clone();

        assert!(!waiting.hard_cut);
        assert_eq!(
            cut(Some(&waiting), "2026-12-02T15:50:00", "2026-12-02T16:10:00"),
            None
        );
    }

    #[test]
    fn wall_clock_times_follow_the_channel_timezone() {
        let entries = vec![entry(1, 2, "2026-12-02T14:00:00", "2026-12-02T17:00:00")];
        let playlists = [playlist(2, true, 600.0, false)];
        let sao_paulo = Calendar::new(zone(), &playlists, entries.clone());
        let utc = Calendar::new(Some(TimeZone::UTC), &playlists, entries);
        let start = |calendar: &Calendar| {
            calendar.occurrences(at("2026-12-01T00:00:00"), at("2026-12-04T00:00:00"))[0].start
        };

        // São Paulo is three hours behind UTC.
        assert_eq!(
            start(&sao_paulo).duration_since(start(&utc)),
            SignedDuration::from_hours(3)
        );
        assert_eq!(
            civil_day(start(&sao_paulo), &zone()).to_string(),
            "2026-12-02"
        );
    }
}
