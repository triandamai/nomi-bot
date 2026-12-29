use foundation_core::AppError;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor};
use uuid::Uuid;

#[derive(FromRow)]
pub struct MemoryRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub content: String,
    pub kind: String,
    pub scope: String,
    pub scope_id: Option<String>,
    pub pinned: bool,
    pub archived: bool,
    pub version: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
}

#[derive(FromRow)]
pub struct ProviderRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub label: String,
    pub kind: String,
    pub base_url: String,
    pub default_model: String,
    pub credential_ref: Option<String>,
    pub enabled: bool,
}

#[derive(FromRow)]
pub struct McpServerRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub transport: String,
    pub url: Option<String>,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub enabled: bool,
    pub discovered_tools: i32,
}

#[derive(FromRow)]
pub struct CustomToolRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub manifest_json: String,
    pub enabled: bool,
    pub updated_at_ms: i64,
}

#[derive(FromRow)]
pub struct SkillRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub slug: String,
    pub agent_id: Option<String>,
    pub source_root: String,
    pub skill_md: String,
    pub sha256: String,
    pub enabled: bool,
    pub updated_at_ms: i64,
}

#[derive(FromRow)]
pub struct CrewPackageRow {
    pub digest: String,
    pub workspace_id: Uuid,
    pub publisher: String,
    pub slug: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub signed_json: String,
    pub added_at_ms: i64,
}

const MEM_COLS: &str = "id, workspace_id, content, kind, scope, scope_id, pinned, archived, version,
    (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms,
    deleted_at IS NOT NULL AS deleted";

pub async fn get_memories(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<MemoryRow>, AppError> {
    let q = AssertSqlSafe(format!(
        "SELECT {MEM_COLS} FROM memories WHERE workspace_id = $1 AND id = ANY($2) AND deleted_at IS NULL"
    ));
    Ok(sqlx::query_as(q).bind(workspace_id).bind(ids).fetch_all(db).await?)
}

pub async fn list_memories(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    search: Option<&str>,
    scope_id: Option<&str>,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<MemoryRow>, AppError> {
    let q = AssertSqlSafe(format!(
        "SELECT {MEM_COLS} FROM memories
         WHERE workspace_id = $1 AND deleted_at IS NULL
         AND ($2::text IS NULL OR strpos(lower(content), lower($2)) > 0)
         AND ($3::text IS NULL OR scope_id = $3)
         AND ($4::uuid IS NULL OR id < $4)
         ORDER BY id DESC LIMIT $5"
    ));
    Ok(sqlx::query_as(q)
        .bind(workspace_id)
        .bind(search)
        .bind(scope_id)
        .bind(after)
        .bind(limit)
        .fetch_all(db)
        .await?)
}

#[allow(clippy::too_many_arguments)]
pub async fn upsert_memory(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    content: &str,
    kind: &str,
    scope: &str,
    scope_id: Option<&str>,
    pinned: bool,
) -> Result<MemoryRow, AppError> {
    let q = AssertSqlSafe(format!(
        "INSERT INTO memories (id, workspace_id, content, kind, scope, scope_id, pinned)
         VALUES ($1,$2,$3,$4,$5,$6,$7)
         ON CONFLICT (id) DO UPDATE SET
            content = EXCLUDED.content, kind = EXCLUDED.kind, scope = EXCLUDED.scope,
            scope_id = EXCLUDED.scope_id, pinned = EXCLUDED.pinned, deleted_at = NULL,
            version = memories.version + 1, updated_at = now()
         WHERE memories.workspace_id = EXCLUDED.workspace_id
         RETURNING {MEM_COLS}"
    ));
    Ok(sqlx::query_as(q)
        .bind(id)
        .bind(workspace_id)
        .bind(content)
        .bind(kind)
        .bind(scope)
        .bind(scope_id)
        .bind(pinned)
        .fetch_one(db)
        .await?)
}

pub async fn delete_memory(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Option<MemoryRow>, AppError> {
    let q = AssertSqlSafe(format!(
        "UPDATE memories SET deleted_at = now(), version = version + 1, updated_at = now()
         WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL RETURNING {MEM_COLS}"
    ));
    Ok(sqlx::query_as(q).bind(workspace_id).bind(id).fetch_optional(db).await?)
}

#[allow(clippy::too_many_arguments)]
pub async fn upsert_provider(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    label: &str,
    kind: &str,
    base_url: &str,
    default_model: &str,
    credential_ref: Option<&str>,
    enabled: bool,
) -> Result<ProviderRow, AppError> {
    Ok(sqlx::query_as(
        "INSERT INTO provider_accounts (id, workspace_id, label, kind, base_url, default_model, credential_ref, enabled)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
         ON CONFLICT (id) DO UPDATE SET
            label = EXCLUDED.label, kind = EXCLUDED.kind, base_url = EXCLUDED.base_url,
            default_model = EXCLUDED.default_model, credential_ref = EXCLUDED.credential_ref,
            enabled = EXCLUDED.enabled, updated_at = now()
         WHERE provider_accounts.workspace_id = EXCLUDED.workspace_id
         RETURNING id, workspace_id, label, kind, base_url, default_model, credential_ref, enabled",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(label)
    .bind(kind)
    .bind(base_url)
    .bind(default_model)
    .bind(credential_ref)
    .bind(enabled)
    .fetch_one(db)
    .await?)
}

pub async fn delete_by_table(
    db: impl PgExecutor<'_>,
    table: &'static str,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<(), AppError> {
    let q = AssertSqlSafe(format!("DELETE FROM {table} WHERE workspace_id = $1 AND id = $2"));
    sqlx::query(q).bind(workspace_id).bind(id).execute(db).await?;
    Ok(())
}

pub async fn list_providers(db: impl PgExecutor<'_>, workspace_id: Uuid) -> Result<Vec<ProviderRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT id, workspace_id, label, kind, base_url, default_model, credential_ref, enabled
         FROM provider_accounts WHERE workspace_id = $1 ORDER BY label",
    )
    .bind(workspace_id)
    .fetch_all(db)
    .await?)
}

#[allow(clippy::too_many_arguments)]
pub async fn upsert_mcp_server(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    name: &str,
    transport: &str,
    url: Option<&str>,
    command: Option<&str>,
    args: &[String],
    enabled: bool,
    discovered_tools: i32,
) -> Result<McpServerRow, AppError> {
    Ok(sqlx::query_as(
        "INSERT INTO mcp_servers (id, workspace_id, name, transport, url, command, args, enabled, discovered_tools)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
         ON CONFLICT (id) DO UPDATE SET
            name = EXCLUDED.name, transport = EXCLUDED.transport, url = EXCLUDED.url,
            command = EXCLUDED.command, args = EXCLUDED.args, enabled = EXCLUDED.enabled,
            discovered_tools = EXCLUDED.discovered_tools, updated_at = now()
         WHERE mcp_servers.workspace_id = EXCLUDED.workspace_id
         RETURNING id, workspace_id, name, transport, url, command, args, enabled, discovered_tools",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(name)
    .bind(transport)
    .bind(url)
    .bind(command)
    .bind(args)
    .bind(enabled)
    .bind(discovered_tools)
    .fetch_one(db)
    .await?)
}

pub async fn list_mcp_servers(db: impl PgExecutor<'_>, workspace_id: Uuid) -> Result<Vec<McpServerRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT id, workspace_id, name, transport, url, command, args, enabled, discovered_tools
         FROM mcp_servers WHERE workspace_id = $1 ORDER BY name",
    )
    .bind(workspace_id)
    .fetch_all(db)
    .await?)
}

pub async fn upsert_custom_tool(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    name: &str,
    manifest_json: &str,
    enabled: bool,
) -> Result<CustomToolRow, AppError> {
    Ok(sqlx::query_as(
        "INSERT INTO custom_tools (id, workspace_id, name, manifest_json, enabled)
         VALUES ($1,$2,$3,$4,$5)
         ON CONFLICT (id) DO UPDATE SET
            name = EXCLUDED.name, manifest_json = EXCLUDED.manifest_json,
            enabled = EXCLUDED.enabled, updated_at = now()
         WHERE custom_tools.workspace_id = EXCLUDED.workspace_id
         RETURNING id, workspace_id, name, manifest_json, enabled,
             (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(name)
    .bind(manifest_json)
    .bind(enabled)
    .fetch_one(db)
    .await?)
}

pub async fn list_custom_tools(db: impl PgExecutor<'_>, workspace_id: Uuid) -> Result<Vec<CustomToolRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT id, workspace_id, name, manifest_json, enabled,
            (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms
         FROM custom_tools WHERE workspace_id = $1 ORDER BY name",
    )
    .bind(workspace_id)
    .fetch_all(db)
    .await?)
}

#[allow(clippy::too_many_arguments)]
pub async fn upsert_skill(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    slug: &str,
    agent_id: Option<&str>,
    source_root: &str,
    skill_md: &str,
    sha256: &str,
    enabled: bool,
) -> Result<SkillRow, AppError> {
    Ok(sqlx::query_as(
        "INSERT INTO skills (id, workspace_id, slug, agent_id, source_root, skill_md, sha256, enabled)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
         ON CONFLICT (id) DO UPDATE SET
            slug = EXCLUDED.slug, agent_id = EXCLUDED.agent_id, source_root = EXCLUDED.source_root,
            skill_md = EXCLUDED.skill_md, sha256 = EXCLUDED.sha256, enabled = EXCLUDED.enabled,
            updated_at = now()
         WHERE skills.workspace_id = EXCLUDED.workspace_id
         RETURNING id, workspace_id, slug, agent_id, source_root, skill_md, sha256, enabled,
             (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(slug)
    .bind(agent_id)
    .bind(source_root)
    .bind(skill_md)
    .bind(sha256)
    .bind(enabled)
    .fetch_one(db)
    .await?)
}

pub async fn toggle_skill(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    slug: &str,
    agent_id: Option<&str>,
    enabled: bool,
) -> Result<SkillRow, AppError> {
    sqlx::query_as(
        "UPDATE skills SET enabled = $4, updated_at = now()
         WHERE workspace_id = $1 AND slug = $2 AND agent_id IS NOT DISTINCT FROM $3
         RETURNING id, workspace_id, slug, agent_id, source_root, skill_md, sha256, enabled,
             (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms",
    )
    .bind(workspace_id)
    .bind(slug)
    .bind(agent_id)
    .bind(enabled)
    .fetch_optional(db)
    .await?
    .ok_or(AppError::NotFound)
}

pub async fn list_skills(db: impl PgExecutor<'_>, workspace_id: Uuid) -> Result<Vec<SkillRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT id, workspace_id, slug, agent_id, source_root, skill_md, sha256, enabled,
            (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms
         FROM skills WHERE workspace_id = $1 ORDER BY slug",
    )
    .bind(workspace_id)
    .fetch_all(db)
    .await?)
}

#[allow(clippy::too_many_arguments)]
pub async fn upsert_crew_package(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    digest: &str,
    publisher: &str,
    slug: &str,
    name: &str,
    version: &str,
    description: &str,
    signed_json: &str,
    added_at_ms: i64,
) -> Result<CrewPackageRow, AppError> {
    Ok(sqlx::query_as(
        "INSERT INTO crew_packages (digest, workspace_id, publisher, slug, name, version, description, signed_json, added_at_ms)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
         ON CONFLICT (workspace_id, digest) DO UPDATE SET signed_json = EXCLUDED.signed_json
         RETURNING digest, workspace_id, publisher, slug, name, version, description, signed_json, added_at_ms",
    )
    .bind(digest)
    .bind(workspace_id)
    .bind(publisher)
    .bind(slug)
    .bind(name)
    .bind(version)
    .bind(description)
    .bind(signed_json)
    .bind(added_at_ms)
    .fetch_one(db)
    .await?)
}

pub async fn install_crew_package(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    digest: &str,
    project_id: &str,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO crew_package_installs (workspace_id, digest, project_id)
         VALUES ($1,$2,$3) ON CONFLICT DO NOTHING",
    )
    .bind(workspace_id)
    .bind(digest)
    .bind(project_id)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn list_crew_packages(db: impl PgExecutor<'_>, workspace_id: Uuid) -> Result<Vec<CrewPackageRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT digest, workspace_id, publisher, slug, name, version, description, signed_json, added_at_ms
         FROM crew_packages WHERE workspace_id = $1 ORDER BY added_at_ms DESC",
    )
    .bind(workspace_id)
    .fetch_all(db)
    .await?)
}

pub async fn erase_deleted(db: impl PgExecutor<'_>) -> Result<(), AppError> {
    sqlx::query("UPDATE memories SET content = '' WHERE deleted_at < now() - interval '30 days' AND content <> ''")
        .execute(db)
        .await?;
    Ok(())
}
