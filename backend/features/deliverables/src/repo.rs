use foundation_core::AppError;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor};
use uuid::Uuid;

#[derive(FromRow)]
pub struct DeliverableRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: String,
    pub task_id: Option<String>,
    pub owner_id: String,
    pub owner_kind: String,
    pub title: String,
    pub kind: String,
    pub current_version: i64,
    pub file_id: Option<String>,
    pub approval_status: String,
    pub version: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
    pub erased: bool,
}

const COLUMNS: &str = "id, workspace_id, project_id, task_id, owner_id, owner_kind, title, kind,
    current_version, file_id, approval_status, version,
    (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms,
    deleted_at IS NOT NULL AS deleted,
    coalesce(deleted_at < now() - interval '30 days', false) AS erased";

fn returning(statement: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("{statement} RETURNING {COLUMNS}"))
}

fn select(condition: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("SELECT {COLUMNS} FROM deliverables WHERE {condition}"))
}

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    project_id: &str,
    task_id: Option<&str>,
    owner_id: &str,
    owner_kind: &str,
    title: &str,
    kind: &str,
    file_id: Option<&str>,
) -> Result<Option<DeliverableRow>, AppError> {
    Ok(sqlx::query_as(returning(
        "INSERT INTO deliverables (id, workspace_id, project_id, task_id, owner_id, owner_kind, title, kind, file_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) ON CONFLICT DO NOTHING",
    ))
    .bind(id)
    .bind(workspace_id)
    .bind(project_id)
    .bind(task_id)
    .bind(owner_id)
    .bind(owner_kind)
    .bind(title)
    .bind(kind)
    .bind(file_id)
    .fetch_optional(db)
    .await?)
}

pub async fn lock(db: impl PgExecutor<'_>, id: Uuid) -> Result<DeliverableRow, AppError> {
    sqlx::query_as(select("id = $1 FOR UPDATE"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn update(
    db: impl PgExecutor<'_>,
    id: Uuid,
    title: Option<&str>,
    file_id: Option<&str>,
    approval_status: Option<&str>,
) -> Result<DeliverableRow, AppError> {
    Ok(sqlx::query_as(returning(
        "UPDATE deliverables SET
            title = coalesce($2, title),
            file_id = coalesce($3, file_id),
            current_version = CASE WHEN $3 IS NOT NULL THEN current_version + 1 ELSE current_version END,
            approval_status = coalesce($4, approval_status),
            version = version + 1,
            updated_at = now()
         WHERE id = $1",
    ))
    .bind(id)
    .bind(title)
    .bind(file_id)
    .bind(approval_status)
    .fetch_one(db)
    .await?)
}

pub async fn set_deleted(db: impl PgExecutor<'_>, id: Uuid, deleted: bool) -> Result<DeliverableRow, AppError> {
    Ok(sqlx::query_as(returning(
        "UPDATE deliverables SET deleted_at = CASE WHEN $2 THEN now() END, version = version + 1, updated_at = now()
         WHERE id = $1",
    ))
    .bind(id)
    .bind(deleted)
    .fetch_one(db)
    .await?)
}

pub async fn enqueue_studio_job(
    db: impl PgExecutor<'_>,
    job_id: Uuid,
    workspace_id: Uuid,
    deliverable_id: &str,
    brief: &str,
    payload_json: &str,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO execution_jobs (id, workspace_id, kind, target_id, prompt, payload_json, status)
         VALUES ($1,$2,'studio_production',$3,$4,$5,'queued')",
    )
    .bind(job_id)
    .bind(workspace_id)
    .bind(deliverable_id)
    .bind(brief)
    .bind(payload_json)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn get(db: impl PgExecutor<'_>, workspace_id: Uuid, ids: &[Uuid]) -> Result<Vec<DeliverableRow>, AppError> {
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
    project_id: Option<&str>,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<DeliverableRow>, AppError> {
    Ok(sqlx::query_as(select(
        "workspace_id = $1 AND deleted_at IS NULL
         AND ($2::text IS NULL OR project_id = $2)
         AND ($3::uuid IS NULL OR id < $3)
         ORDER BY id DESC LIMIT $4",
    ))
    .bind(workspace_id)
    .bind(project_id)
    .bind(after)
    .bind(limit)
    .fetch_all(db)
    .await?)
}

pub async fn erase_deleted(db: impl PgExecutor<'_>) -> Result<(), AppError> {
    sqlx::query("UPDATE deliverables SET title = '' WHERE deleted_at < now() - interval '30 days' AND title <> ''")
        .execute(db)
        .await?;
    Ok(())
}
