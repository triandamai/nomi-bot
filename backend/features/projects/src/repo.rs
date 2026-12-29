use foundation_core::AppError;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor};
use uuid::Uuid;

#[derive(FromRow)]
pub struct ProjectRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub department_id: Option<String>,
    pub name: String,
    pub description: String,
    pub status: String,
    pub context_content: String,
    pub context_revision: i64,
    pub agent_ids: Vec<String>,
    pub version: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
    pub erased: bool,
}

#[derive(FromRow)]
pub struct DepartmentRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub description: String,
    pub agent_ids: Vec<String>,
    pub updated_at_ms: i64,
}

const COLUMNS: &str = "id, workspace_id, department_id, name, description, status,
    context_content, context_revision, agent_ids, version,
    (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms,
    deleted_at IS NOT NULL AS deleted,
    coalesce(deleted_at < now() - interval '30 days', false) AS erased";

fn returning(statement: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("{statement} RETURNING {COLUMNS}"))
}

fn select(condition: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("SELECT {COLUMNS} FROM projects WHERE {condition}"))
}

#[allow(clippy::too_many_arguments)]
pub async fn insert(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    department_id: Option<&str>,
    name: &str,
    description: &str,
    context_content: &str,
    agent_ids: &[String],
) -> Result<Option<ProjectRow>, AppError> {
    Ok(sqlx::query_as(returning(
        "INSERT INTO projects (id, workspace_id, department_id, name, description, context_content, agent_ids)
         VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT DO NOTHING",
    ))
    .bind(id)
    .bind(workspace_id)
    .bind(department_id)
    .bind(name)
    .bind(description)
    .bind(context_content)
    .bind(agent_ids)
    .fetch_optional(db)
    .await?)
}

pub async fn insert_department(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    name: &str,
    description: &str,
    agent_ids: &[String],
) -> Result<DepartmentRow, AppError> {
    Ok(sqlx::query_as(
        "INSERT INTO departments (id, workspace_id, name, description, agent_ids)
         VALUES ($1,$2,$3,$4,$5)
         ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, description = EXCLUDED.description,
             agent_ids = EXCLUDED.agent_ids, updated_at = now()
         RETURNING id, workspace_id, name, description, agent_ids,
             (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(name)
    .bind(description)
    .bind(agent_ids)
    .fetch_one(db)
    .await?)
}

pub async fn list_departments(db: impl PgExecutor<'_>, workspace_id: Uuid) -> Result<Vec<DepartmentRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT id, workspace_id, name, description, agent_ids,
            (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms
         FROM departments WHERE workspace_id = $1 ORDER BY name",
    )
    .bind(workspace_id)
    .fetch_all(db)
    .await?)
}

pub async fn lock(db: impl PgExecutor<'_>, id: Uuid) -> Result<ProjectRow, AppError> {
    sqlx::query_as(select("id = $1 FOR UPDATE"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn update(
    db: impl PgExecutor<'_>,
    id: Uuid,
    name: Option<&str>,
    description: Option<&str>,
    status: Option<&str>,
    context_content: Option<&str>,
) -> Result<ProjectRow, AppError> {
    Ok(sqlx::query_as(returning(
        "UPDATE projects SET
            name = coalesce($2, name),
            description = coalesce($3, description),
            status = coalesce($4, status),
            context_content = coalesce($5, context_content),
            context_revision = CASE WHEN $5 IS NOT NULL THEN context_revision + 1 ELSE context_revision END,
            version = version + 1,
            updated_at = now()
         WHERE id = $1",
    ))
    .bind(id)
    .bind(name)
    .bind(description)
    .bind(status)
    .bind(context_content)
    .fetch_one(db)
    .await?)
}

pub async fn set_deleted(db: impl PgExecutor<'_>, id: Uuid, deleted: bool) -> Result<ProjectRow, AppError> {
    Ok(sqlx::query_as(returning(
        "UPDATE projects SET deleted_at = CASE WHEN $2 THEN now() END, version = version + 1, updated_at = now()
         WHERE id = $1",
    ))
    .bind(id)
    .bind(deleted)
    .fetch_one(db)
    .await?)
}

pub async fn get(db: impl PgExecutor<'_>, workspace_id: Uuid, ids: &[Uuid]) -> Result<Vec<ProjectRow>, AppError> {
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
    search: Option<&str>,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<ProjectRow>, AppError> {
    Ok(sqlx::query_as(select(
        "workspace_id = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR id < $2)
         AND ($3::text IS NULL OR strpos(lower(name), lower($3)) > 0 OR strpos(lower(description), lower($3)) > 0)
         ORDER BY id DESC LIMIT $4",
    ))
    .bind(workspace_id)
    .bind(after)
    .bind(search)
    .bind(limit)
    .fetch_all(db)
    .await?)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_task_and_job(
    db: &mut sqlx::PgConnection,
    task_id: Uuid,
    job_id: Uuid,
    workspace_id: Uuid,
    project_id: &str,
    title: &str,
    description: &str,
    is_plan: bool,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO tasks (id, workspace_id, project_id, title, description, status, priority, is_plan)
         VALUES ($1,$2,$3,$4,$5,'queued','normal',$6)",
    )
    .bind(task_id)
    .bind(workspace_id)
    .bind(project_id)
    .bind(title)
    .bind(description)
    .bind(is_plan)
    .execute(&mut *db)
    .await?;
    let payload = serde_json::json!({
        "task_id": task_id.to_string(),
        "project_id": project_id,
    })
    .to_string();
    sqlx::query(
        "INSERT INTO execution_jobs (id, workspace_id, kind, target_id, prompt, payload_json, status)
         VALUES ($1,$2,'task_attempt',$3,$4,$5,'queued')",
    )
    .bind(job_id)
    .bind(workspace_id)
    .bind(task_id.to_string())
    .bind(description)
    .bind(payload)
    .execute(&mut *db)
    .await?;
    Ok(())
}

pub async fn erase_deleted(db: impl PgExecutor<'_>) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE projects SET name = '', description = '', context_content = ''
         WHERE deleted_at < now() - interval '30 days' AND (name <> '' OR description <> '' OR context_content <> '')",
    )
    .execute(db)
    .await?;
    Ok(())
}
