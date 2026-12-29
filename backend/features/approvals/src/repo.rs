use foundation_core::AppError;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor};
use uuid::Uuid;

#[derive(FromRow)]
pub struct ApprovalRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub agent_id: String,
    pub conversation_id: String,
    pub thread_id: String,
    pub tool_name: String,
    pub summary: String,
    pub target_path: Option<String>,
    pub status: String,
    pub decision: Option<String>,
    pub version: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
}

const COLUMNS: &str = "id, workspace_id, agent_id, conversation_id, thread_id, tool_name, summary,
    target_path, status, decision, version,
    (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms,
    deleted_at IS NOT NULL AS deleted";

fn select(condition: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("SELECT {COLUMNS} FROM approvals WHERE {condition}"))
}

pub async fn lock(db: impl PgExecutor<'_>, id: Uuid) -> Result<ApprovalRow, AppError> {
    sqlx::query_as(select("id = $1 FOR UPDATE"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn resolve(db: impl PgExecutor<'_>, id: Uuid, status: &str, decision: &str) -> Result<ApprovalRow, AppError> {
    let stmt = AssertSqlSafe(format!(
        "UPDATE approvals SET status = $2, decision = $3, version = version + 1, updated_at = now()
         WHERE id = $1 RETURNING {COLUMNS}"
    ));
    Ok(sqlx::query_as(stmt)
        .bind(id)
        .bind(status)
        .bind(decision)
        .fetch_one(db)
        .await?)
}

pub async fn get(db: impl PgExecutor<'_>, workspace_id: Uuid, ids: &[Uuid]) -> Result<Vec<ApprovalRow>, AppError> {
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
    status: Option<&str>,
    conversation_id: Option<&str>,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<ApprovalRow>, AppError> {
    Ok(sqlx::query_as(select(
        "workspace_id = $1 AND deleted_at IS NULL
         AND ($2::text IS NULL OR status = $2)
         AND ($3::text IS NULL OR conversation_id = $3)
         AND ($4::uuid IS NULL OR id < $4)
         ORDER BY id DESC LIMIT $5",
    ))
    .bind(workspace_id)
    .bind(status)
    .bind(conversation_id)
    .bind(after)
    .bind(limit)
    .fetch_all(db)
    .await?)
}
