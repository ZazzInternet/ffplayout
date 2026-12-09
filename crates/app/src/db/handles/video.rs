use sqlx::sqlite::{SqlitePool, SqliteQueryResult};

use crate::{
    db::models::{AiSettings, VideoCost, VideoProject},
    utils::errors::ProcessError,
};

pub async fn select_ai_settings(pool: &SqlitePool) -> Result<AiSettings, ProcessError> {
    const QUERY: &str = "SELECT anthropic_key, openai_key, openrouter_key, script_provider,
        script_model, voice_provider, voice_model, video_provider, video_model FROM config_ai WHERE id = 1";

    Ok(sqlx::query_as(QUERY).fetch_one(pool).await?)
}

pub async fn update_ai_settings(
    pool: &SqlitePool,
    settings: AiSettings,
) -> Result<SqliteQueryResult, ProcessError> {
    const QUERY: &str = "UPDATE config_ai SET anthropic_key = $1, openai_key = $2,
        openrouter_key = $3, script_provider = $4, script_model = $5, voice_provider = $6,
        voice_model = $7, video_provider = $8, video_model = $9 WHERE id = 1";

    Ok(sqlx::query(QUERY)
        .bind(settings.anthropic_key)
        .bind(settings.openai_key)
        .bind(settings.openrouter_key)
        .bind(settings.script_provider)
        .bind(settings.script_model)
        .bind(settings.voice_provider)
        .bind(settings.voice_model)
        .bind(settings.video_provider)
        .bind(settings.video_model)
        .execute(pool)
        .await?)
}

pub async fn select_video_projects(
    pool: &SqlitePool,
    channel_id: i32,
) -> Result<Vec<VideoProject>, ProcessError> {
    const QUERY: &str =
        "SELECT * FROM video_projects WHERE channel_id = $1 ORDER BY updated_at DESC, id DESC";

    Ok(sqlx::query_as(QUERY)
        .bind(channel_id)
        .fetch_all(pool)
        .await?)
}

pub async fn select_video_project(
    pool: &SqlitePool,
    channel_id: i32,
    id: i32,
) -> Result<Option<VideoProject>, ProcessError> {
    const QUERY: &str = "SELECT * FROM video_projects WHERE channel_id = $1 AND id = $2";

    Ok(sqlx::query_as(QUERY)
        .bind(channel_id)
        .bind(id)
        .fetch_optional(pool)
        .await?)
}

pub async fn insert_video_project(
    pool: &SqlitePool,
    project: VideoProject,
) -> Result<VideoProject, ProcessError> {
    const QUERY: &str = "INSERT INTO video_projects
        (channel_id, name, seconds, briefing, images, scenes, audio)
        VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING *";

    Ok(sqlx::query_as(QUERY)
        .bind(project.channel_id)
        .bind(project.name)
        .bind(project.seconds)
        .bind(project.briefing)
        .bind(project.images)
        .bind(project.scenes)
        .bind(project.audio)
        .fetch_one(pool)
        .await?)
}

/// Stores what the author of a project edits. The rendered file is kept.
pub async fn update_video_project(
    pool: &SqlitePool,
    channel_id: i32,
    id: i32,
    project: VideoProject,
) -> Result<Option<VideoProject>, ProcessError> {
    const QUERY: &str = "UPDATE video_projects
        SET name = $1, seconds = $2, briefing = $3, images = $4, scenes = $5, audio = $6,
            updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
        WHERE id = $7 AND channel_id = $8 RETURNING *";

    Ok(sqlx::query_as(QUERY)
        .bind(project.name)
        .bind(project.seconds)
        .bind(project.briefing)
        .bind(project.images)
        .bind(project.scenes)
        .bind(project.audio)
        .bind(id)
        .bind(channel_id)
        .fetch_optional(pool)
        .await?)
}

/// Remembers the file a render of the project wrote.
pub async fn update_video_project_output(
    pool: &SqlitePool,
    channel_id: i32,
    id: i32,
    output: &str,
) -> Result<SqliteQueryResult, ProcessError> {
    const QUERY: &str = "UPDATE video_projects
        SET output = $1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
        WHERE id = $2 AND channel_id = $3";

    Ok(sqlx::query(QUERY)
        .bind(output)
        .bind(id)
        .bind(channel_id)
        .execute(pool)
        .await?)
}

pub async fn delete_video_project(
    pool: &SqlitePool,
    channel_id: i32,
    id: i32,
) -> Result<SqliteQueryResult, ProcessError> {
    const QUERY: &str = "DELETE FROM video_projects WHERE id = $1 AND channel_id = $2";

    Ok(sqlx::query(QUERY)
        .bind(id)
        .bind(channel_id)
        .execute(pool)
        .await?)
}

/// Notes what a provider charged for a clip of a project.
pub async fn insert_video_cost(
    pool: &SqlitePool,
    channel_id: i32,
    project_id: i32,
    model: &str,
    seconds: f64,
    cost: f64,
    estimated: bool,
) -> Result<SqliteQueryResult, ProcessError> {
    const QUERY: &str = "INSERT INTO video_costs
        (channel_id, project_id, model, seconds, cost, estimated) VALUES ($1, $2, $3, $4, $5, $6)";

    Ok(sqlx::query(QUERY)
        .bind(channel_id)
        .bind(project_id)
        .bind(model)
        .bind(seconds)
        .bind(cost)
        .bind(estimated)
        .execute(pool)
        .await?)
}

/// What the clips of each project of a channel have cost so far.
pub async fn select_video_costs(
    pool: &SqlitePool,
    channel_id: i32,
) -> Result<Vec<VideoCost>, ProcessError> {
    const QUERY: &str = "SELECT project_id, SUM(cost) AS cost FROM video_costs
        WHERE channel_id = $1 GROUP BY project_id";

    Ok(sqlx::query_as(QUERY)
        .bind(channel_id)
        .fetch_all(pool)
        .await?)
}

/// What the clips of a channel have cost since the first day of the current
/// month (UTC), including those of projects that were deleted since.
pub async fn select_video_cost_of_month(
    pool: &SqlitePool,
    channel_id: i32,
) -> Result<f64, ProcessError> {
    const QUERY: &str = "SELECT COALESCE(SUM(cost), 0.0) FROM video_costs
        WHERE channel_id = $1 AND created_at >= strftime('%Y-%m-01T00:00:00Z', 'now')";

    Ok(sqlx::query_scalar(QUERY)
        .bind(channel_id)
        .fetch_one(pool)
        .await?)
}
