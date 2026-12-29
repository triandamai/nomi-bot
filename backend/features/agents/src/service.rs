use foundation_auth::{WorkspacePermission, require_workspace_permission};
use foundation_core::changes::{self, Change};
use foundation_core::{AppError, RequestContext, once, parse_id};
use foundation_proto::agents::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::repo::{self, AgentRow, NewAgent};

pub const FEATURE: &str = "agents";
const PAGE: usize = 200;
const MAX_NAME: usize = 120;
const MAX_PURPOSE: usize = 2_000;

pub struct Agents {
    db: PgPool,
}

fn to_proto(row: AgentRow) -> Agent {
    Agent {
        id: row.id.to_string(),
        workspace_id: row.workspace_id.to_string(),
        name: row.name,
        title: row.title,
        avatar_seed: row.avatar_seed,
        accent_color: row.accent_color,
        system_soul: row.system_soul,
        runtime_kind: row.runtime_kind,
        acp_flavor: row.acp_flavor,
        provider_id: row.provider_id,
        model_id: row.model_id,
        permission_level: row.permission_level,
        pinned: row.pinned,
        uses_memory: row.uses_memory,
        enabled_tools: row.enabled_tools,
        enabled_mcp_servers: row.enabled_mcp_servers,
        phase: row.phase,
        version: row.version,
        updated_at_ms: row.updated_at_ms,
    }
}

fn clean_name(input: &str) -> Result<&str, AppError> {
    let name = input.trim();
    match name.chars().count() {
        0 => Err(AppError::invalid("name_required", "name")),
        1..=MAX_NAME => Ok(name),
        _ => Err(AppError::invalid("name_too_long", "name")),
    }
}

async fn record(tx: &mut PgConnection, row: &AgentRow) -> Result<(), AppError> {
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
    .await
}

async fn find_mine(tx: &mut PgConnection, me: Uuid, id: &str) -> Result<AgentRow, AppError> {
    let row = repo::lock(&mut *tx, parse_id(id)?).await?;
    require_workspace_permission(tx, me, row.workspace_id, WorkspacePermission::WriteData).await?;
    Ok(row)
}

impl Agents {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }

    pub(crate) async fn erase_deleted(&self) -> Result<(), AppError> {
        repo::erase_deleted(&self.db).await
    }
}

impl AgentsHandler for Agents {
    type Context = RequestContext;
    type Error = AppError;

    async fn create(&self, ctx: &RequestContext, request: CreateAgent) -> Result<Agent, AppError> {
        let me = ctx.user()?.user_id;
        let id = parse_id(&request.id)?;
        let workspace_id = parse_id(&request.workspace_id)?;
        let name = clean_name(&request.name)?;
        let seed = request.avatar_seed.as_deref().unwrap_or(name);
        let accent = request.accent_color.as_deref().unwrap_or("#0D9488");
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            if let Some(row) = repo::insert(
                &mut *tx,
                NewAgent {
                    id,
                    workspace_id,
                    name,
                    title: request.title.trim(),
                    avatar_seed: seed,
                    accent_color: accent,
                    system_soul: &request.system_soul,
                    runtime_kind: if request.runtime_kind.is_empty() {
                        "native"
                    } else {
                        &request.runtime_kind
                    },
                    acp_flavor: request.acp_flavor.as_deref(),
                    provider_id: if request.provider_id.is_empty() {
                        "ollama"
                    } else {
                        &request.provider_id
                    },
                    model_id: &request.model_id,
                    permission_level: if request.permission_level.is_empty() {
                        "ask"
                    } else {
                        &request.permission_level
                    },
                    pinned: request.pinned,
                    uses_memory: request.uses_memory,
                    enabled_tools: &request.enabled_tools,
                    enabled_mcp_servers: &request.enabled_mcp_servers,
                },
            )
            .await?
            {
                record(tx, &row).await?;
                return Ok(to_proto(row));
            }
            match find_mine(tx, me, &request.id).await {
                Ok(row) if row.workspace_id != workspace_id => Err(AppError::Conflict("id_taken")),
                Ok(row) if row.deleted => Err(AppError::Conflict("deleted")),
                Ok(row) => Ok(to_proto(row)),
                Err(AppError::NotFound) => Err(AppError::Conflict("id_taken")),
                Err(err) => Err(err),
            }
        })
        .await
    }

    async fn create_from_purpose(
        &self,
        ctx: &RequestContext,
        request: CreateCrewFromPurpose,
    ) -> Result<Agent, AppError> {
        let me = ctx.user()?.user_id;
        let id = parse_id(&request.id)?;
        let workspace_id = parse_id(&request.workspace_id)?;
        let name = clean_name(&request.name)?;
        let purpose = request.purpose.trim();
        if purpose.is_empty() {
            return Err(AppError::invalid("purpose_required", "purpose"));
        }
        if purpose.chars().count() > MAX_PURPOSE {
            return Err(AppError::invalid("purpose_too_long", "purpose"));
        }
        let soul = format!("You are {name}. Your purpose: {purpose}");
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            if let Some(row) = repo::insert(
                &mut *tx,
                NewAgent {
                    id,
                    workspace_id,
                    name,
                    title: "Crew Member",
                    avatar_seed: name,
                    accent_color: "#0D9488",
                    system_soul: &soul,
                    runtime_kind: "native",
                    acp_flavor: None,
                    provider_id: "ollama",
                    model_id: "",
                    permission_level: "ask",
                    pinned: false,
                    uses_memory: true,
                    enabled_tools: &[],
                    enabled_mcp_servers: &[],
                },
            )
            .await?
            {
                record(tx, &row).await?;
                return Ok(to_proto(row));
            }
            match find_mine(tx, me, &request.id).await {
                Ok(row) if row.workspace_id != workspace_id => Err(AppError::Conflict("id_taken")),
                Ok(row) if row.deleted => Err(AppError::Conflict("deleted")),
                Ok(row) => Ok(to_proto(row)),
                Err(AppError::NotFound) => Err(AppError::Conflict("id_taken")),
                Err(err) => Err(err),
            }
        })
        .await
    }

    async fn update(&self, ctx: &RequestContext, request: UpdateAgent) -> Result<Agent, AppError> {
        let me = ctx.user()?.user_id;
        let name = request.name.as_deref().map(clean_name).transpose()?;
        once(&self.db, ctx, async |tx| {
            let current = find_mine(tx, me, &request.id).await?;
            if current.deleted {
                return Err(AppError::Conflict("deleted"));
            }
            if current.version != request.base_version {
                return Err(AppError::Conflict("version_conflict"));
            }
            let row = repo::update(
                &mut *tx,
                current.id,
                name,
                request.title.as_deref(),
                request.accent_color.as_deref(),
                request.system_soul.as_deref(),
                request.runtime_kind.as_deref(),
                request.acp_flavor.as_deref(),
                request.provider_id.as_deref(),
                request.model_id.as_deref(),
                request.permission_level.as_deref(),
                request.pinned,
                request.uses_memory,
                request.phase.as_deref(),
            )
            .await?;
            record(tx, &row).await?;
            Ok(to_proto(row))
        })
        .await
    }

    async fn delete(&self, ctx: &RequestContext, request: DeleteAgent) -> Result<DeletedAgent, AppError> {
        let me = ctx.user()?.user_id;
        once(&self.db, ctx, async |tx| {
            let mut row = find_mine(tx, me, &request.id).await?;
            if !row.deleted {
                row = repo::set_deleted(&mut *tx, row.id, true).await?;
                record(tx, &row).await?;
            }
            Ok(DeletedAgent {
                id: row.id.to_string(),
                version: row.version,
            })
        })
        .await
    }

    async fn restore(&self, ctx: &RequestContext, request: RestoreAgent) -> Result<Agent, AppError> {
        let me = ctx.user()?.user_id;
        once(&self.db, ctx, async |tx| {
            let mut row = find_mine(tx, me, &request.id).await?;
            if row.erased {
                return Err(AppError::Conflict("deleted"));
            }
            if row.deleted {
                row = repo::set_deleted(&mut *tx, row.id, false).await?;
                record(tx, &row).await?;
            }
            Ok(to_proto(row))
        })
        .await
    }

    async fn get(&self, ctx: &RequestContext, request: GetAgents) -> Result<AgentList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        if request.ids.len() > PAGE {
            return Err(AppError::invalid("too_many", "ids"));
        }
        let ids: Vec<Uuid> = request.ids.iter().filter_map(|id| id.parse().ok()).collect();
        let rows = repo::get(&self.db, workspace_id, &ids).await?;
        Ok(AgentList {
            items: rows.into_iter().map(to_proto).collect(),
            more: false,
        })
    }

    async fn list(&self, ctx: &RequestContext, request: ListAgents) -> Result<AgentList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let after = request.after_id.as_deref().map(parse_id).transpose()?;
        let search = request.search.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let mut rows = repo::list(&self.db, workspace_id, search, after, PAGE as i64 + 1).await?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        Ok(AgentList {
            items: rows.into_iter().map(to_proto).collect(),
            more,
        })
    }
}
