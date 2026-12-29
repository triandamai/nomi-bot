use foundation_auth::{WorkspacePermission, require_workspace_permission};
use foundation_core::changes::{self, Change};
use foundation_core::{AppError, RequestContext, once, parse_id};
use foundation_proto::approvals::*;
use sqlx::PgPool;
use uuid::Uuid;

use crate::repo::{self, ApprovalRow};

pub const FEATURE: &str = "approvals";
const PAGE: usize = 200;

pub struct Approvals {
    db: PgPool,
}

fn to_proto(row: ApprovalRow) -> ApprovalRequest {
    ApprovalRequest {
        id: row.id.to_string(),
        workspace_id: row.workspace_id.to_string(),
        agent_id: row.agent_id,
        conversation_id: row.conversation_id,
        thread_id: row.thread_id,
        tool_name: row.tool_name,
        summary: row.summary,
        target_path: row.target_path,
        status: row.status,
        decision: row.decision,
        version: row.version,
        updated_at_ms: row.updated_at_ms,
    }
}

impl Approvals {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }
}

impl ApprovalsHandler for Approvals {
    type Context = RequestContext;
    type Error = AppError;

    async fn resolve(
        &self,
        ctx: &RequestContext,
        request: ResolveApprovalRequest,
    ) -> Result<ApprovalRequest, AppError> {
        let me = ctx.user()?.user_id;
        let decision = request.decision.trim();
        let status = match decision {
            "allow_once" | "always_allow" | "approved" => "approved",
            "deny" | "rejected" => "rejected",
            _ => return Err(AppError::invalid("invalid_decision", "decision")),
        };
        once(&self.db, ctx, async |tx| {
            let current = repo::lock(&mut *tx, parse_id(&request.id)?).await?;
            require_workspace_permission(&mut *tx, me, current.workspace_id, WorkspacePermission::WriteData).await?;
            if current.deleted {
                return Err(AppError::Conflict("deleted"));
            }
            if current.version != request.base_version {
                return Err(AppError::Conflict("version_conflict"));
            }
            let row = repo::resolve(&mut *tx, current.id, status, decision).await?;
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
            Ok(to_proto(row))
        })
        .await
    }

    async fn get(&self, ctx: &RequestContext, request: GetApprovals) -> Result<ApprovalList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        if request.ids.len() > PAGE {
            return Err(AppError::invalid("too_many", "ids"));
        }
        let ids: Vec<Uuid> = request.ids.iter().filter_map(|id| id.parse().ok()).collect();
        let rows = repo::get(&self.db, workspace_id, &ids).await?;
        Ok(ApprovalList {
            items: rows.into_iter().map(to_proto).collect(),
            more: false,
        })
    }

    async fn list(&self, ctx: &RequestContext, request: ListApprovals) -> Result<ApprovalList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let after = request.after_id.as_deref().map(parse_id).transpose()?;
        let status = request.status.as_deref().filter(|s| !s.is_empty());
        let conversation = request.conversation_id.as_deref().filter(|s| !s.is_empty());
        let mut rows = repo::list(&self.db, workspace_id, status, conversation, after, PAGE as i64 + 1).await?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        Ok(ApprovalList {
            items: rows.into_iter().map(to_proto).collect(),
            more,
        })
    }
}
