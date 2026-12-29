use foundation_auth::{WorkspacePermission, require_workspace_permission};
use foundation_core::changes::{self, Change};
use foundation_core::{AppError, RequestContext, once, parse_id};
use foundation_proto::runtimes::*;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::repo::{self, JobRow, WorkerRow};

pub const FEATURE: &str = "runtimes";
const DEFAULT_LEASE_MS: i64 = 60_000;
const MAX_LEASE_MS: i64 = 300_000;

pub struct Runtimes {
    db: PgPool,
}

#[derive(Serialize, Deserialize)]
struct StoredCapability {
    flavor: String,
    available: bool,
    signed_in: bool,
    version: Option<String>,
    models: Vec<String>,
}

fn encode_caps(caps: &[CliCapability]) -> String {
    let stored: Vec<StoredCapability> = caps
        .iter()
        .map(|c| StoredCapability {
            flavor: c.flavor.clone(),
            available: c.available,
            signed_in: c.signed_in,
            version: c.version.clone(),
            models: c.models.clone(),
        })
        .collect();
    serde_json::to_string(&stored).unwrap_or_else(|_| "[]".into())
}

fn decode_caps(raw: &str) -> Vec<CliCapability> {
    let stored: Vec<StoredCapability> = serde_json::from_str(raw).unwrap_or_default();
    stored
        .into_iter()
        .map(|c| CliCapability {
            flavor: c.flavor,
            available: c.available,
            signed_in: c.signed_in,
            version: c.version,
            models: c.models,
        })
        .collect()
}

fn worker_to_proto(r: WorkerRow) -> WorkerNode {
    WorkerNode {
        id: r.id.to_string(),
        workspace_id: r.workspace_id.to_string(),
        device_id: r.device_id,
        name: r.name,
        platform: r.platform,
        status: r.status,
        capabilities: decode_caps(&r.capabilities_json),
        last_seen_at_ms: r.last_seen_at_ms,
        version: r.version,
        updated_at_ms: r.updated_at_ms,
    }
}

fn job_to_proto(r: JobRow) -> ExecutionJob {
    ExecutionJob {
        id: r.id.to_string(),
        workspace_id: r.workspace_id.to_string(),
        kind: r.kind,
        target_id: r.target_id,
        agent_id: r.agent_id,
        prompt: r.prompt,
        payload_json: r.payload_json,
        status: r.status,
        lease_owner: r.lease_owner,
        lease_generation: r.lease_generation,
        lease_expires_at_ms: r.lease_expires_at_ms,
        draft_text: r.draft_text,
        thinking_text: r.thinking_text,
        error_message: r.error_message,
        created_at_ms: r.created_at_ms,
        updated_at_ms: r.updated_at_ms,
    }
}

impl Runtimes {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }
}

impl RuntimesHandler for Runtimes {
    type Context = RequestContext;
    type Error = AppError;

    async fn register_worker(
        &self,
        ctx: &RequestContext,
        request: RegisterWorkerRequest,
    ) -> Result<WorkerNode, AppError> {
        let me = ctx.user()?.user_id;
        let id = parse_id(&request.id)?;
        let workspace_id = parse_id(&request.workspace_id)?;
        if request.name.trim().is_empty() {
            return Err(AppError::invalid("name_required", "name"));
        }
        let caps = encode_caps(&request.capabilities);
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let row = repo::upsert_worker(
                &mut *tx,
                id,
                workspace_id,
                request.device_id.trim(),
                request.name.trim(),
                request.platform.trim(),
                &caps,
            )
            .await?;
            changes::record(
                tx,
                Change {
                    workspace_id: row.workspace_id,
                    feature: FEATURE,
                    entity_id: row.id,
                    version: row.version,
                    deleted: false,
                },
            )
            .await?;
            Ok(worker_to_proto(row))
        })
        .await
    }

    async fn heartbeat_worker(
        &self,
        ctx: &RequestContext,
        request: HeartbeatWorkerRequest,
    ) -> Result<WorkerNode, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let worker_id = parse_id(&request.worker_id)?;
        let status = if request.status.trim().is_empty() {
            "online"
        } else {
            request.status.trim()
        };
        let caps = encode_caps(&request.capabilities);
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let row = repo::heartbeat_worker(&mut *tx, workspace_id, worker_id, status, &caps).await?;
            changes::record(
                tx,
                Change {
                    workspace_id: row.workspace_id,
                    feature: FEATURE,
                    entity_id: row.id,
                    version: row.version,
                    deleted: false,
                },
            )
            .await?;
            Ok(worker_to_proto(row))
        })
        .await
    }

    async fn list_workers(&self, ctx: &RequestContext, request: ListWorkersRequest) -> Result<WorkerList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let rows = repo::list_workers(&self.db, workspace_id).await?;
        Ok(WorkerList {
            items: rows.into_iter().map(worker_to_proto).collect(),
        })
    }

    async fn claim_job(&self, ctx: &RequestContext, request: ClaimJobRequest) -> Result<ClaimJobResponse, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let lease_ms = if request.lease_ms <= 0 {
            DEFAULT_LEASE_MS
        } else {
            request.lease_ms.min(MAX_LEASE_MS)
        };
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let job = repo::claim_next_job(&mut *tx, workspace_id, request.worker_id.trim(), lease_ms).await?;
            if let Some(ref j) = job {
                changes::record(
                    tx,
                    Change {
                        workspace_id,
                        feature: FEATURE,
                        entity_id: j.id,
                        version: j.lease_generation,
                        deleted: false,
                    },
                )
                .await?;
            }
            Ok(ClaimJobResponse {
                job: job.map(job_to_proto),
            })
        })
        .await
    }

    async fn report_job_progress(
        &self,
        ctx: &RequestContext,
        request: ReportJobProgressRequest,
    ) -> Result<ExecutionJob, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let job_id = parse_id(&request.job_id)?;
        once(&self.db, ctx, async |tx| {
            let current = repo::lock_job(&mut *tx, job_id).await?;
            require_workspace_permission(&mut *tx, me, current.workspace_id, WorkspacePermission::WriteData).await?;
            if current.workspace_id != workspace_id {
                return Err(AppError::NotFound);
            }
            if current.lease_generation != request.lease_generation
                || current.lease_owner.as_deref() != Some(request.worker_id.trim())
            {
                return Err(AppError::Conflict("stale_lease"));
            }
            let status = if let Some(prompt) = request.approval_request {
                let approval_id = parse_id(&prompt.id)?;
                repo::insert_approval(
                    &mut *tx,
                    approval_id,
                    workspace_id,
                    &prompt.agent_id,
                    &prompt.conversation_id,
                    &prompt.thread_id,
                    &prompt.tool_name,
                    &prompt.summary,
                    prompt.target_path.as_deref(),
                )
                .await?;
                changes::record(
                    tx,
                    Change {
                        workspace_id,
                        feature: "approvals",
                        entity_id: approval_id,
                        version: 1,
                        deleted: false,
                    },
                )
                .await?;
                "awaiting_approval"
            } else {
                "running"
            };
            let row = repo::report_progress(
                &mut *tx,
                current.id,
                request.draft_text.as_deref(),
                request.thinking_text.as_deref(),
                status,
            )
            .await?;
            changes::record(
                tx,
                Change {
                    workspace_id,
                    feature: FEATURE,
                    entity_id: row.id,
                    version: row.lease_generation,
                    deleted: false,
                },
            )
            .await?;
            Ok(job_to_proto(row))
        })
        .await
    }

    async fn complete_job(&self, ctx: &RequestContext, request: CompleteJobRequest) -> Result<ExecutionJob, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let job_id = parse_id(&request.job_id)?;
        once(&self.db, ctx, async |tx| {
            let current = repo::lock_job(&mut *tx, job_id).await?;
            require_workspace_permission(&mut *tx, me, current.workspace_id, WorkspacePermission::WriteData).await?;
            if current.workspace_id != workspace_id {
                return Err(AppError::NotFound);
            }
            if current.lease_generation != request.lease_generation
                || current.lease_owner.as_deref() != Some(request.worker_id.trim())
            {
                return Err(AppError::Conflict("stale_lease"));
            }
            let status = if request.succeeded { "succeeded" } else { "failed" };
            let row = repo::complete_job(&mut *tx, current.id, status, request.error_message.as_deref()).await?;

            if row.kind == "chat_turn" && request.succeeded {
                let payload: serde_json::Value = serde_json::from_str(&row.payload_json).unwrap_or_default();
                let conv = payload["conversation_id"].as_str().unwrap_or(&row.target_id);
                let thread = payload["thread_id"].as_str().unwrap_or("main");
                let text = request.reply_text.as_deref().unwrap_or("");
                let blocks = request.blocks_json.as_deref().unwrap_or("[]");
                let msg_id = Uuid::now_v7();
                repo::insert_assistant_message(
                    &mut *tx,
                    msg_id,
                    workspace_id,
                    conv,
                    thread,
                    "Assistant",
                    row.agent_id.as_deref(),
                    text,
                    blocks,
                    &request.produced_file_ids,
                )
                .await?;
                changes::record(
                    tx,
                    Change {
                        workspace_id,
                        feature: "messages",
                        entity_id: msg_id,
                        version: 1,
                        deleted: false,
                    },
                )
                .await?;
            } else if row.kind == "task_attempt"
                && let Ok(task_id) = Uuid::parse_str(&row.target_id)
                && let Some(ver) = repo::update_task_status(&mut *tx, workspace_id, task_id, status).await?
            {
                changes::record(
                    tx,
                    Change {
                        workspace_id,
                        feature: "tasks",
                        entity_id: task_id,
                        version: ver,
                        deleted: false,
                    },
                )
                .await?;
            }

            changes::record(
                tx,
                Change {
                    workspace_id,
                    feature: FEATURE,
                    entity_id: row.id,
                    version: row.lease_generation + 1,
                    deleted: false,
                },
            )
            .await?;
            Ok(job_to_proto(row))
        })
        .await
    }

    async fn cancel_job(&self, ctx: &RequestContext, request: CancelJobRequest) -> Result<ExecutionJob, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let job_id = parse_id(&request.job_id)?;
        once(&self.db, ctx, async |tx| {
            let current = repo::lock_job(&mut *tx, job_id).await?;
            require_workspace_permission(&mut *tx, me, current.workspace_id, WorkspacePermission::WriteData).await?;
            if current.workspace_id != workspace_id {
                return Err(AppError::NotFound);
            }
            let row = repo::complete_job(&mut *tx, current.id, "cancelled", None).await?;
            changes::record(
                tx,
                Change {
                    workspace_id,
                    feature: FEATURE,
                    entity_id: row.id,
                    version: row.lease_generation + 1,
                    deleted: false,
                },
            )
            .await?;
            Ok(job_to_proto(row))
        })
        .await
    }

    async fn list_jobs(&self, ctx: &RequestContext, request: ListJobsRequest) -> Result<JobList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let status = request.status.as_deref().filter(|s| !s.is_empty());
        let target = request.target_id.as_deref().filter(|s| !s.is_empty());
        let rows = repo::list_jobs(&self.db, workspace_id, status, target).await?;
        Ok(JobList {
            items: rows.into_iter().map(job_to_proto).collect(),
        })
    }
}
