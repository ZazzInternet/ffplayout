use std::env;

use axum::{
    Json,
    extract::{Multipart, Path, Query, State},
};
use log::warn;
use protect_axum::authorities::AuthDetails;
use serde::Deserialize;
use tokio::fs;
use uuid::Uuid;

use crate::{
    api::{
        routes::{AuthUser, PathsObj, ensure_any_authority, playlist::generator_channel},
        state::AppState,
    },
    db::models::{PlaylistSummary, Role, ScheduleEntry, StoredPlaylist},
    player::{
        controller::ChannelManager,
        utils::{Media, import::import_file, json_reader},
    },
    utils::{
        errors::ServiceError,
        generator::program_generator,
        library::{self, Timeline},
        playlist::resolve_template_paths,
    },
};

/// The import writes the playlist file of a day. For a prepared playlist it
/// writes a temporary file that is removed again, under this date.
const DRAFT_DATE: &str = "1970-01-01";

/// Everyone who may edit the playlist of a channel may prepare playlists
/// and schedule them.
const EDIT_ROLES: [&Role; 3] = [&Role::GlobalAdmin, &Role::ChannelAdmin, &Role::User];

#[derive(Debug, Deserialize)]
pub struct DefaultPlaylist {
    /// The playlist that becomes the default; `null` for none.
    id: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct TimelineRange {
    from: String,
    to: String,
}

/// The channel the request is allowed to work on.
async fn channel(
    state: &AppState,
    id: i32,
    user: &AuthUser,
    details: &AuthDetails<Role>,
) -> Result<ChannelManager, ServiceError> {
    ensure_any_authority(details, &EDIT_ROLES)?;
    user.ensure_channel_or_admin(id)?;

    state
        .controller
        .read()
        .await
        .get(id)
        .ok_or_else(|| ServiceError::BadRequest(format!("Channel {id} not found!")))
}

/// #### Prepared Playlists
///
/// A channel keeps a library of prepared playlists. The calendar puts them on
/// air; the default playlist plays while nothing is scheduled, and without a
/// default the filler does.
///
/// **Get all playlists of a channel**, without their clips
///
/// ```BASH
/// curl -X GET http://127.0.0.1:8787/api/library/1 -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_library(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<Vec<PlaylistSummary>>, ServiceError> {
    let manager = channel(&state, id, &user, &details).await?;

    library::list_playlists(&manager).await.map(Json)
}

/// **Add a playlist**
///
/// `looped` playlists start over at their end, others play once.
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/library/1 -H 'Content-Type: application/json' \
/// -d '{ "name": "Christmas", "color": "#dc2626", "looped": true,
///       "program": [ { "source": "/media/clip.mp4", "in": 0, "out": 30, "duration": 30 } ] }' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn add_library_playlist(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(data): Json<StoredPlaylist>,
) -> Result<Json<StoredPlaylist>, ServiceError> {
    let manager = channel(&state, id, &user, &details).await?;

    library::create_playlist(&manager, data).await.map(Json)
}

/// **Get one playlist** with its clips
///
/// ```BASH
/// curl -X GET http://127.0.0.1:8787/api/library/1/3 -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_library_playlist(
    State(state): State<AppState>,
    Path((channel_id, id)): Path<(i32, i32)>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<StoredPlaylist>, ServiceError> {
    let manager = channel(&state, channel_id, &user, &details).await?;

    library::read_playlist(&manager, id).await.map(Json)
}

/// **Update a playlist**
///
/// A playlist that is on air continues with the stored clips after the clip
/// that is playing.
///
/// ```BASH
/// curl -X PUT http://127.0.0.1:8787/api/library/1/3 -H 'Content-Type: application/json' \
/// -d '{ "name": "Christmas", "color": "#dc2626", "looped": true, "program": [] }' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn update_library_playlist(
    State(state): State<AppState>,
    Path((channel_id, id)): Path<(i32, i32)>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(data): Json<StoredPlaylist>,
) -> Result<Json<StoredPlaylist>, ServiceError> {
    let manager = channel(&state, channel_id, &user, &details).await?;

    library::update_playlist(&manager, id, data).await.map(Json)
}

/// **Delete a playlist** and its calendar entries
///
/// ```BASH
/// curl -X DELETE http://127.0.0.1:8787/api/library/1/3 -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn delete_library_playlist(
    State(state): State<AppState>,
    Path((channel_id, id)): Path<(i32, i32)>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<&'static str, ServiceError> {
    let manager = channel(&state, channel_id, &user, &details).await?;

    library::delete_playlist(&manager, id).await?;

    Ok("Delete Success")
}

/// **Set the default playlist**, or none with `{ "id": null }`
///
/// ```BASH
/// curl -X PUT http://127.0.0.1:8787/api/library/1/default -H 'Content-Type: application/json' \
/// -d '{ "id": 3 }' -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn set_default_library_playlist(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(data): Json<DefaultPlaylist>,
) -> Result<&'static str, ServiceError> {
    let manager = channel(&state, id, &user, &details).await?;

    library::set_default(&manager, data.id).await?;

    Ok("Update Success")
}

/// **Generate clips for a playlist** from folders or from a template
///
/// The answer is not stored; it fills the playlist that is being edited.
/// Without `length` (seconds) every file of the folders plays once; with it,
/// the files repeat until it is filled. Nothing is padded with filler.
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/library/1/generate -H 'Content-Type: application/json' \
/// -d '{ "paths": ["folder/1", "folder/2"], "shuffle": true, "length": 3600 }' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn generate_library_program(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(obj): Json<PathsObj>,
) -> Result<Json<Vec<Media>>, ServiceError> {
    let manager = channel(&state, id, &user, &details).await?;
    let shuffle = obj.template.is_none().then_some(obj.shuffle);
    let generator = generator_channel(&manager, &obj, Vec::new()).await?;

    resolve_template_paths(&generator).await?;

    Ok(Json(
        program_generator(&generator, shuffle, obj.length).await,
    ))
}

/// **Read clips for a playlist** from a text or m3u file
///
/// Lines with a leading "#" are ignored. The answer is not stored; it is
/// added to the playlist that is being edited.
///
/// ```BASH
/// curl -X PUT http://127.0.0.1:8787/api/library/1/import -H 'Authorization: Bearer <TOKEN>' \
/// -F "file=@list.m3u"
/// ```
pub async fn import_library_program(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
    mut payload: Multipart,
) -> Result<Json<Vec<Media>>, ServiceError> {
    channel(&state, id, &user, &details).await?;

    let Some(field) = payload.next_field().await? else {
        return Err(ServiceError::BadRequest("No file provided".into()));
    };
    let bytes = field.bytes().await?;
    let draft = Uuid::new_v4();
    let upload = env::temp_dir().join(format!("ffplayout-import-{draft}.tmp"));
    let playlist = env::temp_dir().join(format!("ffplayout-import-{draft}.json"));

    fs::write(&upload, &bytes).await?;

    let imported = match import_file(&playlist, DRAFT_DATE, None, &upload).await {
        Ok(_) => json_reader(&playlist).await,
        Err(error) => Err(error),
    };

    for path in [&upload, &playlist] {
        if let Err(error) = fs::remove_file(path).await
            && path.exists()
        {
            warn!("Remove import file {path:?} failed: {error}");
        }
    }

    Ok(Json(imported?.program))
}

/// #### Playlist Calendar
///
/// **Get all calendar entries of a channel**
///
/// ```BASH
/// curl -X GET http://127.0.0.1:8787/api/schedule/1 -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_schedule(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<Vec<ScheduleEntry>>, ServiceError> {
    let manager = channel(&state, id, &user, &details).await?;

    library::list_schedule(&manager).await.map(Json)
}

/// **Add a calendar entry**
///
/// Times are wall-clock times of the channel timezone. With `weekdays`
/// (1 = Monday to 7 = Sunday) the entry repeats on those days until
/// `repeat_until`. With `hard_cut` the clip on air is cut at the start and
/// the end of the entry; without it the change waits for that clip to end.
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/schedule/1 -H 'Content-Type: application/json' \
/// -d '{ "playlist_id": 3, "start_at": "2026-12-05T14:00:00", "end_at": "2026-12-05T17:00:00",
///       "weekdays": [6, 7], "repeat_until": "2026-12-31", "hard_cut": true }' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn add_schedule_entry(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(data): Json<ScheduleEntry>,
) -> Result<Json<ScheduleEntry>, ServiceError> {
    let manager = channel(&state, id, &user, &details).await?;

    library::create_entry(&manager, data).await.map(Json)
}

/// **Update a calendar entry**
///
/// ```BASH
/// curl -X PUT http://127.0.0.1:8787/api/schedule/1/7 -H 'Content-Type: application/json' \
/// -d '{ "playlist_id": 3, "start_at": "2026-12-05T14:00:00", "end_at": "2026-12-05T18:00:00",
///       "weekdays": [], "hard_cut": false }' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn update_schedule_entry(
    State(state): State<AppState>,
    Path((channel_id, id)): Path<(i32, i32)>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(data): Json<ScheduleEntry>,
) -> Result<Json<ScheduleEntry>, ServiceError> {
    let manager = channel(&state, channel_id, &user, &details).await?;

    library::update_entry(&manager, id, data).await.map(Json)
}

/// **Delete a calendar entry**
///
/// ```BASH
/// curl -X DELETE http://127.0.0.1:8787/api/schedule/1/7 -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn delete_schedule_entry(
    State(state): State<AppState>,
    Path((channel_id, id)): Path<(i32, i32)>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<&'static str, ServiceError> {
    let manager = channel(&state, channel_id, &user, &details).await?;

    library::delete_entry(&manager, id).await?;

    Ok("Delete Success")
}

/// **Get what is on air in a time span**
///
/// The answer resolves repetitions and overlapping entries into consecutive
/// segments of kind `schedule`, `default` or `filler`. `from`, `to` and all
/// returned times are wall-clock times of the channel timezone.
///
/// ```BASH
/// curl -X GET 'http://127.0.0.1:8787/api/schedule/1/timeline?from=2026-12-01T00:00:00&to=2026-12-08T00:00:00' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_schedule_timeline(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    Query(range): Query<TimelineRange>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<Timeline>, ServiceError> {
    let manager = channel(&state, id, &user, &details).await?;

    library::timeline(&manager, &range.from, &range.to)
        .await
        .map(Json)
}
