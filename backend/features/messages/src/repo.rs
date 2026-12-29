use foundation_core::AppError;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor};
use uuid::Uuid;

#[derive(FromRow)]
pub struct MessageRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub conversation_id: String,
    pub thread_id: String,
    pub role: String,
    pub sender_name: String,
    pub sender_agent_id: Option<String>,
    pub text: String,
    pub blocks_json: String,
    pub attachment_file_ids: Vec<String>,
    pub version: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
    pub erased: bool,
}

const COLUMNS: &str = "id, workspace_id, conversation_id, thread_id, role, sender_name,
    sender_agent_id, text, blocks_json, attachment_file_ids, version,
    (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms,
    deleted_at IS NOT NULL AS deleted,
    coalesce(deleted_at < now() - interval '30 days', false) AS erased";

fn returning(statement: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("{statement} RETURNING {COLUMNS}"))
}

fn select(condition: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("SELECT {COLUMNS} FROM messages WHERE {condition}"))
}

pub struct NewMessage<'a> {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub conversation_id: &'a str,
    pub thread_id: &'a str,
    pub role: &'a str,
    pub sender_name: &'a str,
    pub sender_agent_id: Option<&'a str>,
    pub text: &'a str,
    pub blocks_json: &'a str,
    pub attachment_file_ids: &'a [String],
}

pub async fn insert(db: impl PgExecutor<'_>, m: NewMessage<'_>) -> Result<Option<MessageRow>, AppError> {
    Ok(sqlx::query_as(returning(
        "INSERT INTO messages (
            id, workspace_id, conversation_id, thread_id, role, sender_name,
            sender_agent_id, text, blocks_json, attachment_file_ids
        ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
        ON CONFLICT DO NOTHING",
    ))
    .bind(m.id)
    .bind(m.workspace_id)
    .bind(m.conversation_id)
    .bind(m.thread_id)
    .bind(m.role)
    .bind(m.sender_name)
    .bind(m.sender_agent_id)
    .bind(m.text)
    .bind(m.blocks_json)
    .bind(m.attachment_file_ids)
    .fetch_optional(db)
    .await?)
}

pub async fn enqueue_chat_job(
    db: impl PgExecutor<'_>,
    job_id: Uuid,
    workspace_id: Uuid,
    conversation_id: &str,
    prompt: &str,
    payload_json: &str,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO execution_jobs (id, workspace_id, kind, target_id, prompt, payload_json, status)
         VALUES ($1, $2, 'chat_turn', $3, $4, $5, 'queued')",
    )
    .bind(job_id)
    .bind(workspace_id)
    .bind(conversation_id)
    .bind(prompt)
    .bind(payload_json)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn cancel_conversation_jobs(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    conversation_id: &str,
) -> Result<Vec<Uuid>, AppError> {
    Ok(sqlx::query_scalar(
        "UPDATE execution_jobs
         SET status = 'cancelled', lease_owner = NULL, lease_expires_at = NULL, updated_at = now()
         WHERE workspace_id = $1 AND target_id = $2 AND status IN ('queued', 'running', 'awaiting_approval')
         RETURNING id",
    )
    .bind(workspace_id)
    .bind(conversation_id)
    .fetch_all(db)
    .await?)
}

pub async fn lock(db: impl PgExecutor<'_>, id: Uuid) -> Result<MessageRow, AppError> {
    sqlx::query_as(select("id = $1 FOR UPDATE"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn update(
    db: impl PgExecutor<'_>,
    id: Uuid,
    text: Option<&str>,
    blocks_json: Option<&str>,
) -> Result<MessageRow, AppError> {
    Ok(sqlx::query_as(returning(
        "UPDATE messages SET
            text = coalesce($2, text),
            blocks_json = coalesce($3, blocks_json),
            version = version + 1,
            updated_at = now()
         WHERE id = $1",
    ))
    .bind(id)
    .bind(text)
    .bind(blocks_json)
    .fetch_one(db)
    .await?)
}

pub async fn set_deleted(db: impl PgExecutor<'_>, id: Uuid, deleted: bool) -> Result<MessageRow, AppError> {
    Ok(sqlx::query_as(returning(
        "UPDATE messages SET deleted_at = CASE WHEN $2 THEN now() END, version = version + 1, updated_at = now()
         WHERE id = $1",
    ))
    .bind(id)
    .bind(deleted)
    .fetch_one(db)
    .await?)
}

pub async fn get(db: impl PgExecutor<'_>, workspace_id: Uuid, ids: &[Uuid]) -> Result<Vec<MessageRow>, AppError> {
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
    conversation_id: Option<&str>,
    thread_id: Option<&str>,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<MessageRow>, AppError> {
    Ok(sqlx::query_as(select(
        "workspace_id = $1 AND deleted_at IS NULL
         AND ($2::text IS NULL OR conversation_id = $2)
         AND ($3::text IS NULL OR thread_id = $3)
         AND ($4::uuid IS NULL OR id < $4)
         ORDER BY id DESC LIMIT $5",
    ))
    .bind(workspace_id)
    .bind(conversation_id)
    .bind(thread_id)
    .bind(after)
    .bind(limit)
    .fetch_all(db)
    .await?)
}

pub async fn erase_deleted(db: impl PgExecutor<'_>) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE messages SET text = '', blocks_json = '[]'
         WHERE deleted_at < now() - interval '30 days' AND (text <> '' OR blocks_json <> '[]')",
    )
    .execute(db)
    .await?;
    Ok(())
}
