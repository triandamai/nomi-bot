use foundation_core::AppError;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor};
use uuid::Uuid;

#[derive(FromRow)]
pub struct ThreadRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub agent_id: String,
    pub title: String,
    pub is_main: bool,
    pub parent_thread_id: Option<String>,
    pub version: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
    pub erased: bool,
}

const COLUMNS: &str = "id, workspace_id, agent_id, title, is_main, parent_thread_id, version,
    (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms,
    deleted_at IS NOT NULL AS deleted,
    coalesce(deleted_at < now() - interval '30 days', false) AS erased";

fn returning(statement: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("{statement} RETURNING {COLUMNS}"))
}

fn select(condition: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("SELECT {COLUMNS} FROM threads WHERE {condition}"))
}

pub async fn insert(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    agent_id: &str,
    title: &str,
    is_main: bool,
    parent_thread_id: Option<&str>,
) -> Result<Option<ThreadRow>, AppError> {
    Ok(sqlx::query_as(returning(
        "INSERT INTO threads (id, workspace_id, agent_id, title, is_main, parent_thread_id)
         VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING",
    ))
    .bind(id)
    .bind(workspace_id)
    .bind(agent_id)
    .bind(title)
    .bind(is_main)
    .bind(parent_thread_id)
    .fetch_optional(db)
    .await?)
}

pub async fn lock(db: impl PgExecutor<'_>, id: Uuid) -> Result<ThreadRow, AppError> {
    sqlx::query_as(select("id = $1 FOR UPDATE"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn update(db: impl PgExecutor<'_>, id: Uuid, title: Option<&str>) -> Result<ThreadRow, AppError> {
    Ok(sqlx::query_as(returning(
        "UPDATE threads SET title = coalesce($2, title), version = version + 1, updated_at = now()
         WHERE id = $1",
    ))
    .bind(id)
    .bind(title)
    .fetch_one(db)
    .await?)
}

pub async fn set_deleted(db: impl PgExecutor<'_>, id: Uuid, deleted: bool) -> Result<ThreadRow, AppError> {
    Ok(sqlx::query_as(returning(
        "UPDATE threads SET deleted_at = CASE WHEN $2 THEN now() END, version = version + 1, updated_at = now()
         WHERE id = $1",
    ))
    .bind(id)
    .bind(deleted)
    .fetch_one(db)
    .await?)
}

pub async fn get(db: impl PgExecutor<'_>, workspace_id: Uuid, ids: &[Uuid]) -> Result<Vec<ThreadRow>, AppError> {
    Ok(
        sqlx::query_as(select("workspace_id = $1 AND id = ANY($2) AND deleted_at IS NULL"))
            .bind(workspace_id)
            .bind(ids)
            .fetch_all(db)
            .await?,
    )
}

pub async fn list(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    agent_id: Option<&str>,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<ThreadRow>, AppError> {
    Ok(sqlx::query_as(select(
        "workspace_id = $1 AND deleted_at IS NULL
         AND ($2::text IS NULL OR agent_id = $2)
         AND ($3::uuid IS NULL OR id < $3)
         ORDER BY id DESC LIMIT $4",
    ))
    .bind(workspace_id)
    .bind(agent_id)
    .bind(after)
    .bind(limit)
    .fetch_all(db)
    .await?)
}

pub async fn erase_deleted(db: impl PgExecutor<'_>) -> Result<(), AppError> {
    sqlx::query("UPDATE threads SET title = '' WHERE deleted_at < now() - interval '30 days' AND title <> ''")
        .execute(db)
        .await?;
    Ok(())
}
