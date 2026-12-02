use jiff::civil::{Date, DateTime};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, types::Json};

use crate::player::utils::Media;

const MAX_NAME_LENGTH: usize = 120;
const MAX_PROGRAM_LENGTH: usize = 20_000;

/// A prepared playlist of a channel: content without a place in the calendar.
#[derive(Clone, Debug, Default, Serialize, Deserialize, FromRow)]
#[serde(default)]
pub struct StoredPlaylist {
    #[serde(skip_deserializing)]
    pub id: i32,
    #[serde(skip_deserializing)]
    pub channel_id: i32,
    pub name: String,
    /// Colour of the playlist in the calendar, as `#rrggbb`.
    pub color: String,
    /// A looped playlist starts over at its end, another one plays once.
    pub looped: bool,
    /// The default playlist is on air while nothing is scheduled.
    #[serde(skip_deserializing)]
    pub is_default: bool,
    pub program: Json<Vec<Media>>,
    #[serde(skip_deserializing)]
    pub revision: i64,
}

impl StoredPlaylist {
    pub fn validate(&mut self) -> Result<(), String> {
        self.name = self.name.trim().to_string();

        if self.name.is_empty() || self.name.chars().count() > MAX_NAME_LENGTH {
            return Err(format!(
                "playlist name must have 1 to {MAX_NAME_LENGTH} characters"
            ));
        }

        if self.color.is_empty() {
            self.color = "#3b82f6".to_string();
        }

        let is_hex_color = self.color.len() == 7
            && self.color.starts_with('#')
            && self.color[1..].bytes().all(|b| b.is_ascii_hexdigit());

        if !is_hex_color {
            return Err("playlist color must be written as #rrggbb".to_string());
        }

        if self.program.len() > MAX_PROGRAM_LENGTH {
            return Err(format!(
                "a playlist can have at most {MAX_PROGRAM_LENGTH} entries"
            ));
        }

        for item in self.program.iter() {
            let valid_times = [item.seek, item.out, item.duration]
                .iter()
                .all(|value| value.is_finite() && *value >= 0.0);

            if !valid_times || item.out < item.seek {
                return Err(format!("invalid clip times for: {}", item.source));
            }
        }

        Ok(())
    }

    /// Seconds one pass through the playlist takes.
    pub fn length(&self) -> f64 {
        program_length(&self.program)
    }
}

pub fn program_length(program: &[Media]) -> f64 {
    program.iter().map(|item| item.out - item.seek).sum()
}

/// A playlist without its clips, for lists.
#[derive(Clone, Debug, Serialize)]
pub struct PlaylistSummary {
    pub id: i32,
    pub name: String,
    pub color: String,
    pub looped: bool,
    pub is_default: bool,
    pub revision: i64,
    /// Number of clips.
    pub count: usize,
    /// Seconds one pass through the playlist takes.
    pub length: f64,
}

impl From<&StoredPlaylist> for PlaylistSummary {
    fn from(playlist: &StoredPlaylist) -> Self {
        Self {
            id: playlist.id,
            name: playlist.name.clone(),
            color: playlist.color.clone(),
            looped: playlist.looped,
            is_default: playlist.is_default,
            revision: playlist.revision,
            count: playlist.program.len(),
            length: playlist.length(),
        }
    }
}

/// One calendar entry that puts a playlist on air.
///
/// `start_at` and `end_at` are wall-clock times of the channel timezone,
/// written as `YYYY-MM-DDTHH:MM:SS`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, FromRow)]
#[serde(default)]
pub struct ScheduleEntry {
    #[serde(skip_deserializing)]
    pub id: i32,
    #[serde(skip_deserializing)]
    pub channel_id: i32,
    pub playlist_id: i32,
    pub start_at: String,
    pub end_at: String,
    /// Days the entry repeats on, 1 = Monday to 7 = Sunday. Empty: only once.
    pub weekdays: Json<Vec<i8>>,
    /// Last day (`YYYY-MM-DD`) a repetition may start on.
    pub repeat_until: Option<String>,
    /// Cut the clip on air at the start and the end, instead of waiting for it.
    pub hard_cut: bool,
}

impl Default for ScheduleEntry {
    fn default() -> Self {
        Self {
            id: 0,
            channel_id: 0,
            playlist_id: 0,
            start_at: String::new(),
            end_at: String::new(),
            weekdays: Json(Vec::new()),
            repeat_until: None,
            // An entry is on air at the times the operator set.
            hard_cut: true,
        }
    }
}

impl ScheduleEntry {
    pub fn start(&self) -> Option<DateTime> {
        self.start_at.parse().ok()
    }

    pub fn end(&self) -> Option<DateTime> {
        self.end_at.parse().ok()
    }

    pub fn last_repeat_day(&self) -> Option<Date> {
        self.repeat_until.as_deref()?.parse().ok()
    }

    /// Checks the entry and writes its times in their stored form.
    pub fn validate(&mut self) -> Result<(), String> {
        let start = self
            .start()
            .ok_or("start must be written as YYYY-MM-DDTHH:MM:SS")?;
        let end = self
            .end()
            .ok_or("end must be written as YYYY-MM-DDTHH:MM:SS")?;

        if end <= start {
            return Err("the end must be after the start".to_string());
        }

        self.start_at = start.strftime("%Y-%m-%dT%H:%M:%S").to_string();
        self.end_at = end.strftime("%Y-%m-%dT%H:%M:%S").to_string();
        self.weekdays.sort_unstable();
        self.weekdays.dedup();

        if self.weekdays.iter().any(|day| !(1..=7).contains(day)) {
            return Err("weekdays must be numbers from 1 (Monday) to 7 (Sunday)".to_string());
        }

        if self.weekdays.is_empty() {
            self.repeat_until = None;
        }

        if let Some(until) = self.repeat_until.take().filter(|until| !until.is_empty()) {
            let last_day: Date = until
                .parse()
                .map_err(|_| "repeat_until must be written as YYYY-MM-DD")?;

            if last_day < start.date() {
                return Err("the repetition must not end before the start".to_string());
            }

            self.repeat_until = Some(last_day.to_string());
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(start: &str, end: &str) -> ScheduleEntry {
        ScheduleEntry {
            start_at: start.to_string(),
            end_at: end.to_string(),
            ..ScheduleEntry::default()
        }
    }

    #[test]
    fn entry_times_are_checked_and_normalized() {
        let mut valid = entry("2026-12-02T14:00", "2026-12-02T17:00:00");
        valid.weekdays = Json(vec![7, 6, 6]);
        valid.repeat_until = Some("2026-12-31".to_string());

        valid.validate().unwrap();

        assert_eq!(valid.start_at, "2026-12-02T14:00:00");
        assert_eq!(valid.weekdays.0, vec![6, 7]);
        assert_eq!(valid.repeat_until.as_deref(), Some("2026-12-31"));

        let mut once = entry("2026-12-02T14:00:00", "2026-12-02T17:00:00");
        once.repeat_until = Some("2026-12-31".to_string());

        once.validate().unwrap();

        assert_eq!(once.repeat_until, None);

        assert!(
            entry("2026-12-02T14:00:00", "2026-12-02T14:00:00")
                .validate()
                .is_err()
        );
        assert!(entry("tomorrow", "2026-12-02T14:00:00").validate().is_err());

        let mut wrong_day = entry("2026-12-02T14:00:00", "2026-12-02T17:00:00");
        wrong_day.weekdays = Json(vec![8]);

        assert!(wrong_day.validate().is_err());

        let mut ends_early = entry("2026-12-02T14:00:00", "2026-12-02T17:00:00");
        ends_early.weekdays = Json(vec![1]);
        ends_early.repeat_until = Some("2026-12-01".to_string());

        assert!(ends_early.validate().is_err());
    }

    #[test]
    fn playlist_name_color_and_clip_times_are_checked() {
        let mut playlist = StoredPlaylist {
            name: "  Natal  ".to_string(),
            ..StoredPlaylist::default()
        };

        playlist.validate().unwrap();

        assert_eq!(playlist.name, "Natal");
        assert_eq!(playlist.color, "#3b82f6");

        playlist.color = "red".to_string();

        assert!(playlist.validate().is_err());

        playlist.color = "#ff0000".to_string();
        playlist.program = Json(vec![Media {
            seek: 10.0,
            out: 5.0,
            ..Media::default()
        }]);

        assert!(playlist.validate().is_err());

        playlist.name = String::new();
        playlist.program = Json(vec![]);

        assert!(playlist.validate().is_err());
    }
}
