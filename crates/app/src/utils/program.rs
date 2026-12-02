use std::collections::HashMap;

use jiff::{
    SignedDuration, ToSpan, ZonedDateTime,
    civil::{DateTime, Time},
    tz::{AmbiguousOffset, TimeZone},
};
use log::*;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{
    player::{
        controller::ChannelManager,
        input::scheduled::position_at,
        utils::{get_date_range, sec_to_time, time_to_sec},
    },
    utils::{
        config::PlayoutConfig, errors::ServiceError, library, optional_naive_date_time_from_str,
        playlist::read_playlist, time_machine::time_now,
    },
    vec_strings,
};

const MAX_PROGRAM_DAYS: i32 = 366;

#[derive(Debug, Deserialize, Clone)]
pub struct ProgramObj {
    #[serde(default, deserialize_with = "optional_naive_date_time_from_str")]
    start_after: Option<DateTime>,
    #[serde(default, deserialize_with = "optional_naive_date_time_from_str")]
    start_before: Option<DateTime>,
}

#[derive(Debug, Serialize)]
pub struct ProgramItem {
    source: String,
    start: String,
    title: Option<String>,
    r#in: f64,
    out: f64,
    duration: f64,
    ad: bool,
}

/// The source name shown for a clip: the part the text preset takes from the
/// file name, or the whole source.
fn shown_source(regex: Option<&Regex>, source: String) -> String {
    match regex.and_then(|regex| regex.captures(&source)) {
        // A pattern without a capture group selects the whole match.
        Some(captures) => captures
            .get(1)
            .or_else(|| captures.get(0))
            .map_or_else(|| source.clone(), |found| found.as_str().to_string()),
        None => source,
    }
}

fn filename_regex(config: &PlayoutConfig) -> Option<Regex> {
    config
        .text
        .preset
        .as_ref()
        .filter(|preset| preset.use_filename)
        .and_then(|preset| Regex::new(&preset.filename_regex).ok())
}

/// Requested start and end, as wall-clock times of the channel.
fn program_range(
    config: &PlayoutConfig,
    obj: &ProgramObj,
) -> Result<(DateTime, DateTime), ServiceError> {
    let today = time_now(&config.channel.timezone).date();
    let after = obj
        .start_after
        .unwrap_or_else(|| today.to_datetime(Time::MIN));
    let end_of_day = Time::constant(23, 59, 59, 0);
    let mut before = obj
        .start_before
        .unwrap_or_else(|| today.to_datetime(end_of_day));

    if after > before {
        before = after.date().to_datetime(end_of_day);
    }

    // Every day of the range has to be resolved; keep the request bounded.
    let requested_days = (before.date() - after.date()).get_days();

    if requested_days > MAX_PROGRAM_DAYS {
        return Err(ServiceError::BadRequest(format!(
            "Program range must not exceed {MAX_PROGRAM_DAYS} days"
        )));
    }

    Ok((after, before))
}

/// The programme of a channel that plays its prepared playlists by calendar.
///
/// It follows the playout: an entry starts its playlist at the first clip,
/// or where it would be when the range begins within it; the default
/// playlist continues after the clip it was interrupted in. The position of
/// the default before the range is not stored, so it begins at its first
/// clip. Entries that wait for the clip on air are shown at their nominal
/// times.
pub async fn build_calendar_program(
    manager: &ChannelManager,
    obj: ProgramObj,
) -> Result<Vec<ProgramItem>, ServiceError> {
    let config = manager.config.read().await.clone();
    let (after, before) = program_range(&config, &obj)?;

    library::prepare(manager)
        .await
        .map_err(|error| ServiceError::Conflict(error.to_string()))?;

    let data = manager.schedule.data();
    let calendar = &data.calendar;
    let timezone = time_now(&config.channel.timezone).time_zone().clone();
    let out_of_range = || ServiceError::BadRequest("time out of range".to_string());
    let from = calendar.instant(after).ok_or_else(out_of_range)?;
    let to = calendar.instant(before).ok_or_else(out_of_range)?;
    let regex = filename_regex(&config);
    let mut cursors: HashMap<(Option<i32>, i32, i64), usize> = HashMap::new();
    let mut program = Vec::new();

    for segment in calendar.timeline(from, to + SignedDuration::from_millis(1)) {
        let Some(playlist) = segment.playlist_id.and_then(|id| data.playlists.get(&id)) else {
            continue;
        };

        if playlist.length() <= 0.0 {
            continue;
        }

        let occurrence = segment.entry_id.and_then(|entry_id| {
            calendar
                .candidates_at(segment.start)
                .into_iter()
                .find(|occurrence| occurrence.entry_id == entry_id)
        });
        let key = (
            segment.entry_id,
            playlist.id,
            occurrence
                .as_ref()
                .map_or(0, |occurrence| occurrence.start.as_millisecond()),
        );
        let looped = playlist.looped || segment.entry_id.is_none();
        let clips = &playlist.program.0;
        let (mut index, mut offset) = match (cursors.get(&key), &occurrence) {
            (Some(index), _) => (*index, 0.0),
            // The range begins within an entry: join it at its time.
            (None, Some(occurrence)) => {
                let elapsed = segment.start.duration_since(occurrence.start).as_secs_f64();

                position_at(clips, elapsed.max(0.0), looped).unwrap_or((clips.len(), 0.0))
            }
            (None, None) => (0, 0.0),
        };
        let mut at = segment.start;

        while at < segment.end {
            if index >= clips.len() {
                if !looped {
                    break;
                }

                index = 0;
            }

            let clip = &clips[index];
            let playtime = clip.out - clip.seek - offset;

            index += 1;

            if playtime <= 0.0 {
                offset = 0.0;
                continue;
            }

            if at >= from && at <= to {
                let start = at.to_zoned_datetime(timezone.clone());

                program.push(ProgramItem {
                    source: shown_source(regex.as_ref(), clip.source.clone()),
                    start: start.strftime("%Y-%m-%d %H:%M:%S%.3f%:z").to_string(),
                    title: clip.title.clone(),
                    r#in: clip.seek + offset,
                    out: clip.out,
                    duration: clip.duration,
                    ad: clip.ad,
                });
            }

            offset = 0.0;
            at = at
                .checked_add(SignedDuration::from_secs_f64(playtime))
                .unwrap_or(segment.end);
        }

        cursors.insert(key, index);
    }

    Ok(program)
}

pub async fn build_program(
    config: &PlayoutConfig,
    obj: ProgramObj,
) -> Result<Vec<ProgramItem>, ServiceError> {
    let id = config.general.channel_id;
    let start_sec = config.playlist.start_sec.ok_or_else(|| {
        ServiceError::Conflict("Playlist start time has not been initialized".to_string())
    })?;
    let mut days = 0;
    let mut program = vec![];
    let now = time_now(&config.channel.timezone);
    let timezone = now.time_zone();
    let (after, before) = program_range(config, &obj)?;

    if start_sec
        > time_to_sec(
            &after.strftime("%H:%M:%S").to_string(),
            &config.channel.timezone,
        )
    {
        days = 1;
    }

    let date_range = get_date_range(
        id,
        &vec_strings![
            after.date().checked_sub(days.days())?,
            "-",
            before.strftime("%Y-%m-%d")
        ],
    );
    let filename_regex = filename_regex(config);

    for date in date_range {
        let mut naive = DateTime::strptime(
            "%Y-%m-%d %H:%M:%S%.3f",
            format!("{date} {}", sec_to_time(start_sec)),
        )?;

        let playlist = match read_playlist(config, date.clone()).await {
            Ok(p) => p,
            Err(e) => {
                error!("Error in Playlist from {date}: {e}");
                continue;
            }
        };

        for item in playlist.program {
            let start = channel_datetime(timezone, naive)?;

            let source = shown_source(filename_regex.as_ref(), item.source);

            let p_item = ProgramItem {
                source,
                start: start.strftime("%Y-%m-%d %H:%M:%S%.3f%:z").to_string(),
                title: item.title,
                r#in: item.seek,
                out: item.out,
                duration: item.duration,
                ad: item.ad,
            };

            if naive >= after && naive <= before {
                program.push(p_item);
            }

            naive = naive.checked_add(SignedDuration::from_millis(
                ((item.out - item.seek) * 1000.0) as i64,
            ))?;
        }
    }

    Ok(program)
}

fn channel_datetime(timezone: &TimeZone, naive: DateTime) -> Result<ZonedDateTime, ServiceError> {
    let local = timezone.to_ambiguous_zoned_datetime(naive);

    if matches!(local.offset(), AmbiguousOffset::Gap { .. }) {
        return Err(ServiceError::Conflict(format!(
            "Local time {naive} does not exist in timezone {}",
            timezone.iana_name().unwrap_or("local")
        )));
    }

    Ok(local.earlier()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::models::ScheduleEntry, test_support::channel_manager};

    #[tokio::test]
    async fn the_calendar_programme_follows_the_playout() {
        let (manager, pool) = channel_manager().await;
        let storage = {
            let mut config = manager.config.write().await;

            config.channel.timezone = Some(TimeZone::UTC);

            config.channel.storage.clone()
        };
        let playlist = |name: &str, clips: &[(&str, f64)]| {
            let program: Vec<_> = clips
                .iter()
                .map(|(source, seconds)| {
                    serde_json::json!({"source": source, "in": 0.0, "out": seconds, "duration": seconds})
                })
                .collect();

            serde_json::from_value(serde_json::json!({"name": name, "program": program})).unwrap()
        };
        let default = library::create_playlist(
            &manager,
            playlist("Default", &[("a", 600.0), ("b", 600.0), ("c", 600.0)]),
        )
        .await
        .unwrap();
        let special = library::create_playlist(
            &manager,
            playlist("Special", &[("s1", 300.0), ("s2", 300.0)]),
        )
        .await
        .unwrap();

        library::set_default(&manager, Some(default.id))
            .await
            .unwrap();
        library::create_entry(
            &manager,
            ScheduleEntry {
                playlist_id: special.id,
                start_at: "2026-12-02T14:00:00".to_string(),
                end_at: "2026-12-02T14:10:00".to_string(),
                ..ScheduleEntry::default()
            },
        )
        .await
        .unwrap();

        let query = ProgramObj {
            start_after: Some(DateTime::strptime("%F %T", "2026-12-02 13:40:00").unwrap()),
            start_before: Some(DateTime::strptime("%F %T", "2026-12-02 14:30:00").unwrap()),
        };
        let program = build_calendar_program(&manager, query).await.unwrap();
        let items: Vec<_> = program
            .iter()
            .map(|item| (item.source.as_str(), &item.start[11..16]))
            .collect();

        // The default is cut at 14:00 and continues after the clip it was in.
        assert_eq!(
            items,
            vec![
                ("a", "13:40"),
                ("b", "13:50"),
                ("s1", "14:00"),
                ("s2", "14:05"),
                ("c", "14:10"),
                ("a", "14:20"),
                ("b", "14:30"),
            ]
        );
        assert!(program[0].start.ends_with("+00:00"));

        pool.close().await;
        tokio::fs::remove_dir_all(storage).await.ok();
    }

    #[tokio::test]
    async fn program_uses_playlist_timing_channel_timezone_and_date_filter() {
        let root = std::env::temp_dir().join(format!("ffplayout-program-{}", uuid::Uuid::new_v4()));
        let directory = root.join("2026/07");
        tokio::fs::create_dir_all(&directory).await.unwrap();
        let playlist = serde_json::json!({
            "date": "2026-07-19",
            "program": [
                {"source": "/media/first.mp4", "title": "First", "in": 10.0, "out": 70.0, "duration": 90.0},
                {"source": "/media/second.mp4", "title": "Second", "in": 0.0, "out": 30.0, "duration": 30.0, "ad": true}
            ]
        });
        tokio::fs::write(directory.join("2026-07-19.json"), playlist.to_string())
            .await
            .unwrap();
        let mut config = PlayoutConfig::default();
        config.channel.playlists = root.clone();
        config.channel.timezone = Some(TimeZone::get("America/New_York").unwrap());
        config.playlist.start_sec = Some(43_200.0);
        let query = ProgramObj {
            start_after: Some(DateTime::strptime("%F %T", "2026-07-19 12:00:00").unwrap()),
            start_before: Some(DateTime::strptime("%F %T", "2026-07-19 12:00:30").unwrap()),
        };
        let program = build_program(&config, query).await.unwrap();
        tokio::fs::remove_dir_all(root).await.unwrap();

        assert_eq!(program.len(), 1);
        assert_eq!(program[0].source, "/media/first.mp4");
        assert_eq!(program[0].start, "2026-07-19 12:00:00.000-04:00");
        assert_eq!(program[0].r#in, 10.0);
        assert_eq!(program[0].out, 70.0);
        assert_eq!(program[0].duration, 90.0);
    }

    #[tokio::test]
    async fn program_rejects_an_uninitialized_start_time() {
        let config = PlayoutConfig::default();
        let query = ProgramObj {
            start_after: None,
            start_before: None,
        };

        assert!(matches!(
            build_program(&config, query).await,
            Err(ServiceError::Conflict(_))
        ));
    }

    #[test]
    fn channel_datetime_uses_channel_timezone() {
        let naive = DateTime::strptime("%F %T", "2026-07-19 12:00:00").unwrap();

        let date_time =
            channel_datetime(&TimeZone::get("America/New_York").unwrap(), naive).unwrap();

        assert_eq!(date_time.strftime("%:z").to_string(), "-04:00");
    }

    #[test]
    fn program_bounds_keep_the_wall_time_from_offset_inputs() {
        let expected = DateTime::strptime("%F %T", "2026-07-19 12:00:00").unwrap();

        for input in [
            "2026-07-19T12:00:00",
            "2026-07-19T12:00:00+02:00",
            "2026-07-19T12:00:00+0200",
            "2026-07-19T12:00:00+02",
            "2026-07-19T12:00:00Z",
        ] {
            let query: ProgramObj =
                serde_json::from_value(serde_json::json!({ "start_after": input })).unwrap();

            assert_eq!(query.start_after, Some(expected), "{input}");
        }

        let query: ProgramObj =
            serde_json::from_value(serde_json::json!({ "start_after": "2026-07-19" })).unwrap();

        assert_eq!(
            query.start_after,
            Some(expected.date().to_datetime(Time::MIN))
        );
        assert!(
            serde_json::from_value::<ProgramObj>(
                serde_json::json!({ "start_after": "2026-02-30T12:00:00" })
            )
            .is_err()
        );
    }

    #[test]
    fn channel_datetime_rejects_nonexistent_dst_time() {
        let naive = DateTime::strptime("%F %T", "2026-03-29 02:30:00").unwrap();

        assert!(channel_datetime(&TimeZone::get("Europe/Berlin").unwrap(), naive).is_err());
    }

    #[test]
    fn channel_datetime_uses_the_earlier_occurrence_during_a_dst_fold() {
        let timezone = TimeZone::get("Europe/Berlin").unwrap();
        let naive = DateTime::strptime("%F %T", "2026-10-25 02:30:00").unwrap();
        let zoned = channel_datetime(&timezone, naive).unwrap();

        assert_eq!(
            zoned.strftime("%FT%T%:z").to_string(),
            "2026-10-25T02:30:00+02:00"
        );
    }
}
