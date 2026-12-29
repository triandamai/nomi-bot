use foundation_auth::{WorkspacePermission, require_workspace_permission};
use foundation_core::changes::{self, Change};
use foundation_core::{AppError, RequestContext, once, parse_id};
use foundation_proto::plugins::*;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::repo::{self, CrewPackageRow, CustomToolRow, McpServerRow, MemoryRow, ProviderRow, SkillRow};

pub const FEATURE: &str = "plugins";
const PAGE: usize = 200;

pub struct Plugins {
    db: PgPool,
}

fn memory_to_proto(r: MemoryRow) -> MemoryItem {
    MemoryItem {
        id: r.id.to_string(),
        workspace_id: r.workspace_id.to_string(),
        content: r.content,
        kind: r.kind,
        scope: r.scope,
        scope_id: r.scope_id,
        pinned: r.pinned,
        archived: r.archived,
        version: r.version,
        updated_at_ms: r.updated_at_ms,
    }
}

fn provider_to_proto(r: ProviderRow) -> ProviderAccount {
    ProviderAccount {
        id: r.id.to_string(),
        workspace_id: r.workspace_id.to_string(),
        label: r.label,
        kind: r.kind,
        base_url: r.base_url,
        default_model: r.default_model,
        credential_ref: r.credential_ref,
        enabled: r.enabled,
    }
}

fn mcp_to_proto(r: McpServerRow) -> McpServer {
    McpServer {
        id: r.id.to_string(),
        workspace_id: r.workspace_id.to_string(),
        name: r.name,
        transport: r.transport,
        url: r.url,
        command: r.command,
        args: r.args,
        enabled: r.enabled,
        discovered_tools: r.discovered_tools,
    }
}

fn tool_to_proto(r: CustomToolRow) -> CustomTool {
    CustomTool {
        id: r.id.to_string(),
        workspace_id: r.workspace_id.to_string(),
        name: r.name,
        manifest_json: r.manifest_json,
        enabled: r.enabled,
        updated_at_ms: r.updated_at_ms,
    }
}

fn skill_to_proto(r: SkillRow) -> Skill {
    Skill {
        id: r.id.to_string(),
        workspace_id: r.workspace_id.to_string(),
        slug: r.slug,
        agent_id: r.agent_id,
        source_root: r.source_root,
        skill_md: r.skill_md,
        sha256: r.sha256,
        enabled: r.enabled,
        updated_at_ms: r.updated_at_ms,
    }
}

fn package_to_proto(r: CrewPackageRow) -> CrewPackage {
    CrewPackage {
        digest: r.digest,
        workspace_id: r.workspace_id.to_string(),
        publisher: r.publisher,
        slug: r.slug,
        name: r.name,
        version: r.version,
        description: r.description,
        signed_json: r.signed_json,
        added_at_ms: r.added_at_ms,
    }
}

fn sha256_hex(input: &str) -> String {
    hex::encode(Sha256::digest(input.as_bytes()))
}

impl Plugins {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }

    pub(crate) async fn erase_deleted(&self) -> Result<(), AppError> {
        repo::erase_deleted(&self.db).await
    }
}

impl PluginsHandler for Plugins {
    type Context = RequestContext;
    type Error = AppError;

    async fn get(&self, ctx: &RequestContext, request: GetMemories) -> Result<MemoryList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let ids: Vec<Uuid> = request.ids.iter().filter_map(|id| id.parse().ok()).collect();
        let rows = repo::get_memories(&self.db, workspace_id, &ids).await?;
        Ok(MemoryList {
            items: rows.into_iter().map(memory_to_proto).collect(),
            more: false,
        })
    }

    async fn list(&self, ctx: &RequestContext, request: ListMemories) -> Result<MemoryList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let after = request.after_id.as_deref().map(parse_id).transpose()?;
        let search = request.search.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let scope_id = request.scope_id.as_deref().filter(|s| !s.is_empty());
        let mut rows = repo::list_memories(&self.db, workspace_id, search, scope_id, after, PAGE as i64 + 1).await?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        Ok(MemoryList {
            items: rows.into_iter().map(memory_to_proto).collect(),
            more,
        })
    }

    async fn upsert_memory(&self, ctx: &RequestContext, request: UpsertMemoryRequest) -> Result<MemoryItem, AppError> {
        let me = ctx.user()?.user_id;
        let id = parse_id(&request.id)?;
        let workspace_id = parse_id(&request.workspace_id)?;
        if request.content.trim().is_empty() {
            return Err(AppError::invalid("content_required", "content"));
        }
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let row = repo::upsert_memory(
                &mut *tx,
                id,
                workspace_id,
                request.content.trim(),
                if request.kind.is_empty() { "fact" } else { &request.kind },
                if request.scope.is_empty() {
                    "workspace"
                } else {
                    &request.scope
                },
                request.scope_id.as_deref(),
                request.pinned,
            )
            .await?;
            changes::record(
                tx,
                Change {
                    workspace_id: row.workspace_id,
                    feature: FEATURE,
                    entity_id: row.id,
                    version: row.version,
                    deleted: row.deleted,
                },
            )
            .await?;
            Ok(memory_to_proto(row))
        })
        .await
    }

    async fn delete_memory(&self, ctx: &RequestContext, request: DeleteById) -> Result<PluginsDone, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let id = parse_id(&request.id)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            if let Some(row) = repo::delete_memory(&mut *tx, workspace_id, id).await? {
                changes::record(
                    tx,
                    Change {
                        workspace_id: row.workspace_id,
                        feature: FEATURE,
                        entity_id: row.id,
                        version: row.version,
                        deleted: true,
                    },
                )
                .await?;
            }
            Ok(PluginsDone {})
        })
        .await
    }

    async fn upsert_provider(
        &self,
        ctx: &RequestContext,
        request: ProviderAccount,
    ) -> Result<ProviderAccount, AppError> {
        let me = ctx.user()?.user_id;
        let id = parse_id(&request.id)?;
        let workspace_id = parse_id(&request.workspace_id)?;
        if request.label.trim().is_empty() {
            return Err(AppError::invalid("label_required", "label"));
        }
        // Raw API keys must never be sent to the server.
        if request
            .credential_ref
            .as_deref()
            .is_some_and(nomibot_core::contains_probable_secret)
            || nomibot_core::contains_probable_secret(&request.base_url)
        {
            return Err(AppError::invalid("secret_not_allowed", "credential_ref"));
        }
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let row = repo::upsert_provider(
                &mut *tx,
                id,
                workspace_id,
                request.label.trim(),
                request.kind.trim(),
                request.base_url.trim(),
                request.default_model.trim(),
                request.credential_ref.as_deref(),
                request.enabled,
            )
            .await?;
            Ok(provider_to_proto(row))
        })
        .await
    }

    async fn delete_provider(&self, ctx: &RequestContext, request: DeleteById) -> Result<PluginsDone, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let id = parse_id(&request.id)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            repo::delete_by_table(&mut *tx, "provider_accounts", workspace_id, id).await?;
            Ok(PluginsDone {})
        })
        .await
    }

    async fn list_providers(&self, ctx: &RequestContext, request: WorkspaceQuery) -> Result<ProviderList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let rows = repo::list_providers(&self.db, workspace_id).await?;
        Ok(ProviderList {
            items: rows.into_iter().map(provider_to_proto).collect(),
        })
    }

    async fn upsert_mcp_server(&self, ctx: &RequestContext, request: McpServer) -> Result<McpServer, AppError> {
        let me = ctx.user()?.user_id;
        let id = parse_id(&request.id)?;
        let workspace_id = parse_id(&request.workspace_id)?;
        if request.name.trim().is_empty() {
            return Err(AppError::invalid("name_required", "name"));
        }
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let row = repo::upsert_mcp_server(
                &mut *tx,
                id,
                workspace_id,
                request.name.trim(),
                request.transport.trim(),
                request.url.as_deref(),
                request.command.as_deref(),
                &request.args,
                request.enabled,
                request.discovered_tools,
            )
            .await?;
            Ok(mcp_to_proto(row))
        })
        .await
    }

    async fn delete_mcp_server(&self, ctx: &RequestContext, request: DeleteById) -> Result<PluginsDone, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let id = parse_id(&request.id)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            repo::delete_by_table(&mut *tx, "mcp_servers", workspace_id, id).await?;
            Ok(PluginsDone {})
        })
        .await
    }

    async fn list_mcp_servers(&self, ctx: &RequestContext, request: WorkspaceQuery) -> Result<McpServerList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let rows = repo::list_mcp_servers(&self.db, workspace_id).await?;
        Ok(McpServerList {
            items: rows.into_iter().map(mcp_to_proto).collect(),
        })
    }

    async fn upsert_custom_tool(&self, ctx: &RequestContext, request: CustomTool) -> Result<CustomTool, AppError> {
        let me = ctx.user()?.user_id;
        let id = parse_id(&request.id)?;
        let workspace_id = parse_id(&request.workspace_id)?;
        if request.name.trim().is_empty() {
            return Err(AppError::invalid("name_required", "name"));
        }
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let row = repo::upsert_custom_tool(
                &mut *tx,
                id,
                workspace_id,
                request.name.trim(),
                &request.manifest_json,
                request.enabled,
            )
            .await?;
            Ok(tool_to_proto(row))
        })
        .await
    }

    async fn delete_custom_tool(&self, ctx: &RequestContext, request: DeleteById) -> Result<PluginsDone, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let id = parse_id(&request.id)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            repo::delete_by_table(&mut *tx, "custom_tools", workspace_id, id).await?;
            Ok(PluginsDone {})
        })
        .await
    }

    async fn list_custom_tools(
        &self,
        ctx: &RequestContext,
        request: WorkspaceQuery,
    ) -> Result<CustomToolList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let rows = repo::list_custom_tools(&self.db, workspace_id).await?;
        Ok(CustomToolList {
            items: rows.into_iter().map(tool_to_proto).collect(),
        })
    }

    async fn install_skill(&self, ctx: &RequestContext, request: Skill) -> Result<Skill, AppError> {
        let me = ctx.user()?.user_id;
        let id = parse_id(&request.id)?;
        let workspace_id = parse_id(&request.workspace_id)?;
        if !nomibot_core::is_valid_slug(&request.slug) {
            return Err(AppError::invalid("invalid_slug", "slug"));
        }
        let hash = sha256_hex(&request.skill_md);
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let row = repo::upsert_skill(
                &mut *tx,
                id,
                workspace_id,
                &request.slug,
                request.agent_id.as_deref(),
                if request.source_root.is_empty() {
                    "workspace"
                } else {
                    &request.source_root
                },
                &request.skill_md,
                &hash,
                request.enabled,
            )
            .await?;
            Ok(skill_to_proto(row))
        })
        .await
    }

    async fn toggle_skill(&self, ctx: &RequestContext, request: ToggleSkillRequest) -> Result<Skill, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let row = repo::toggle_skill(
                &mut *tx,
                workspace_id,
                &request.slug,
                request.agent_id.as_deref(),
                request.enabled,
            )
            .await?;
            Ok(skill_to_proto(row))
        })
        .await
    }

    async fn delete_skill(&self, ctx: &RequestContext, request: DeleteById) -> Result<PluginsDone, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let id = parse_id(&request.id)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            repo::delete_by_table(&mut *tx, "skills", workspace_id, id).await?;
            Ok(PluginsDone {})
        })
        .await
    }

    async fn list_skills(&self, ctx: &RequestContext, request: WorkspaceQuery) -> Result<SkillList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let rows = repo::list_skills(&self.db, workspace_id).await?;
        Ok(SkillList {
            items: rows.into_iter().map(skill_to_proto).collect(),
        })
    }

    async fn import_crew_package(
        &self,
        ctx: &RequestContext,
        request: ImportCrewPackageRequest,
    ) -> Result<CrewPackage, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let parsed: serde_json::Value = serde_json::from_str(&request.signed_json)
            .map_err(|_| AppError::invalid("invalid_package", "signed_json"))?;
        let digest = sha256_hex(&request.signed_json);
        let publisher = parsed["publisher"].as_str().unwrap_or("unknown").to_string();
        let slug = parsed["slug"].as_str().unwrap_or("crew").to_string();
        let name = parsed["name"].as_str().unwrap_or(&slug).to_string();
        let version = parsed["version"].as_str().unwrap_or("0.1.0").to_string();
        let description = parsed["description"].as_str().unwrap_or("").to_string();
        let now_ms = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis() as i64);
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let row = repo::upsert_crew_package(
                &mut *tx,
                workspace_id,
                &digest,
                &publisher,
                &slug,
                &name,
                &version,
                &description,
                &request.signed_json,
                now_ms,
            )
            .await?;
            Ok(package_to_proto(row))
        })
        .await
    }

    async fn install_crew_package(
        &self,
        ctx: &RequestContext,
        request: InstallCrewPackageRequest,
    ) -> Result<PluginsDone, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            repo::install_crew_package(&mut *tx, workspace_id, &request.digest, &request.project_id).await?;
            Ok(PluginsDone {})
        })
        .await
    }

    async fn list_crew_packages(
        &self,
        ctx: &RequestContext,
        request: WorkspaceQuery,
    ) -> Result<CrewPackageList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let rows = repo::list_crew_packages(&self.db, workspace_id).await?;
        Ok(CrewPackageList {
            items: rows.into_iter().map(package_to_proto).collect(),
        })
    }
}
