use foundation_core::AppError;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor};
use uuid::Uuid;

#[derive(FromRow)]
pub struct TaskRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: String,
    pub parent_task_id: Option<String>,
    pub title: String,
    pub description: String,
    pub status: String,
    pub priority: String,
    pub assignee_kind: Option<String>,
    pub assignee_id: Option<String>,
    pub depends_on_task_ids: Vec<String>,
    pub is_plan: bool,
    pub version: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
    pub erased: bool,
}

const COLUMNS: &str = "id, workspace_id, project_id, parent_task_id, title, description, status,
    priority, assignee_kind, assignee_id, depends_on_task_ids, is_plan, version,
    (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms,
    deleted_at IS NOT NULL AS deleted,
    coalesce(deleted_at < now() - interval '30 days', false) AS erased";

fn returning(statement: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("{statement} RETURNING {COLUMNS}"))
}

fn select(condition: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("SELECT {COLUMNS} FROM tasks WHERE {condition}"))
}

pub struct NewTask<'a> {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: &'a str,
    pub parent_task_id: Option<&'a str>,
    pub title: &'a str,
    pub description: &'a str,
    pub priority: &'a str,
    pub assignee_kind: Option<&'a str>,
    pub assignee_id: Option<&'a str>,
    pub depends_on_task_ids: &'a [String],
    pub is_plan: bool,
}

pub async fn insert(db: impl PgExecutor<'_>, t: NewTask<'_>) -> Result<Option<TaskRow>, AppError> {
    Ok(sqlx::query_as(returning(
        "INSERT INTO tasks (
            id, workspace_id, project_id, parent_task_id, title, description,
            priority, assignee_kind, assignee_id, depends_on_task_ids, is_plan
        ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) ON CONFLICT DO NOTHING",
    ))
    .bind(t.id)
    .bind(t.workspace_id)
    .bind(t.project_id)
    .bind(t.parent_task_id)
    .bind(t.title)
    .bind(t.description)
    .bind(t.priority)
    .bind(t.assignee_kind)
    .bind(t.assignee_id)
    .bind(t.depends_on_task_ids)
    .bind(t.is_plan)
    .fetch_optional(db)
    .await?)
}

pub async fn lock(db: impl PgExecutor<'_>, id: Uuid) -> Result<TaskRow, AppError> {
    sqlx::query_as(select("id = $1 FOR UPDATE"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound)
}

#[allow(clippy::too_many_arguments)]
pub async fn update(
    db: impl PgExecutor<'_>,
    id: Uuid,
    title: Option<&str>,
    description: Option<&str>,
    status: Option<&str>,
    priority: Option<&str>,
    assignee_kind: Option<&str>,
    assignee_id: Option<&str>,
) -> Result<TaskRow, AppError> {
    Ok(sqlx::query_as(returning(
        "UPDATE tasks SET
            title = coalesce($2, title),
            description = coalesce($3, description),
            status = coalesce($4, status),
            priority = coalesce($5, priority),
            assignee_kind = coalesce($6, assignee_kind),
            assignee_id = coalesce($7, assignee_id),
            version = version + 1,
            updated_at = now()
         WHERE id = $1",
    ))
    .bind(id)
    .bind(title)
    .bind(description)
    .bind(status)
    .bind(priority)
    .bind(assignee_kind)
    .bind(assignee_id)
    .fetch_one(db)
    .await?)
}

pub async fn set_deleted(db: impl PgExecutor<'_>, id: Uuid, deleted: bool) -> Result<TaskRow, AppError> {
    Ok(sqlx::query_as(returning(
        "UPDATE tasks SET deleted_at = CASE WHEN $2 THEN now() END, version = version + 1, updated_at = now()
         WHERE id = $1",
    ))
    .bind(id)
    .bind(deleted)
    .fetch_one(db)
    .await?)
}

pub async fn enqueue_task_job(
    db: impl PgExecutor<'_>,
    job_id: Uuid,
    workspace_id: Uuid,
    task_id: &str,
    prompt: &str,
    payload_json: &str,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO execution_jobs (id, workspace_id, kind, target_id, prompt, payload_json, status)
         VALUES ($1,$2,'task_attempt',$3,$4,$5,'queued')",
    )
    .bind(job_id)
    .bind(workspace_id)
    .bind(task_id)
    .bind(prompt)
    .bind(payload_json)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn get(db: impl PgExecutor<'_>, workspace_id: Uuid, ids: &[Uuid]) -> Result<Vec<TaskRow>, AppError> {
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
) -> Result<Vec<TaskRow>, AppError> {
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
    sqlx::query(
        "UPDATE tasks SET title = '', description = ''
         WHERE deleted_at < now() - interval '30 days' AND (title <> '' OR description <> '')",
    )
    .execute(db)
    .await?;
    Ok(())
}
