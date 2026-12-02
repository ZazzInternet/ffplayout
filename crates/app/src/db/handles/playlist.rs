use sqlx::sqlite::{SqlitePool, SqliteQueryResult};

use crate::{
    db::models::{ScheduleEntry, StoredPlaylist},
    utils::errors::ProcessError,
};

pub async fn select_stored_playlists(
    pool: &SqlitePool,
    channel_id: i32,
) -> Result<Vec<StoredPlaylist>, ProcessError> {
    const QUERY: &str =
        "SELECT * FROM playlists WHERE channel_id = $1 ORDER BY is_default DESC, name, id";

    Ok(sqlx::query_as(QUERY)
        .bind(channel_id)
        .fetch_all(pool)
        .await?)
}

pub async fn select_stored_playlist(
    pool: &SqlitePool,
    channel_id: i32,
    id: i32,
) -> Result<Option<StoredPlaylist>, ProcessError> {
    const QUERY: &str = "SELECT * FROM playlists WHERE channel_id = $1 AND id = $2";

    Ok(sqlx::query_as(QUERY)
        .bind(channel_id)
        .bind(id)
        .fetch_optional(pool)
        .await?)
}

/// Stores a new playlist. `is_default` is only set through
/// [`set_default_playlist`], which keeps a single default per channel.
pub async fn insert_stored_playlist(
    pool: &SqlitePool,
    playlist: StoredPlaylist,
) -> Result<StoredPlaylist, ProcessError> {
    const QUERY: &str = "INSERT INTO playlists (channel_id, name, color, looped, program)
        VALUES ($1, $2, $3, $4, $5) RETURNING *";

    Ok(sqlx::query_as(QUERY)
        .bind(playlist.channel_id)
        .bind(playlist.name)
        .bind(playlist.color)
        .bind(playlist.looped)
        .bind(playlist.program)
        .fetch_one(pool)
        .await?)
}

pub async fn update_stored_playlist(
    pool: &SqlitePool,
    channel_id: i32,
    id: i32,
    playlist: StoredPlaylist,
) -> Result<Option<StoredPlaylist>, ProcessError> {
    // The default playlist always loops: it fills the time nothing is scheduled.
    const QUERY: &str = "UPDATE playlists
        SET name = $1, color = $2, looped = CASE WHEN is_default = 1 THEN 1 ELSE $3 END,
            program = $4, revision = revision + 1
        WHERE id = $5 AND channel_id = $6 RETURNING *";

    Ok(sqlx::query_as(QUERY)
        .bind(playlist.name)
        .bind(playlist.color)
        .bind(playlist.looped)
        .bind(playlist.program)
        .bind(id)
        .bind(channel_id)
        .fetch_optional(pool)
        .await?)
}

/// Deletes a playlist together with its calendar entries.
pub async fn delete_stored_playlist(
    pool: &SqlitePool,
    channel_id: i32,
    id: i32,
) -> Result<SqliteQueryResult, ProcessError> {
    const QUERY: &str = "DELETE FROM playlists WHERE id = $1 AND channel_id = $2";

    Ok(sqlx::query(QUERY)
        .bind(id)
        .bind(channel_id)
        .execute(pool)
        .await?)
}

/// Makes `id` the default playlist of the channel, or leaves the channel
/// without one. Returns whether the requested playlist exists.
///
/// The default plays whenever nothing is scheduled, so it loops and has no
/// calendar entries of its own: they are removed with this change.
pub async fn set_default_playlist(
    pool: &SqlitePool,
    channel_id: i32,
    id: Option<i32>,
) -> Result<bool, ProcessError> {
    const CLEAR: &str = "UPDATE playlists SET is_default = 0 WHERE channel_id = $1";
    const SET: &str = "UPDATE playlists SET is_default = 1, looped = 1
        WHERE channel_id = $1 AND id = $2";
    const UNSCHEDULE: &str =
        "DELETE FROM playlist_schedule WHERE channel_id = $1 AND playlist_id = $2";

    let mut transaction = pool.begin().await?;

    sqlx::query(CLEAR)
        .bind(channel_id)
        .execute(&mut *transaction)
        .await?;

    if let Some(id) = id {
        let updated = sqlx::query(SET)
            .bind(channel_id)
            .bind(id)
            .execute(&mut *transaction)
            .await?;

        if updated.rows_affected() != 1 {
            // Dropping the transaction keeps the previous default.
            return Ok(false);
        }

        sqlx::query(UNSCHEDULE)
            .bind(channel_id)
            .bind(id)
            .execute(&mut *transaction)
            .await?;
    }

    transaction.commit().await?;

    Ok(true)
}

pub async fn select_schedule(
    pool: &SqlitePool,
    channel_id: i32,
) -> Result<Vec<ScheduleEntry>, ProcessError> {
    const QUERY: &str =
        "SELECT * FROM playlist_schedule WHERE channel_id = $1 ORDER BY start_at, id";

    Ok(sqlx::query_as(QUERY)
        .bind(channel_id)
        .fetch_all(pool)
        .await?)
}

/// Stores a calendar entry, unless its playlist belongs to another channel.
pub async fn insert_schedule_entry(
    pool: &SqlitePool,
    entry: ScheduleEntry,
) -> Result<Option<ScheduleEntry>, ProcessError> {
    const QUERY: &str = "INSERT INTO playlist_schedule
        (channel_id, playlist_id, start_at, end_at, weekdays, repeat_until, hard_cut)
        SELECT $1, id, $3, $4, $5, $6, $7 FROM playlists WHERE id = $2 AND channel_id = $1
        RETURNING *";

    Ok(sqlx::query_as(QUERY)
        .bind(entry.channel_id)
        .bind(entry.playlist_id)
        .bind(entry.start_at)
        .bind(entry.end_at)
        .bind(entry.weekdays)
        .bind(entry.repeat_until)
        .bind(entry.hard_cut)
        .fetch_optional(pool)
        .await?)
}

pub async fn update_schedule_entry(
    pool: &SqlitePool,
    channel_id: i32,
    id: i32,
    entry: ScheduleEntry,
) -> Result<Option<ScheduleEntry>, ProcessError> {
    const QUERY: &str = "UPDATE playlist_schedule
        SET playlist_id = $1, start_at = $2, end_at = $3, weekdays = $4, repeat_until = $5,
            hard_cut = $6
        WHERE id = $7 AND channel_id = $8
            AND EXISTS (SELECT 1 FROM playlists WHERE id = $1 AND channel_id = $8)
        RETURNING *";

    Ok(sqlx::query_as(QUERY)
        .bind(entry.playlist_id)
        .bind(entry.start_at)
        .bind(entry.end_at)
        .bind(entry.weekdays)
        .bind(entry.repeat_until)
        .bind(entry.hard_cut)
        .bind(id)
        .bind(channel_id)
        .fetch_optional(pool)
        .await?)
}

pub async fn delete_schedule_entry(
    pool: &SqlitePool,
    channel_id: i32,
    id: i32,
) -> Result<SqliteQueryResult, ProcessError> {
    const QUERY: &str = "DELETE FROM playlist_schedule WHERE id = $1 AND channel_id = $2";

    Ok(sqlx::query(QUERY)
        .bind(id)
        .bind(channel_id)
        .execute(pool)
        .await?)
}

/// Marks the playlist from before the calendar as handled for this channel.
/// Returns `true` for the one caller that has to take it over.
pub async fn claim_playlist_takeover(
    pool: &SqlitePool,
    channel_id: i32,
) -> Result<bool, ProcessError> {
    const QUERY: &str = "INSERT OR IGNORE INTO playlist_library_state (channel_id) VALUES ($1)";

    let inserted = sqlx::query(QUERY).bind(channel_id).execute(pool).await?;

    Ok(inserted.rows_affected() == 1)
}

#[cfg(test)]
mod tests {
    use sqlx::{sqlite::SqlitePoolOptions, types::Json};

    use super::*;
    use crate::{db::handles::db_migrate, player::utils::Media};

    async fn pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();

        db_migrate(&pool).await.unwrap();

        pool
    }

    fn playlist(name: &str) -> StoredPlaylist {
        StoredPlaylist {
            channel_id: 1,
            name: name.to_string(),
            color: "#112233".to_string(),
            looped: true,
            program: Json(vec![Media {
                source: "clip.mp4".to_string(),
                out: 30.0,
                duration: 30.0,
                ..Media::default()
            }]),
            ..StoredPlaylist::default()
        }
    }

    #[tokio::test]
    async fn playlists_are_scoped_to_the_channel_and_count_their_edits() {
        let pool = pool().await;
        let stored = insert_stored_playlist(&pool, playlist("Natal"))
            .await
            .unwrap();

        assert_eq!(stored.revision, 1);
        assert_eq!(stored.program[0].source, "clip.mp4");
        assert!(!stored.is_default);
        assert!(
            select_stored_playlists(&pool, 999)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            update_stored_playlist(&pool, 999, stored.id, playlist("Other"))
                .await
                .unwrap()
                .is_none()
        );

        let updated = update_stored_playlist(&pool, 1, stored.id, playlist("Ano novo"))
            .await
            .unwrap()
            .unwrap();

        assert_eq!(updated.name, "Ano novo");
        assert_eq!(updated.revision, 2);
        assert_eq!(
            delete_stored_playlist(&pool, 999, stored.id)
                .await
                .unwrap()
                .rows_affected(),
            0
        );
    }

    #[tokio::test]
    async fn only_one_playlist_is_the_default() {
        let pool = pool().await;
        let first = insert_stored_playlist(&pool, playlist("A")).await.unwrap();
        let second = insert_stored_playlist(&pool, playlist("B")).await.unwrap();
        let default_id = |playlists: Vec<StoredPlaylist>| {
            let defaults: Vec<i32> = playlists
                .iter()
                .filter(|playlist| playlist.is_default)
                .map(|playlist| playlist.id)
                .collect();

            defaults
        };

        let once = StoredPlaylist {
            looped: false,
            ..playlist("B")
        };
        let second = update_stored_playlist(&pool, 1, second.id, once)
            .await
            .unwrap()
            .unwrap();
        let entry = ScheduleEntry {
            channel_id: 1,
            playlist_id: second.id,
            start_at: "2026-12-24T00:00:00".to_string(),
            end_at: "2026-12-26T00:00:00".to_string(),
            ..ScheduleEntry::default()
        };

        insert_schedule_entry(&pool, entry).await.unwrap().unwrap();

        assert!(!second.looped);
        assert!(
            set_default_playlist(&pool, 1, Some(first.id))
                .await
                .unwrap()
        );
        assert!(
            set_default_playlist(&pool, 1, Some(second.id))
                .await
                .unwrap()
        );
        assert_eq!(
            default_id(select_stored_playlists(&pool, 1).await.unwrap()),
            vec![second.id]
        );

        // The new default loops, keeps looping and lost its calendar entries.
        let stored = select_stored_playlist(&pool, 1, second.id)
            .await
            .unwrap()
            .unwrap();
        let still_once = StoredPlaylist {
            looped: false,
            ..playlist("B")
        };

        assert!(stored.looped);
        assert!(select_schedule(&pool, 1).await.unwrap().is_empty());
        assert!(
            update_stored_playlist(&pool, 1, second.id, still_once)
                .await
                .unwrap()
                .unwrap()
                .looped
        );

        // An unknown playlist keeps the default that was set before.
        assert!(!set_default_playlist(&pool, 1, Some(9999)).await.unwrap());
        assert_eq!(
            default_id(select_stored_playlists(&pool, 1).await.unwrap()),
            vec![second.id]
        );
        assert!(set_default_playlist(&pool, 1, None).await.unwrap());
        assert!(default_id(select_stored_playlists(&pool, 1).await.unwrap()).is_empty());
    }

    #[tokio::test]
    async fn schedule_entries_need_a_playlist_of_the_channel_and_go_with_it() {
        let pool = pool().await;
        let stored = insert_stored_playlist(&pool, playlist("Natal"))
            .await
            .unwrap();
        let entry = ScheduleEntry {
            channel_id: 1,
            playlist_id: stored.id,
            start_at: "2026-12-24T00:00:00".to_string(),
            end_at: "2026-12-26T00:00:00".to_string(),
            weekdays: Json(vec![6, 7]),
            hard_cut: true,
            ..ScheduleEntry::default()
        };
        let saved = insert_schedule_entry(&pool, entry.clone())
            .await
            .unwrap()
            .unwrap();

        assert_eq!(saved.weekdays.0, vec![6, 7]);
        assert!(saved.hard_cut);

        let foreign = ScheduleEntry {
            playlist_id: 9999,
            ..entry.clone()
        };

        assert!(
            insert_schedule_entry(&pool, foreign.clone())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            update_schedule_entry(&pool, 1, saved.id, foreign)
                .await
                .unwrap()
                .is_none()
        );

        let moved = ScheduleEntry {
            end_at: "2026-12-27T00:00:00".to_string(),
            hard_cut: false,
            ..entry
        };
        let updated = update_schedule_entry(&pool, 1, saved.id, moved)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(updated.end_at, "2026-12-27T00:00:00");
        assert!(!updated.hard_cut);

        delete_stored_playlist(&pool, 1, stored.id).await.unwrap();

        assert!(select_schedule(&pool, 1).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn takeover_is_claimed_once() {
        let pool = pool().await;

        assert!(claim_playlist_takeover(&pool, 1).await.unwrap());
        assert!(!claim_playlist_takeover(&pool, 1).await.unwrap());
    }
}
