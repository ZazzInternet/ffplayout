use axum::{
    Json,
    extract::{Path, Query, State},
};
use protect_axum::authorities::AuthDetails;

use crate::{
    api::{
        routes::{AuthUser, DateObj, PathsObj, ensure_any_authority},
        state::AppState,
    },
    db::models::Role,
    file::norm_abs_path,
    player::{controller::ChannelManager, utils::JsonPlaylist},
    utils::{
        errors::ServiceError,
        playlist::{
            delete_playlist, generate_playlist, playlist_path, read_editable_playlist,
            write_playlist,
        },
    },
};

/// #### ffplayout Playlist Operations
///
/// **Get playlist**
///
/// ```BASH
/// curl -X GET http://127.0.0.1:8787/api/playlist/1?date=2022-06-20
/// -H 'Content-Type: application/json' -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_playlist(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    Query(obj): Query<DateObj>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<JsonPlaylist>, ServiceError> {
    ensure_any_authority(
        &details,
        &[&Role::GlobalAdmin, &Role::ChannelAdmin, &Role::User],
    )?;
    user.ensure_channel_or_admin(id)?;

    let manager = {
        let guard = state.controller.read().await;
        guard.get(id)
    }
    .ok_or_else(|| ServiceError::BadRequest(format!("Channel {id} not found!")))?;

    let config = manager.config.read().await.clone();

    match read_editable_playlist(&config, obj.date).await {
        Ok(playlist) => Ok(Json(playlist)),
        Err(e) => Err(e),
    }
}

/// **Save playlist**
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/playlist/1
/// -H 'Content-Type: application/json' -H 'Authorization: Bearer <TOKEN>'
/// --data "{<JSON playlist data>}"
/// ```
pub async fn save_playlist(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(data): Json<JsonPlaylist>,
) -> Result<Json<String>, ServiceError> {
    ensure_any_authority(
        &details,
        &[&Role::GlobalAdmin, &Role::ChannelAdmin, &Role::User],
    )?;
    user.ensure_channel_or_admin(id)?;

    let manager = {
        let guard = state.controller.read().await;
        guard.get(id)
    }
    .ok_or_else(|| ServiceError::BadRequest(format!("Channel {id} not found!")))?;

    let config = manager.config.read().await.clone();

    match write_playlist(&config, data).await {
        Ok(res) => Ok(Json(res)),
        Err(e) => Err(e),
    }
}

/// **Generate Playlist**
///
/// A new playlist will be generated and response.
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/playlist/1/generate/2022-06-20
/// -H 'Content-Type: application/json' -H 'Authorization: Bearer <TOKEN>'
/// --data '{ "paths": [<list of paths>], "shuffle": true }' # <- data is optional
/// ```
///
/// Or with template:
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/playlist/1/generate/2023-00-05
/// -H 'Content-Type: application/json' -H 'Authorization: Bearer <TOKEN>'
/// --data '{"template": {"sources": [\
///            {"start": "00:00:00", "duration": "10:00:00", "shuffle": true, "paths": ["path/1", "path/2"]}, \
///            {"start": "10:00:00", "duration": "14:00:00", "shuffle": false, "paths": ["path/3", "path/4"]}]}}'
/// ```
pub async fn gen_playlist(
    State(state): State<AppState>,
    Path((id, date)): Path<(i32, String)>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(obj): Json<PathsObj>,
) -> Result<Json<JsonPlaylist>, ServiceError> {
    ensure_any_authority(
        &details,
        &[&Role::GlobalAdmin, &Role::ChannelAdmin, &Role::User],
    )?;
    user.ensure_channel_or_admin(id)?;

    let manager = {
        let guard = state.controller.read().await;
        guard.get(id)
    }
    .ok_or_else(|| ServiceError::BadRequest(format!("Channel {id} not found!")))?;

    generate_for_date(manager, &date, obj).await.map(Json)
}

/// A detached copy of the channel set up for the generator: the folders or
/// the template of the request in its own configuration.
///
/// The generator keeps its choices in the configuration and builds the list
/// in the clip list of the channel it is given. The running playout plays
/// from that same list, so the generator never gets the channel itself.
pub(super) async fn generator_channel(
    manager: &ChannelManager,
    obj: &PathsObj,
    dates: Vec<String>,
) -> Result<ChannelManager, ServiceError> {
    let generator = manager.detached().await;

    {
        let mut config = generator.config.write().await;

        config.general.generate = Some(dates);

        if let Some(paths) = &obj.paths {
            let mut path_list = Vec::with_capacity(paths.len());
            let storage_root = config.channel.storage.clone();

            for path in paths {
                let (p, _, _) = norm_abs_path(&storage_root, path)?;
                path_list.push(p);
            }

            config.storage.paths = path_list;
        } else {
            config.storage.paths.clear();
        }

        config.general.template = obj.template.clone();
    }

    Ok(generator)
}

/// Generates the playlist of `date` from folders or from a template and
/// stores it as the file of that day.
pub(super) async fn generate_for_date(
    manager: ChannelManager,
    date: &str,
    obj: PathsObj,
) -> Result<JsonPlaylist, ServiceError> {
    playlist_path(&*manager.config.read().await, date)?;

    let shuffle = obj.template.is_none().then_some(obj.shuffle);
    let generator = generator_channel(&manager, &obj, vec![date.to_string()]).await?;

    generate_playlist(generator, shuffle).await
}

/// **Delete Playlist**
///
/// ```BASH
/// curl -X DELETE http://127.0.0.1:8787/api/playlist/1/2022-06-20
/// -H 'Content-Type: application/json' -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn del_playlist(
    State(state): State<AppState>,
    Path((id, date)): Path<(i32, String)>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<String>, ServiceError> {
    ensure_any_authority(
        &details,
        &[&Role::GlobalAdmin, &Role::ChannelAdmin, &Role::User],
    )?;
    user.ensure_channel_or_admin(id)?;

    let manager = {
        let guard = state.controller.read().await;
        guard.get(id)
    }
    .ok_or_else(|| ServiceError::BadRequest(format!("Channel {id} not found!")))?;

    let config = manager.config.read().await.clone();

    match delete_playlist(&config, &date).await {
        Ok(m) => Ok(Json(m)),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::{player::utils::Media, test_support::channel_manager};

    #[tokio::test]
    async fn generating_leaves_the_running_playout_alone() {
        let (manager, pool) = channel_manager().await;
        let on_air = Media {
            source: "on-air.mp4".to_string(),
            out: 30.0,
            duration: 30.0,
            ..Media::default()
        };
        let running_paths = vec![PathBuf::from("/running/path")];
        let storage = manager.config.read().await.channel.storage.clone();

        *manager.current_list.lock().await = vec![on_air];
        manager.config.write().await.storage.paths = running_paths.clone();

        // The outcome does not matter: the storage holds no media.
        let _ = generate_for_date(manager.clone(), "2026-12-24", PathsObj::default()).await;

        let list = manager.current_list.lock().await.clone();
        let config = manager.config.read().await.clone();

        assert_eq!(list.len(), 1);
        assert_eq!(list[0].source, "on-air.mp4");
        assert_eq!(config.storage.paths, running_paths);
        assert!(config.general.generate.is_none());
        assert!(config.general.template.is_none());

        pool.close().await;
        tokio::fs::remove_dir_all(storage).await.ok();
    }
}
