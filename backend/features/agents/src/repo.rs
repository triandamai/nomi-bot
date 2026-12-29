use foundation_core::AppError;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor};
use uuid::Uuid;

#[derive(FromRow)]
pub struct AgentRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub title: String,
    pub avatar_seed: String,
    pub accent_color: String,
    pub system_soul: String,
    pub runtime_kind: String,
    pub acp_flavor: Option<String>,
    pub provider_id: String,
    pub model_id: String,
    pub permission_level: String,
    pub pinned: bool,
    pub uses_memory: bool,
    pub enabled_tools: Vec<String>,
    pub enabled_mcp_servers: Vec<String>,
    pub phase: String,
    pub version: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
    pub erased: bool,
}

const COLUMNS: &str = "id, workspace_id, name, title, avatar_seed, accent_color, system_soul,
    runtime_kind, acp_flavor, provider_id, model_id, permission_level, pinned, uses_memory,
    enabled_tools, enabled_mcp_servers, phase, version,
    (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms,
    deleted_at IS NOT NULL AS deleted,
    coalesce(deleted_at < now() - interval '30 days', false) AS erased";

fn returning(statement: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("{statement} RETURNING {COLUMNS}"))
}

fn select(condition: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("SELECT {COLUMNS} FROM agents WHERE {condition}"))
}

pub struct NewAgent<'a> {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: &'a str,
    pub title: &'a str,
    pub avatar_seed: &'a str,
    pub accent_color: &'a str,
    pub system_soul: &'a str,
    pub runtime_kind: &'a str,
    pub acp_flavor: Option<&'a str>,
    pub provider_id: &'a str,
    pub model_id: &'a str,
    pub permission_level: &'a str,
    pub pinned: bool,
    pub uses_memory: bool,
    pub enabled_tools: &'a [String],
    pub enabled_mcp_servers: &'a [String],
}

pub async fn insert(db: impl PgExecutor<'_>, a: NewAgent<'_>) -> Result<Option<AgentRow>, AppError> {
    let statement = returning(
        "INSERT INTO agents (
            id, workspace_id, name, title, avatar_seed, accent_color, system_soul,
            runtime_kind, acp_flavor, provider_id, model_id, permission_level,
            pinned, uses_memory, enabled_tools, enabled_mcp_servers
        ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16)
        ON CONFLICT DO NOTHING",
    );
    Ok(sqlx::query_as(statement)
        .bind(a.id)
        .bind(a.workspace_id)
        .bind(a.name)
        .bind(a.title)
        .bind(a.avatar_seed)
        .bind(a.accent_color)
        .bind(a.system_soul)
        .bind(a.runtime_kind)
        .bind(a.acp_flavor)
        .bind(a.provider_id)
        .bind(a.model_id)
        .bind(a.permission_level)
        .bind(a.pinned)
        .bind(a.uses_memory)
        .bind(a.enabled_tools)
        .bind(a.enabled_mcp_servers)
        .fetch_optional(db)
        .await?)
}

pub async fn lock(db: impl PgExecutor<'_>, id: Uuid) -> Result<AgentRow, AppError> {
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
    name: Option<&str>,
    title: Option<&str>,
    accent_color: Option<&str>,
    system_soul: Option<&str>,
    runtime_kind: Option<&str>,
    acp_flavor: Option<&str>,
    provider_id: Option<&str>,
    model_id: Option<&str>,
    permission_level: Option<&str>,
    pinned: Option<bool>,
    uses_memory: Option<bool>,
    phase: Option<&str>,
) -> Result<AgentRow, AppError> {
    let statement = returning(
        "UPDATE agents SET
            name = coalesce($2, name),
            title = coalesce($3, title),
            accent_color = coalesce($4, accent_color),
            system_soul = coalesce($5, system_soul),
            runtime_kind = coalesce($6, runtime_kind),
            acp_flavor = coalesce($7, acp_flavor),
            provider_id = coalesce($8, provider_id),
            model_id = coalesce($9, model_id),
            permission_level = coalesce($10, permission_level),
            pinned = coalesce($11, pinned),
            uses_memory = coalesce($12, uses_memory),
            phase = coalesce($13, phase),
            version = version + 1,
            updated_at = now()
         WHERE id = $1",
    );
    Ok(sqlx::query_as(statement)
        .bind(id)
        .bind(name)
        .bind(title)
        .bind(accent_color)
        .bind(system_soul)
        .bind(runtime_kind)
        .bind(acp_flavor)
        .bind(provider_id)
        .bind(model_id)
        .bind(permission_level)
        .bind(pinned)
        .bind(uses_memory)
        .bind(phase)
        .fetch_one(db)
        .await?)
}

pub async fn set_deleted(db: impl PgExecutor<'_>, id: Uuid, deleted: bool) -> Result<AgentRow, AppError> {
    let statement = returning(
        "UPDATE agents SET deleted_at = CASE WHEN $2 THEN now() END, version = version + 1, updated_at = now()
         WHERE id = $1",
    );
    Ok(sqlx::query_as(statement).bind(id).bind(deleted).fetch_one(db).await?)
}

pub async fn get(db: impl PgExecutor<'_>, workspace_id: Uuid, ids: &[Uuid]) -> Result<Vec<AgentRow>, AppError> {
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
) -> Result<Vec<AgentRow>, AppError> {
    Ok(sqlx::query_as(select(
        "workspace_id = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR id < $2)
         AND ($3::text IS NULL OR strpos(lower(name), lower($3)) > 0 OR strpos(lower(title), lower($3)) > 0)
         ORDER BY id DESC LIMIT $4",
    ))
    .bind(workspace_id)
    .bind(after)
    .bind(search)
    .bind(limit)
    .fetch_all(db)
    .await?)
}

pub async fn erase_deleted(db: impl PgExecutor<'_>) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE agents SET name = '', title = '', system_soul = ''
         WHERE deleted_at < now() - interval '30 days' AND (name <> '' OR title <> '' OR system_soul <> '')",
    )
    .execute(db)
    .await?;
    Ok(())
}
