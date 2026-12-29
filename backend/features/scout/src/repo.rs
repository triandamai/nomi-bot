use foundation_core::AppError;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor};
use uuid::Uuid;

#[derive(FromRow)]
pub struct FollowUpRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub agent_id: String,
    pub thread_id: Option<String>,
    pub topic: String,
    pub title: String,
    pub detail: String,
    pub draft_reply: Option<String>,
    pub status: String,
    pub pinned: bool,
    pub due_at_ms: Option<i64>,
    pub snoozed_until_ms: Option<i64>,
    pub version: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
}

#[derive(FromRow)]
pub struct RoutineRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub agent_id: String,
    pub name: String,
    pub prompt: String,
    pub trigger_kind: String,
    pub schedule: String,
    pub check_script: Option<String>,
    pub quiet_run: bool,
    pub enabled: bool,
    pub last_run_at_ms: Option<i64>,
    pub last_status: Option<String>,
}

#[derive(FromRow)]
pub struct WorkflowRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub description: String,
    pub revision: i64,
    pub graph_json: String,
    pub updated_at_ms: i64,
}

#[derive(FromRow)]
pub struct AutomationRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: String,
    pub name: String,
    pub enabled: bool,
    pub trigger_json: String,
    pub plan_json: String,
    pub require_approval: bool,
    pub max_active_runs: i32,
    pub max_runs_per_day: i32,
}

#[derive(FromRow)]
pub struct ScoutConfigRow {
    pub workspace_id: Uuid,
    pub enabled: bool,
    pub daily_budget: i32,
    pub quiet_start_hour: i32,
    pub quiet_end_hour: i32,
}

const FOLLOW_UP_COLS: &str = "id, workspace_id, agent_id, thread_id, topic, title, detail, draft_reply,
    status, pinned, due_at_ms, snoozed_until_ms, version,
    (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms,
    deleted_at IS NOT NULL AS deleted";

pub async fn get_follow_ups(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<FollowUpRow>, AppError> {
    let q = AssertSqlSafe(format!(
        "SELECT {FOLLOW_UP_COLS} FROM follow_ups WHERE workspace_id = $1 AND id = ANY($2) AND deleted_at IS NULL"
    ));
    Ok(sqlx::query_as(q).bind(workspace_id).bind(ids).fetch_all(db).await?)
}

pub async fn list_follow_ups(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    status: Option<&str>,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<FollowUpRow>, AppError> {
    let q = AssertSqlSafe(format!(
        "SELECT {FOLLOW_UP_COLS} FROM follow_ups
         WHERE workspace_id = $1 AND deleted_at IS NULL
         AND ($2::text IS NULL OR status = $2)
         AND ($3::uuid IS NULL OR id < $3)
         ORDER BY id DESC LIMIT $4"
    ));
    Ok(sqlx::query_as(q)
        .bind(workspace_id)
        .bind(status)
        .bind(after)
        .bind(limit)
        .fetch_all(db)
        .await?)
}

pub async fn lock_follow_up(db: impl PgExecutor<'_>, id: Uuid) -> Result<FollowUpRow, AppError> {
    let q = AssertSqlSafe(format!(
        "SELECT {FOLLOW_UP_COLS} FROM follow_ups WHERE id = $1 FOR UPDATE"
    ));
    sqlx::query_as(q)
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn act_follow_up(
    db: impl PgExecutor<'_>,
    id: Uuid,
    status: Option<&str>,
    pinned: Option<bool>,
    snoozed_until_ms: Option<i64>,
) -> Result<FollowUpRow, AppError> {
    let q = AssertSqlSafe(format!(
        "UPDATE follow_ups SET
            status = coalesce($2, status),
            pinned = coalesce($3, pinned),
            snoozed_until_ms = coalesce($4, snoozed_until_ms),
            version = version + 1,
            updated_at = now()
         WHERE id = $1 RETURNING {FOLLOW_UP_COLS}"
    ));
    Ok(sqlx::query_as(q)
        .bind(id)
        .bind(status)
        .bind(pinned)
        .bind(snoozed_until_ms)
        .fetch_one(db)
        .await?)
}

#[allow(clippy::too_many_arguments)]
pub async fn upsert_routine(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    agent_id: &str,
    name: &str,
    prompt: &str,
    trigger_kind: &str,
    schedule: &str,
    check_script: Option<&str>,
    quiet_run: bool,
    enabled: bool,
) -> Result<RoutineRow, AppError> {
    Ok(sqlx::query_as(
        "INSERT INTO routines (id, workspace_id, agent_id, name, prompt, trigger_kind, schedule, check_script, quiet_run, enabled)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
         ON CONFLICT (id) DO UPDATE SET
            agent_id = EXCLUDED.agent_id, name = EXCLUDED.name, prompt = EXCLUDED.prompt,
            trigger_kind = EXCLUDED.trigger_kind, schedule = EXCLUDED.schedule,
            check_script = EXCLUDED.check_script, quiet_run = EXCLUDED.quiet_run,
            enabled = EXCLUDED.enabled, updated_at = now()
         WHERE routines.workspace_id = EXCLUDED.workspace_id
         RETURNING id, workspace_id, agent_id, name, prompt, trigger_kind, schedule,
             check_script, quiet_run, enabled, last_run_at_ms, last_status",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(agent_id)
    .bind(name)
    .bind(prompt)
    .bind(trigger_kind)
    .bind(schedule)
    .bind(check_script)
    .bind(quiet_run)
    .bind(enabled)
    .fetch_one(db)
    .await?)
}

pub async fn delete_routine(db: impl PgExecutor<'_>, workspace_id: Uuid, id: Uuid) -> Result<(), AppError> {
    sqlx::query("DELETE FROM routines WHERE workspace_id = $1 AND id = $2")
        .bind(workspace_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn list_routines(db: impl PgExecutor<'_>, workspace_id: Uuid) -> Result<Vec<RoutineRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT id, workspace_id, agent_id, name, prompt, trigger_kind, schedule,
            check_script, quiet_run, enabled, last_run_at_ms, last_status
         FROM routines WHERE workspace_id = $1 ORDER BY name",
    )
    .bind(workspace_id)
    .fetch_all(db)
    .await?)
}

pub async fn upsert_workflow(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    name: &str,
    description: &str,
    graph_json: &str,
) -> Result<WorkflowRow, AppError> {
    Ok(sqlx::query_as(
        "INSERT INTO workflows (id, workspace_id, name, description, graph_json)
         VALUES ($1,$2,$3,$4,$5)
         ON CONFLICT (id) DO UPDATE SET
            name = EXCLUDED.name, description = EXCLUDED.description, graph_json = EXCLUDED.graph_json,
            revision = workflows.revision + 1, updated_at = now()
         WHERE workflows.workspace_id = EXCLUDED.workspace_id
         RETURNING id, workspace_id, name, description, revision, graph_json,
             (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(name)
    .bind(description)
    .bind(graph_json)
    .fetch_one(db)
    .await?)
}

pub async fn delete_workflow(db: impl PgExecutor<'_>, workspace_id: Uuid, id: Uuid) -> Result<(), AppError> {
    sqlx::query("DELETE FROM workflows WHERE workspace_id = $1 AND id = $2")
        .bind(workspace_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn list_workflows(db: impl PgExecutor<'_>, workspace_id: Uuid) -> Result<Vec<WorkflowRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT id, workspace_id, name, description, revision, graph_json,
            (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms
         FROM workflows WHERE workspace_id = $1 ORDER BY name",
    )
    .bind(workspace_id)
    .fetch_all(db)
    .await?)
}

#[allow(clippy::too_many_arguments)]
pub async fn upsert_automation(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    project_id: &str,
    name: &str,
    enabled: bool,
    trigger_json: &str,
    plan_json: &str,
    require_approval: bool,
    max_active_runs: i32,
    max_runs_per_day: i32,
) -> Result<AutomationRow, AppError> {
    Ok(sqlx::query_as(
        "INSERT INTO automations (id, workspace_id, project_id, name, enabled, trigger_json, plan_json, require_approval, max_active_runs, max_runs_per_day)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
         ON CONFLICT (id) DO UPDATE SET
            project_id = EXCLUDED.project_id, name = EXCLUDED.name, enabled = EXCLUDED.enabled,
            trigger_json = EXCLUDED.trigger_json, plan_json = EXCLUDED.plan_json,
            require_approval = EXCLUDED.require_approval, max_active_runs = EXCLUDED.max_active_runs,
            max_runs_per_day = EXCLUDED.max_runs_per_day, updated_at = now()
         WHERE automations.workspace_id = EXCLUDED.workspace_id
         RETURNING id, workspace_id, project_id, name, enabled, trigger_json, plan_json,
             require_approval, max_active_runs, max_runs_per_day",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(project_id)
    .bind(name)
    .bind(enabled)
    .bind(trigger_json)
    .bind(plan_json)
    .bind(require_approval)
    .bind(max_active_runs)
    .bind(max_runs_per_day)
    .fetch_one(db)
    .await?)
}

pub async fn delete_automation(db: impl PgExecutor<'_>, workspace_id: Uuid, id: Uuid) -> Result<(), AppError> {
    sqlx::query("DELETE FROM automations WHERE workspace_id = $1 AND id = $2")
        .bind(workspace_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn list_automations(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    project_id: Option<&str>,
) -> Result<Vec<AutomationRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT id, workspace_id, project_id, name, enabled, trigger_json, plan_json,
            require_approval, max_active_runs, max_runs_per_day
         FROM automations WHERE workspace_id = $1 AND ($2::text IS NULL OR project_id = $2)
         ORDER BY name",
    )
    .bind(workspace_id)
    .bind(project_id)
    .fetch_all(db)
    .await?)
}

pub async fn get_config(db: impl PgExecutor<'_>, workspace_id: Uuid) -> Result<Option<ScoutConfigRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT workspace_id, enabled, daily_budget, quiet_start_hour, quiet_end_hour
         FROM scout_configs WHERE workspace_id = $1",
    )
    .bind(workspace_id)
    .fetch_optional(db)
    .await?)
}

pub async fn upsert_config(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    enabled: bool,
    daily_budget: i32,
    quiet_start_hour: i32,
    quiet_end_hour: i32,
) -> Result<ScoutConfigRow, AppError> {
    Ok(sqlx::query_as(
        "INSERT INTO scout_configs (workspace_id, enabled, daily_budget, quiet_start_hour, quiet_end_hour)
         VALUES ($1,$2,$3,$4,$5)
         ON CONFLICT (workspace_id) DO UPDATE SET
            enabled = EXCLUDED.enabled, daily_budget = EXCLUDED.daily_budget,
            quiet_start_hour = EXCLUDED.quiet_start_hour, quiet_end_hour = EXCLUDED.quiet_end_hour,
            updated_at = now()
         RETURNING workspace_id, enabled, daily_budget, quiet_start_hour, quiet_end_hour",
    )
    .bind(workspace_id)
    .bind(enabled)
    .bind(daily_budget)
    .bind(quiet_start_hour)
    .bind(quiet_end_hour)
    .fetch_one(db)
    .await?)
}

pub async fn enqueue_job(
    db: impl PgExecutor<'_>,
    job_id: Uuid,
    workspace_id: Uuid,
    kind: &str,
    target_id: &str,
    payload_json: &str,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO execution_jobs (id, workspace_id, kind, target_id, prompt, payload_json, status)
         VALUES ($1,$2,$3,$4,'',$5,'queued')",
    )
    .bind(job_id)
    .bind(workspace_id)
    .bind(kind)
    .bind(target_id)
    .bind(payload_json)
    .execute(db)
    .await?;
    Ok(())
}
