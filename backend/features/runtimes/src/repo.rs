use foundation_core::AppError;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor};
use uuid::Uuid;

#[derive(FromRow)]
pub struct WorkerRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub device_id: String,
    pub name: String,
    pub platform: String,
    pub status: String,
    pub capabilities_json: String,
    pub last_seen_at_ms: i64,
    pub version: i64,
    pub updated_at_ms: i64,
}

#[derive(FromRow)]
pub struct JobRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub kind: String,
    pub target_id: String,
    pub agent_id: Option<String>,
    pub prompt: String,
    pub payload_json: String,
    pub status: String,
    pub lease_owner: Option<String>,
    pub lease_generation: i64,
    pub lease_expires_at_ms: Option<i64>,
    pub draft_text: Option<String>,
    pub thinking_text: Option<String>,
    pub error_message: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

const WORKER_COLS: &str = "id, workspace_id, device_id, name, platform, status, capabilities_json,
    (extract(epoch FROM last_seen_at) * 1000)::bigint AS last_seen_at_ms,
    version,
    (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms";

const JOB_COLS: &str = "id, workspace_id, kind, target_id, agent_id, prompt, payload_json, status,
    lease_owner, lease_generation,
    (extract(epoch FROM lease_expires_at) * 1000)::bigint AS lease_expires_at_ms,
    draft_text, thinking_text, error_message,
    (extract(epoch FROM created_at) * 1000)::bigint AS created_at_ms,
    (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms";

pub async fn upsert_worker(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    device_id: &str,
    name: &str,
    platform: &str,
    capabilities_json: &str,
) -> Result<WorkerRow, AppError> {
    let q = AssertSqlSafe(format!(
        "INSERT INTO worker_nodes (id, workspace_id, device_id, name, platform, status, capabilities_json, last_seen_at)
         VALUES ($1,$2,$3,$4,$5,'online',$6,now())
         ON CONFLICT (id) DO UPDATE SET
            name = EXCLUDED.name, platform = EXCLUDED.platform, status = 'online',
            capabilities_json = EXCLUDED.capabilities_json, last_seen_at = now(),
            version = worker_nodes.version + 1, updated_at = now()
         WHERE worker_nodes.workspace_id = EXCLUDED.workspace_id
         RETURNING {WORKER_COLS}"
    ));
    Ok(sqlx::query_as(q)
        .bind(id)
        .bind(workspace_id)
        .bind(device_id)
        .bind(name)
        .bind(platform)
        .bind(capabilities_json)
        .fetch_one(db)
        .await?)
}

pub async fn heartbeat_worker(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    worker_id: Uuid,
    status: &str,
    capabilities_json: &str,
) -> Result<WorkerRow, AppError> {
    let q = AssertSqlSafe(format!(
        "UPDATE worker_nodes SET status = $3, capabilities_json = $4, last_seen_at = now(),
            version = version + 1, updated_at = now()
         WHERE workspace_id = $1 AND id = $2 RETURNING {WORKER_COLS}"
    ));
    sqlx::query_as(q)
        .bind(workspace_id)
        .bind(worker_id)
        .bind(status)
        .bind(capabilities_json)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn list_workers(db: impl PgExecutor<'_>, workspace_id: Uuid) -> Result<Vec<WorkerRow>, AppError> {
    let q = AssertSqlSafe(format!(
        "SELECT {WORKER_COLS} FROM worker_nodes WHERE workspace_id = $1 ORDER BY last_seen_at DESC"
    ));
    Ok(sqlx::query_as(q).bind(workspace_id).fetch_all(db).await?)
}

pub async fn claim_next_job(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    worker_id: &str,
    lease_ms: i64,
) -> Result<Option<JobRow>, AppError> {
    let q = AssertSqlSafe(format!(
        "WITH next(job_id) AS (
            SELECT id FROM execution_jobs
            WHERE workspace_id = $1
              AND (status = 'queued' OR (status = 'running' AND lease_expires_at < now()))
            ORDER BY created_at ASC
            LIMIT 1
            FOR UPDATE SKIP LOCKED
         )
         UPDATE execution_jobs j
         SET status = 'running',
             lease_owner = $2,
             lease_generation = j.lease_generation + 1,
             lease_expires_at = now() + ($3::double precision * interval '1 millisecond'),
             updated_at = now()
         FROM next
         WHERE j.id = next.job_id
         RETURNING {JOB_COLS}"
    ));
    Ok(sqlx::query_as(q)
        .bind(workspace_id)
        .bind(worker_id)
        .bind(lease_ms)
        .fetch_optional(db)
        .await?)
}

pub async fn lock_job(db: impl PgExecutor<'_>, id: Uuid) -> Result<JobRow, AppError> {
    let q = AssertSqlSafe(format!(
        "SELECT {JOB_COLS} FROM execution_jobs WHERE id = $1 FOR UPDATE"
    ));
    sqlx::query_as(q)
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn report_progress(
    db: impl PgExecutor<'_>,
    id: Uuid,
    draft_text: Option<&str>,
    thinking_text: Option<&str>,
    status: &str,
) -> Result<JobRow, AppError> {
    let q = AssertSqlSafe(format!(
        "UPDATE execution_jobs SET
            draft_text = coalesce($2, draft_text),
            thinking_text = coalesce($3, thinking_text),
            status = $4,
            lease_expires_at = CASE WHEN $4 = 'running' THEN now() + interval '60 seconds' ELSE lease_expires_at END,
            updated_at = now()
         WHERE id = $1 RETURNING {JOB_COLS}"
    ));
    Ok(sqlx::query_as(q)
        .bind(id)
        .bind(draft_text)
        .bind(thinking_text)
        .bind(status)
        .fetch_one(db)
        .await?)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_approval(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    agent_id: &str,
    conversation_id: &str,
    thread_id: &str,
    tool_name: &str,
    summary: &str,
    target_path: Option<&str>,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO approvals (id, workspace_id, agent_id, conversation_id, thread_id, tool_name, summary, target_path, status)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'pending') ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(agent_id)
    .bind(conversation_id)
    .bind(thread_id)
    .bind(tool_name)
    .bind(summary)
    .bind(target_path)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn complete_job(
    db: impl PgExecutor<'_>,
    id: Uuid,
    status: &str,
    error_message: Option<&str>,
) -> Result<JobRow, AppError> {
    let q = AssertSqlSafe(format!(
        "UPDATE execution_jobs SET
            status = $2,
            lease_owner = NULL,
            lease_expires_at = NULL,
            error_message = $3,
            updated_at = now()
         WHERE id = $1 RETURNING {JOB_COLS}"
    ));
    Ok(sqlx::query_as(q)
        .bind(id)
        .bind(status)
        .bind(error_message)
        .fetch_one(db)
        .await?)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_assistant_message(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    conversation_id: &str,
    thread_id: &str,
    sender_name: &str,
    sender_agent_id: Option<&str>,
    text: &str,
    blocks_json: &str,
    attachment_file_ids: &[String],
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO messages (id, workspace_id, conversation_id, thread_id, role, sender_name, sender_agent_id, text, blocks_json, attachment_file_ids)
         VALUES ($1,$2,$3,$4,'assistant',$5,$6,$7,$8,$9)",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(conversation_id)
    .bind(thread_id)
    .bind(sender_name)
    .bind(sender_agent_id)
    .bind(text)
    .bind(blocks_json)
    .bind(attachment_file_ids)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn update_task_status(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    task_id: Uuid,
    status: &str,
) -> Result<Option<i64>, AppError> {
    Ok(sqlx::query_scalar(
        "UPDATE tasks SET status = $3, version = version + 1, updated_at = now()
         WHERE workspace_id = $1 AND id = $2 RETURNING version",
    )
    .bind(workspace_id)
    .bind(task_id)
    .bind(status)
    .fetch_optional(db)
    .await?)
}

pub async fn list_jobs(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    status: Option<&str>,
    target_id: Option<&str>,
) -> Result<Vec<JobRow>, AppError> {
    let q = AssertSqlSafe(format!(
        "SELECT {JOB_COLS} FROM execution_jobs
         WHERE workspace_id = $1
         AND ($2::text IS NULL OR status = $2)
         AND ($3::text IS NULL OR target_id = $3)
         ORDER BY created_at DESC LIMIT 200"
    ));
    Ok(sqlx::query_as(q)
        .bind(workspace_id)
        .bind(status)
        .bind(target_id)
        .fetch_all(db)
        .await?)
}
