//! The prepared playlists of a channel and the calendar that plays them.

use jiff::{SignedDuration, civil::DateTime};
use log::*;
use serde::Serialize;
use sqlx::types::Json;

use crate::{
    db::{
        handles,
        models::{PlaylistSummary, ScheduleEntry, StoredPlaylist},
    },
    player::{
        controller::ChannelManager,
        utils::{get_date, is_remote, json_reader, json_serializer::daily_playlist_path},
    },
    utils::{
        config::{PlayoutConfig, ProcessMode},
        errors::{ProcessError, ServiceError},
        playlist::latest_playlist_date,
        schedule::SegmentKind,
        time_machine::time_now,
    },
};

/// Longest time span one timeline request may ask for.
const MAX_TIMELINE: SignedDuration = SignedDuration::from_hours(24 * 100);

/// Whether the channel plays its prepared playlists by calendar.
///
/// A playlist address or a single playlist file is an explicit setup without
/// an editor; such a channel keeps playing exactly that.
pub fn uses_calendar(config: &PlayoutConfig) -> bool {
    let playlists = &config.channel.playlists;
    let is_single_file = playlists
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"));

    config.processing.mode == ProcessMode::Playlist
        && !is_remote(&playlists.to_string_lossy())
        && !is_single_file
}

/// Loads playlists and calendar into the running channel. The first call
/// for a channel takes over the playlist it played before the calendar.
pub async fn prepare(manager: &ChannelManager) -> Result<(), ProcessError> {
    if handles::claim_playlist_takeover(&manager.db_pool, manager.id).await? {
        take_over_daily_playlist(manager).await?;
    }

    refresh(manager).await
}

/// Lets the running channel see what was stored.
async fn refresh(manager: &ChannelManager) -> Result<(), ProcessError> {
    let timezone = manager.config.read().await.channel.timezone.clone();

    manager
        .schedule
        .reload(&manager.db_pool, manager.id, &timezone)
        .await
}

/// Makes the playlist that was on air before the calendar existed the
/// default playlist, so the programme of the channel stays as it was.
async fn take_over_daily_playlist(manager: &ChannelManager) -> Result<(), ProcessError> {
    if !handles::select_stored_playlists(&manager.db_pool, manager.id)
        .await?
        .is_empty()
    {
        return Ok(());
    }

    let config = manager.config.read().await.clone();
    let root = &config.channel.playlists;

    if !uses_calendar(&config) || !root.is_dir() {
        return Ok(());
    }

    let start = config.playlist.start_sec.unwrap_or_default();
    let today = get_date(true, start, false, &config.channel.timezone);
    let Some(date) = latest_playlist_date(root, &today).await else {
        return Ok(());
    };
    let path = daily_playlist_path(root, &date);
    let daily = match json_reader(&path).await {
        Ok(daily) => daily,
        Err(error) => {
            warn!(channel = manager.id; "Playlist {} was not taken over: {error}", path.display());

            return Ok(());
        }
    };

    if daily.program.is_empty() {
        return Ok(());
    }

    let playlist = StoredPlaylist {
        channel_id: manager.id,
        name: format!("Playlist {date}"),
        color: "#3b82f6".to_string(),
        looped: true,
        program: Json(daily.program),
        ..StoredPlaylist::default()
    };
    let stored = handles::insert_stored_playlist(&manager.db_pool, playlist).await?;

    handles::set_default_playlist(&manager.db_pool, manager.id, Some(stored.id)).await?;
    info!(
        channel = manager.id;
        "Playlist <span class=\"log-addr\">{}</span> is now the default playlist",
        path.display()
    );

    Ok(())
}

fn internal(error: ProcessError) -> ServiceError {
    error!("{error}");

    ServiceError::InternalServerError
}

fn playlist_not_found(id: i32) -> ServiceError {
    ServiceError::NotFound(format!("Playlist {id} not found"))
}

pub async fn list_playlists(
    manager: &ChannelManager,
) -> Result<Vec<PlaylistSummary>, ServiceError> {
    prepare(manager).await.map_err(internal)?;

    let playlists = handles::select_stored_playlists(&manager.db_pool, manager.id)
        .await
        .map_err(internal)?;

    Ok(playlists.iter().map(PlaylistSummary::from).collect())
}

pub async fn read_playlist(
    manager: &ChannelManager,
    id: i32,
) -> Result<StoredPlaylist, ServiceError> {
    handles::select_stored_playlist(&manager.db_pool, manager.id, id)
        .await
        .map_err(internal)?
        .ok_or_else(|| playlist_not_found(id))
}

pub async fn create_playlist(
    manager: &ChannelManager,
    mut playlist: StoredPlaylist,
) -> Result<StoredPlaylist, ServiceError> {
    playlist.channel_id = manager.id;
    playlist.validate().map_err(ServiceError::BadRequest)?;

    // A playlist created by hand also settles what came before the calendar.
    prepare(manager).await.map_err(internal)?;

    let stored = handles::insert_stored_playlist(&manager.db_pool, playlist)
        .await
        .map_err(internal)?;

    refresh(manager).await.map_err(internal)?;

    Ok(stored)
}

pub async fn update_playlist(
    manager: &ChannelManager,
    id: i32,
    mut playlist: StoredPlaylist,
) -> Result<StoredPlaylist, ServiceError> {
    playlist.validate().map_err(ServiceError::BadRequest)?;

    let stored = handles::update_stored_playlist(&manager.db_pool, manager.id, id, playlist)
        .await
        .map_err(internal)?
        .ok_or_else(|| playlist_not_found(id))?;

    refresh(manager).await.map_err(internal)?;

    Ok(stored)
}

pub async fn delete_playlist(manager: &ChannelManager, id: i32) -> Result<(), ServiceError> {
    let deleted = handles::delete_stored_playlist(&manager.db_pool, manager.id, id)
        .await
        .map_err(internal)?;

    if deleted.rows_affected() != 1 {
        return Err(playlist_not_found(id));
    }

    refresh(manager).await.map_err(internal)
}

/// Makes `id` the default playlist, or leaves the channel without one.
pub async fn set_default(manager: &ChannelManager, id: Option<i32>) -> Result<(), ServiceError> {
    let found = handles::set_default_playlist(&manager.db_pool, manager.id, id)
        .await
        .map_err(internal)?;

    if !found {
        return Err(playlist_not_found(id.unwrap_or_default()));
    }

    refresh(manager).await.map_err(internal)
}

pub async fn list_schedule(manager: &ChannelManager) -> Result<Vec<ScheduleEntry>, ServiceError> {
    handles::select_schedule(&manager.db_pool, manager.id)
        .await
        .map_err(internal)
}

/// The default playlist plays whenever nothing is scheduled; an entry of its
/// own would only restart it from the first clip.
async fn ensure_schedulable(
    manager: &ChannelManager,
    playlist_id: i32,
) -> Result<(), ServiceError> {
    let playlist = handles::select_stored_playlist(&manager.db_pool, manager.id, playlist_id)
        .await
        .map_err(internal)?;

    if playlist.is_some_and(|playlist| playlist.is_default) {
        return Err(ServiceError::BadRequest(
            "The default playlist plays whenever nothing is scheduled and cannot be scheduled"
                .to_string(),
        ));
    }

    Ok(())
}

pub async fn create_entry(
    manager: &ChannelManager,
    mut entry: ScheduleEntry,
) -> Result<ScheduleEntry, ServiceError> {
    entry.channel_id = manager.id;
    entry.validate().map_err(ServiceError::BadRequest)?;
    ensure_schedulable(manager, entry.playlist_id).await?;

    let playlist_id = entry.playlist_id;
    let stored = handles::insert_schedule_entry(&manager.db_pool, entry)
        .await
        .map_err(internal)?
        .ok_or_else(|| playlist_not_found(playlist_id))?;

    refresh(manager).await.map_err(internal)?;

    Ok(stored)
}

pub async fn update_entry(
    manager: &ChannelManager,
    id: i32,
    mut entry: ScheduleEntry,
) -> Result<ScheduleEntry, ServiceError> {
    entry.validate().map_err(ServiceError::BadRequest)?;
    ensure_schedulable(manager, entry.playlist_id).await?;

    let stored = handles::update_schedule_entry(&manager.db_pool, manager.id, id, entry)
        .await
        .map_err(internal)?
        .ok_or_else(|| {
            ServiceError::NotFound(format!("Calendar entry {id} or its playlist not found"))
        })?;

    refresh(manager).await.map_err(internal)?;

    Ok(stored)
}

pub async fn delete_entry(manager: &ChannelManager, id: i32) -> Result<(), ServiceError> {
    let deleted = handles::delete_schedule_entry(&manager.db_pool, manager.id, id)
        .await
        .map_err(internal)?;

    if deleted.rows_affected() != 1 {
        return Err(ServiceError::NotFound(format!(
            "Calendar entry {id} not found"
        )));
    }

    refresh(manager).await.map_err(internal)
}

/// A span of the timeline. Times are wall-clock times of the channel.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TimelineSegment {
    pub start: String,
    pub end: String,
    pub kind: SegmentKind,
    pub entry_id: Option<i32>,
    pub playlist_id: Option<i32>,
}

/// What the calendar puts on air, for display.
#[derive(Clone, Debug, Serialize)]
pub struct Timeline {
    /// Current wall-clock time of the channel.
    pub now: String,
    /// IANA name of the channel timezone.
    pub timezone: String,
    pub segments: Vec<TimelineSegment>,
}

/// What is on air between the wall-clock times `from` and `to` of the channel.
pub async fn timeline(
    manager: &ChannelManager,
    from: &str,
    to: &str,
) -> Result<Timeline, ServiceError> {
    let parse = |value: &str| {
        value.parse::<DateTime>().map_err(|_| {
            ServiceError::BadRequest("times must be written as YYYY-MM-DDTHH:MM:SS".to_string())
        })
    };
    let (from, to) = (parse(from)?, parse(to)?);

    if to <= from || to.duration_since(from) > MAX_TIMELINE {
        return Err(ServiceError::BadRequest(
            "the timeline covers at most 100 days".to_string(),
        ));
    }

    refresh(manager).await.map_err(internal)?;

    let data = manager.schedule.data();
    let calendar = &data.calendar;
    let out_of_range = || ServiceError::BadRequest("time out of range".to_string());
    let from = calendar.instant(from).ok_or_else(out_of_range)?;
    let to = calendar.instant(to).ok_or_else(out_of_range)?;
    let now = time_now(&manager.config.read().await.channel.timezone);

    Ok(Timeline {
        now: calendar.wall_clock(now.timestamp()),
        timezone: now.time_zone().iana_name().unwrap_or("UTC").to_string(),
        segments: calendar
            .timeline(from, to)
            .into_iter()
            .map(|segment| TimelineSegment {
                start: calendar.wall_clock(segment.start),
                end: calendar.wall_clock(segment.end),
                kind: segment.kind,
                entry_id: segment.entry_id,
                playlist_id: segment.playlist_id,
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tokio::fs;

    use super::*;
    use crate::{test_support::channel_manager, utils::time_machine::with_mock_time};

    #[test]
    fn only_a_local_playlist_folder_is_played_by_calendar() {
        let mut config = PlayoutConfig::default();

        config.channel.playlists = PathBuf::from("/var/lib/ffplayout/playlists");

        assert!(uses_calendar(&config));

        config.channel.playlists = PathBuf::from("/var/lib/ffplayout/playlists/fixed.JSON");

        assert!(!uses_calendar(&config));

        config.channel.playlists = PathBuf::from("https://example.org/playlists");

        assert!(!uses_calendar(&config));

        config.channel.playlists = PathBuf::from("/var/lib/ffplayout/playlists");
        config.processing.mode = ProcessMode::Folder;

        assert!(!uses_calendar(&config));
    }

    #[test]
    fn the_playlist_on_air_before_the_calendar_becomes_the_default_once() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let (manager, _pool) = runtime.block_on(channel_manager());

        with_mock_time("2026-12-02T12:00:00+00:00", || {
            runtime.block_on(async {
                let (root, storage) = {
                    let mut config = manager.config.write().await;

                    config.channel.timezone = Some(jiff::tz::TimeZone::UTC);
                    config.playlist.start_sec = Some(0.0);

                    (
                        config.channel.playlists.clone(),
                        config.channel.storage.clone(),
                    )
                };
                // An infinite playlist stays in the file of the day it was saved on.
                let daily = daily_playlist_path(&root, "2026-11-30");
                let contents = r#"{"date":"2026-11-30","program":[{"source":"/media/a.mp4","in":0.0,"out":30.0,"duration":30.0}]}"#;

                fs::create_dir_all(daily.parent().unwrap()).await.unwrap();
                fs::write(&daily, contents).await.unwrap();

                let playlists = list_playlists(&manager).await.unwrap();

                assert_eq!(playlists.len(), 1);
                assert_eq!(playlists[0].name, "Playlist 2026-11-30");
                assert!(playlists[0].is_default && playlists[0].looped);
                assert_eq!(playlists[0].length, 30.0);
                assert_eq!(
                    manager.schedule.data().calendar.default_playlist(),
                    Some(playlists[0].id)
                );

                // A deleted playlist does not come back from the old file.
                delete_playlist(&manager, playlists[0].id).await.unwrap();

                assert!(list_playlists(&manager).await.unwrap().is_empty());

                fs::remove_dir_all(storage).await.unwrap();
            });
        });
    }

    #[tokio::test]
    async fn the_default_playlist_cannot_be_scheduled() {
        let (manager, pool) = channel_manager().await;
        let storage = manager.config.read().await.channel.storage.clone();
        let playlist = serde_json::from_value(serde_json::json!({
            "name": "Padrão",
            "program": [{"source": "/media/a.mp4", "in": 0.0, "out": 30.0, "duration": 30.0}],
        }))
        .unwrap();
        let playlist = create_playlist(&manager, playlist).await.unwrap();
        let entry = ScheduleEntry {
            playlist_id: playlist.id,
            start_at: "2026-12-02T14:00:00".to_string(),
            end_at: "2026-12-02T17:00:00".to_string(),
            ..ScheduleEntry::default()
        };
        let scheduled = create_entry(&manager, entry.clone()).await.unwrap();

        set_default(&manager, Some(playlist.id)).await.unwrap();

        // Becoming the default removed its entry; a new one is refused.
        assert!(list_schedule(&manager).await.unwrap().is_empty());
        assert!(matches!(
            create_entry(&manager, entry.clone()).await,
            Err(ServiceError::BadRequest(_))
        ));
        assert!(matches!(
            update_entry(&manager, scheduled.id, entry).await,
            Err(ServiceError::BadRequest(_))
        ));

        pool.close().await;
        fs::remove_dir_all(storage).await.ok();
    }

    #[test]
    fn the_timeline_is_told_in_wall_clock_times_of_the_channel() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let (manager, _pool) = runtime.block_on(channel_manager());

        runtime.block_on(async {
            let storage = {
                let mut config = manager.config.write().await;

                config.channel.timezone =
                    Some(jiff::tz::TimeZone::get("America/Sao_Paulo").unwrap());

                config.channel.storage.clone()
            };
            let playlist = serde_json::from_value(serde_json::json!({
                "name": "Natal",
                "looped": true,
                "program": [{"source": "/media/a.mp4", "in": 0.0, "out": 30.0, "duration": 30.0}],
            }))
            .unwrap();
            let playlist = create_playlist(&manager, playlist).await.unwrap();
            let entry = ScheduleEntry {
                playlist_id: playlist.id,
                start_at: "2026-12-02T14:00:00".to_string(),
                end_at: "2026-12-02T17:00:00".to_string(),
                ..ScheduleEntry::default()
            };

            create_entry(&manager, entry).await.unwrap();

            let timeline = timeline(&manager, "2026-12-02T00:00:00", "2026-12-03T00:00:00")
                .await
                .unwrap();
            let spans: Vec<_> = timeline
                .segments
                .iter()
                .map(|segment| (segment.start.as_str(), segment.end.as_str(), segment.kind))
                .collect();

            assert_eq!(timeline.timezone, "America/Sao_Paulo");
            assert_eq!(
                spans,
                vec![
                    (
                        "2026-12-02T00:00:00",
                        "2026-12-02T14:00:00",
                        SegmentKind::Filler
                    ),
                    (
                        "2026-12-02T14:00:00",
                        "2026-12-02T17:00:00",
                        SegmentKind::Schedule
                    ),
                    (
                        "2026-12-02T17:00:00",
                        "2026-12-03T00:00:00",
                        SegmentKind::Filler
                    ),
                ]
            );

            for (from, to) in [
                ("2026-12-03T00:00:00", "2026-12-02T00:00:00"),
                ("2026-01-01T00:00:00", "2026-12-31T00:00:00"),
                ("yesterday", "2026-12-02T00:00:00"),
            ] {
                assert!(matches!(
                    super::timeline(&manager, from, to).await,
                    Err(ServiceError::BadRequest(_))
                ));
            }

            fs::remove_dir_all(storage).await.ok();
        });
    }
}
