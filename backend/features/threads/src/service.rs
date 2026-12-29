use foundation_auth::{WorkspacePermission, require_workspace_permission};
use foundation_core::changes::{self, Change};
use foundation_core::{AppError, RequestContext, once, parse_id};
use foundation_proto::threads::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::repo::{self, ThreadRow};

pub const FEATURE: &str = "threads";
const PAGE: usize = 200;

pub struct Threads {
    db: PgPool,
}

fn to_proto(row: ThreadRow) -> Thread {
    Thread {
        id: row.id.to_string(),
        workspace_id: row.workspace_id.to_string(),
        agent_id: row.agent_id,
        title: row.title,
        is_main: row.is_main,
        parent_thread_id: row.parent_thread_id,
        version: row.version,
        updated_at_ms: row.updated_at_ms,
    }
}

async fn record(tx: &mut PgConnection, row: &ThreadRow) -> Result<(), AppError> {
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

async fn find_mine(tx: &mut PgConnection, me: Uuid, id: &str) -> Result<ThreadRow, AppError> {
    let row = repo::lock(&mut *tx, parse_id(id)?).await?;
    require_workspace_permission(tx, me, row.workspace_id, WorkspacePermission::WriteData).await?;
    Ok(row)
}

impl Threads {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }

    pub(crate) async fn erase_deleted(&self) -> Result<(), AppError> {
        repo::erase_deleted(&self.db).await
    }
}

impl ThreadsHandler for Threads {
    type Context = RequestContext;
    type Error = AppError;

    async fn create(&self, ctx: &RequestContext, request: CreateThread) -> Result<Thread, AppError> {
        let me = ctx.user()?.user_id;
        let id = parse_id(&request.id)?;
        let workspace_id = parse_id(&request.workspace_id)?;
        if request.agent_id.trim().is_empty() {
            return Err(AppError::invalid("agent_required", "agent_id"));
        }
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            if let Some(row) = repo::insert(
                &mut *tx,
                id,
                workspace_id,
                request.agent_id.trim(),
                request.title.trim(),
                request.is_main,
                request.parent_thread_id.as_deref(),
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

    async fn update(&self, ctx: &RequestContext, request: UpdateThread) -> Result<Thread, AppError> {
        let me = ctx.user()?.user_id;
        once(&self.db, ctx, async |tx| {
            let current = find_mine(tx, me, &request.id).await?;
            if current.deleted {
                return Err(AppError::Conflict("deleted"));
            }
            if current.version != request.base_version {
                return Err(AppError::Conflict("version_conflict"));
            }
            let row = repo::update(&mut *tx, current.id, request.title.as_deref().map(str::trim)).await?;
            record(tx, &row).await?;
            Ok(to_proto(row))
        })
        .await
    }

    async fn delete(&self, ctx: &RequestContext, request: DeleteThread) -> Result<DeletedThread, AppError> {
        let me = ctx.user()?.user_id;
        once(&self.db, ctx, async |tx| {
            let mut row = find_mine(tx, me, &request.id).await?;
            if !row.deleted {
                row = repo::set_deleted(&mut *tx, row.id, true).await?;
                record(tx, &row).await?;
            }
            Ok(DeletedThread {
                id: row.id.to_string(),
                version: row.version,
            })
        })
        .await
    }

    async fn restore(&self, ctx: &RequestContext, request: RestoreThread) -> Result<Thread, AppError> {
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

    async fn get(&self, ctx: &RequestContext, request: GetThreads) -> Result<ThreadList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        if request.ids.len() > PAGE {
            return Err(AppError::invalid("too_many", "ids"));
        }
        let ids: Vec<Uuid> = request.ids.iter().filter_map(|id| id.parse().ok()).collect();
        let rows = repo::get(&self.db, workspace_id, &ids).await?;
        Ok(ThreadList {
            items: rows.into_iter().map(to_proto).collect(),
            more: false,
        })
    }

    async fn list(&self, ctx: &RequestContext, request: ListThreads) -> Result<ThreadList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let after = request.after_id.as_deref().map(parse_id).transpose()?;
        let agent = request.agent_id.as_deref().filter(|s| !s.is_empty());
        let mut rows = repo::list(&self.db, workspace_id, agent, after, PAGE as i64 + 1).await?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        Ok(ThreadList {
            items: rows.into_iter().map(to_proto).collect(),
            more,
        })
    }
}
