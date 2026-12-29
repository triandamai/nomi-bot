use foundation_auth::{WorkspacePermission, require_workspace_permission};
use foundation_core::changes::{self, Change};
use foundation_core::{AppError, RequestContext, once, parse_id};
use foundation_proto::deliverables::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::repo::{self, DeliverableRow};

pub const FEATURE: &str = "deliverables";
const PAGE: usize = 200;

pub struct Deliverables {
    db: PgPool,
}

fn to_proto(row: DeliverableRow) -> Deliverable {
    Deliverable {
        id: row.id.to_string(),
        workspace_id: row.workspace_id.to_string(),
        project_id: row.project_id,
        task_id: row.task_id,
        owner_id: row.owner_id,
        owner_kind: row.owner_kind,
        title: row.title,
        kind: row.kind,
        current_version: row.current_version,
        file_id: row.file_id,
        approval_status: row.approval_status,
        version: row.version,
        updated_at_ms: row.updated_at_ms,
    }
}

async fn record(tx: &mut PgConnection, row: &DeliverableRow) -> Result<(), AppError> {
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

async fn find_mine(tx: &mut PgConnection, me: Uuid, id: &str) -> Result<DeliverableRow, AppError> {
    let row = repo::lock(&mut *tx, parse_id(id)?).await?;
    require_workspace_permission(tx, me, row.workspace_id, WorkspacePermission::WriteData).await?;
    Ok(row)
}

impl Deliverables {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }

    pub(crate) async fn erase_deleted(&self) -> Result<(), AppError> {
        repo::erase_deleted(&self.db).await
    }
}

impl DeliverablesHandler for Deliverables {
    type Context = RequestContext;
    type Error = AppError;

    async fn create(&self, ctx: &RequestContext, request: CreateDeliverable) -> Result<Deliverable, AppError> {
        let me = ctx.user()?.user_id;
        let id = parse_id(&request.id)?;
        let workspace_id = parse_id(&request.workspace_id)?;
        let title = request.title.trim();
        if title.is_empty() {
            return Err(AppError::invalid("title_required", "title"));
        }
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            if let Some(row) = repo::insert(
                &mut *tx,
                id,
                workspace_id,
                request.project_id.trim(),
                request.task_id.as_deref(),
                if request.owner_id.is_empty() {
                    "studio"
                } else {
                    request.owner_id.trim()
                },
                if request.owner_kind.is_empty() {
                    "agent"
                } else {
                    request.owner_kind.trim()
                },
                title,
                if request.kind.is_empty() {
                    "document"
                } else {
                    request.kind.trim()
                },
                request.file_id.as_deref(),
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

    async fn update(&self, ctx: &RequestContext, request: UpdateDeliverable) -> Result<Deliverable, AppError> {
        let me = ctx.user()?.user_id;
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
                request.title.as_deref().map(str::trim),
                request.file_id.as_deref(),
                request.approval_status.as_deref(),
            )
            .await?;
            record(tx, &row).await?;
            Ok(to_proto(row))
        })
        .await
    }

    async fn delete(&self, ctx: &RequestContext, request: DeleteDeliverable) -> Result<DeletedDeliverable, AppError> {
        let me = ctx.user()?.user_id;
        once(&self.db, ctx, async |tx| {
            let mut row = find_mine(tx, me, &request.id).await?;
            if !row.deleted {
                row = repo::set_deleted(&mut *tx, row.id, true).await?;
                record(tx, &row).await?;
            }
            Ok(DeletedDeliverable {
                id: row.id.to_string(),
                version: row.version,
            })
        })
        .await
    }

    async fn restore(&self, ctx: &RequestContext, request: RestoreDeliverable) -> Result<Deliverable, AppError> {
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

    async fn request_approval(
        &self,
        ctx: &RequestContext,
        request: RequestApprovalRequest,
    ) -> Result<Deliverable, AppError> {
        let me = ctx.user()?.user_id;
        once(&self.db, ctx, async |tx| {
            let current = find_mine(tx, me, &request.id).await?;
            if current.deleted {
                return Err(AppError::Conflict("deleted"));
            }
            let row = repo::update(&mut *tx, current.id, None, None, Some("pending")).await?;
            record(tx, &row).await?;
            Ok(to_proto(row))
        })
        .await
    }

    async fn resolve_approval(
        &self,
        ctx: &RequestContext,
        request: ResolveDeliverableApproval,
    ) -> Result<Deliverable, AppError> {
        let me = ctx.user()?.user_id;
        let status = match request.decision.trim() {
            "approve" | "approved" => "approved",
            "reject" | "rejected" => "rejected",
            _ => return Err(AppError::invalid("invalid_decision", "decision")),
        };
        once(&self.db, ctx, async |tx| {
            let current = find_mine(tx, me, &request.id).await?;
            if current.deleted {
                return Err(AppError::Conflict("deleted"));
            }
            let row = repo::update(&mut *tx, current.id, None, None, Some(status)).await?;
            record(tx, &row).await?;
            Ok(to_proto(row))
        })
        .await
    }

    async fn start_studio_production(
        &self,
        ctx: &RequestContext,
        request: StartStudioProductionRequest,
    ) -> Result<Deliverable, AppError> {
        let me = ctx.user()?.user_id;
        let id = parse_id(&request.id)?;
        let workspace_id = parse_id(&request.workspace_id)?;
        let title = request.title.trim();
        if title.is_empty() {
            return Err(AppError::invalid("title_required", "title"));
        }
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let row = repo::insert(
                &mut *tx,
                id,
                workspace_id,
                request.project_id.trim(),
                None,
                "studio",
                "agent",
                title,
                if request.kind.is_empty() {
                    "document"
                } else {
                    request.kind.trim()
                },
                None,
            )
            .await?
            .ok_or(AppError::Conflict("id_taken"))?;
            let job_id = Uuid::now_v7();
            let payload = serde_json::json!({
                "deliverable_id": row.id.to_string(),
                "project_id": row.project_id,
                "kind": row.kind,
                "title": row.title,
            })
            .to_string();
            repo::enqueue_studio_job(
                &mut *tx,
                job_id,
                workspace_id,
                &row.id.to_string(),
                &request.brief,
                &payload,
            )
            .await?;
            changes::record(
                tx,
                Change {
                    workspace_id,
                    feature: "runtimes",
                    entity_id: job_id,
                    version: 1,
                    deleted: false,
                },
            )
            .await?;
            record(tx, &row).await?;
            Ok(to_proto(row))
        })
        .await
    }

    async fn get(&self, ctx: &RequestContext, request: GetDeliverables) -> Result<DeliverableList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        if request.ids.len() > PAGE {
            return Err(AppError::invalid("too_many", "ids"));
        }
        let ids: Vec<Uuid> = request.ids.iter().filter_map(|id| id.parse().ok()).collect();
        let rows = repo::get(&self.db, workspace_id, &ids).await?;
        Ok(DeliverableList {
            items: rows.into_iter().map(to_proto).collect(),
            more: false,
        })
    }

    async fn list(&self, ctx: &RequestContext, request: ListDeliverables) -> Result<DeliverableList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let after = request.after_id.as_deref().map(parse_id).transpose()?;
        let project = request.project_id.as_deref().filter(|s| !s.is_empty());
        let mut rows = repo::list(&self.db, workspace_id, project, after, PAGE as i64 + 1).await?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        Ok(DeliverableList {
            items: rows.into_iter().map(to_proto).collect(),
            more,
        })
    }
}
