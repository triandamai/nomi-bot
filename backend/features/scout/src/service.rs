use foundation_auth::{WorkspacePermission, require_workspace_permission};
use foundation_core::changes::{self, Change};
use foundation_core::{AppError, RequestContext, once, parse_id};
use foundation_proto::scout::*;
use sqlx::PgPool;
use uuid::Uuid;

use crate::repo::{self, AutomationRow, FollowUpRow, RoutineRow, WorkflowRow};

pub const FEATURE: &str = "scout";
const PAGE: usize = 200;

pub struct Scout {
    db: PgPool,
}

fn follow_up_to_proto(r: FollowUpRow) -> FollowUp {
    FollowUp {
        id: r.id.to_string(),
        workspace_id: r.workspace_id.to_string(),
        agent_id: r.agent_id,
        thread_id: r.thread_id,
        topic: r.topic,
        title: r.title,
        detail: r.detail,
        draft_reply: r.draft_reply,
        status: r.status,
        pinned: r.pinned,
        due_at_ms: r.due_at_ms,
        snoozed_until_ms: r.snoozed_until_ms,
        version: r.version,
        updated_at_ms: r.updated_at_ms,
    }
}

fn routine_to_proto(r: RoutineRow) -> Routine {
    Routine {
        id: r.id.to_string(),
        workspace_id: r.workspace_id.to_string(),
        agent_id: r.agent_id,
        name: r.name,
        prompt: r.prompt,
        trigger_kind: r.trigger_kind,
        schedule: r.schedule,
        check_script: r.check_script,
        quiet_run: r.quiet_run,
        enabled: r.enabled,
        last_run_at_ms: r.last_run_at_ms,
        last_status: r.last_status,
    }
}

fn workflow_to_proto(r: WorkflowRow) -> Workflow {
    Workflow {
        id: r.id.to_string(),
        workspace_id: r.workspace_id.to_string(),
        name: r.name,
        description: r.description,
        revision: r.revision,
        graph_json: r.graph_json,
        updated_at_ms: r.updated_at_ms,
    }
}

fn automation_to_proto(r: AutomationRow) -> Automation {
    Automation {
        id: r.id.to_string(),
        workspace_id: r.workspace_id.to_string(),
        project_id: r.project_id,
        name: r.name,
        enabled: r.enabled,
        trigger_json: r.trigger_json,
        plan_json: r.plan_json,
        require_approval: r.require_approval,
        max_active_runs: r.max_active_runs,
        max_runs_per_day: r.max_runs_per_day,
    }
}

impl Scout {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }
}

impl ScoutHandler for Scout {
    type Context = RequestContext;
    type Error = AppError;

    async fn get(&self, ctx: &RequestContext, request: GetFollowUps) -> Result<FollowUpList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let ids: Vec<Uuid> = request.ids.iter().filter_map(|id| id.parse().ok()).collect();
        let rows = repo::get_follow_ups(&self.db, workspace_id, &ids).await?;
        Ok(FollowUpList {
            items: rows.into_iter().map(follow_up_to_proto).collect(),
            more: false,
        })
    }

    async fn list(&self, ctx: &RequestContext, request: ListFollowUps) -> Result<FollowUpList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let after = request.after_id.as_deref().map(parse_id).transpose()?;
        let status = request.status.as_deref().filter(|s| !s.is_empty());
        let mut rows = repo::list_follow_ups(&self.db, workspace_id, status, after, PAGE as i64 + 1).await?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        Ok(FollowUpList {
            items: rows.into_iter().map(follow_up_to_proto).collect(),
            more,
        })
    }

    async fn act_on_follow_up(
        &self,
        ctx: &RequestContext,
        request: ActOnFollowUpRequest,
    ) -> Result<FollowUp, AppError> {
        let me = ctx.user()?.user_id;
        let (status, pinned) = match request.action.trim() {
            "done" => (Some("done"), None),
            "dismiss" => (Some("dismissed"), None),
            "snooze" => (Some("snoozed"), None),
            "reopen" => (Some("open"), None),
            "pin" => (None, Some(true)),
            "unpin" => (None, Some(false)),
            _ => return Err(AppError::invalid("invalid_action", "action")),
        };
        once(&self.db, ctx, async |tx| {
            let current = repo::lock_follow_up(&mut *tx, parse_id(&request.id)?).await?;
            require_workspace_permission(&mut *tx, me, current.workspace_id, WorkspacePermission::WriteData).await?;
            let row = repo::act_follow_up(&mut *tx, current.id, status, pinned, request.snooze_until_ms).await?;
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
            Ok(follow_up_to_proto(row))
        })
        .await
    }

    async fn upsert_routine(&self, ctx: &RequestContext, request: UpsertRoutineRequest) -> Result<Routine, AppError> {
        let me = ctx.user()?.user_id;
        let routine = request
            .routine
            .ok_or_else(|| AppError::invalid("routine_required", "routine"))?;
        let id = parse_id(&routine.id)?;
        let workspace_id = parse_id(&routine.workspace_id)?;
        if routine.name.trim().is_empty() {
            return Err(AppError::invalid("name_required", "name"));
        }
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let row = repo::upsert_routine(
                &mut *tx,
                id,
                workspace_id,
                routine.agent_id.trim(),
                routine.name.trim(),
                &routine.prompt,
                &routine.trigger_kind,
                &routine.schedule,
                routine.check_script.as_deref(),
                routine.quiet_run,
                routine.enabled,
            )
            .await?;
            Ok(routine_to_proto(row))
        })
        .await
    }

    async fn delete_routine(&self, ctx: &RequestContext, request: DeleteRoutineRequest) -> Result<ScoutDone, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let id = parse_id(&request.id)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            repo::delete_routine(&mut *tx, workspace_id, id).await?;
            Ok(ScoutDone {})
        })
        .await
    }

    async fn run_routine_now(
        &self,
        ctx: &RequestContext,
        request: RunRoutineNowRequest,
    ) -> Result<RunStarted, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let job_id = Uuid::now_v7();
            let payload = serde_json::json!({
                "routine_id": request.id,
                "payload": request.payload,
            })
            .to_string();
            repo::enqueue_job(&mut *tx, job_id, workspace_id, "routine_run", &request.id, &payload).await?;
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
            Ok(RunStarted {
                job_id: job_id.to_string(),
            })
        })
        .await
    }

    async fn list_routines(&self, ctx: &RequestContext, request: ListRoutinesRequest) -> Result<RoutineList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let rows = repo::list_routines(&self.db, workspace_id).await?;
        Ok(RoutineList {
            items: rows.into_iter().map(routine_to_proto).collect(),
        })
    }

    async fn save_workflow(&self, ctx: &RequestContext, request: SaveWorkflowRequest) -> Result<Workflow, AppError> {
        let me = ctx.user()?.user_id;
        let wf = request
            .workflow
            .ok_or_else(|| AppError::invalid("workflow_required", "workflow"))?;
        let id = parse_id(&wf.id)?;
        let workspace_id = parse_id(&wf.workspace_id)?;
        if wf.name.trim().is_empty() {
            return Err(AppError::invalid("name_required", "name"));
        }
        if let Ok(graph) = serde_json::from_str::<nomibot_core::WorkflowGraph>(&wf.graph_json) {
            nomibot_core::validate_workflow_graph(&graph)
                .map_err(|_| AppError::invalid("invalid_workflow_graph", "graph_json"))?;
        }
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let row = repo::upsert_workflow(
                &mut *tx,
                id,
                workspace_id,
                wf.name.trim(),
                wf.description.trim(),
                &wf.graph_json,
            )
            .await?;
            Ok(workflow_to_proto(row))
        })
        .await
    }

    async fn delete_workflow(
        &self,
        ctx: &RequestContext,
        request: DeleteWorkflowRequest,
    ) -> Result<ScoutDone, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let id = parse_id(&request.id)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            repo::delete_workflow(&mut *tx, workspace_id, id).await?;
            Ok(ScoutDone {})
        })
        .await
    }

    async fn run_workflow(&self, ctx: &RequestContext, request: RunWorkflowRequest) -> Result<RunStarted, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let job_id = Uuid::now_v7();
            let payload = serde_json::json!({
                "workflow_id": request.id,
                "input_json": request.input_json,
            })
            .to_string();
            repo::enqueue_job(&mut *tx, job_id, workspace_id, "workflow_run", &request.id, &payload).await?;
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
            Ok(RunStarted {
                job_id: job_id.to_string(),
            })
        })
        .await
    }

    async fn list_workflows(
        &self,
        ctx: &RequestContext,
        request: ListWorkflowsRequest,
    ) -> Result<WorkflowList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let rows = repo::list_workflows(&self.db, workspace_id).await?;
        Ok(WorkflowList {
            items: rows.into_iter().map(workflow_to_proto).collect(),
        })
    }

    async fn save_automation(
        &self,
        ctx: &RequestContext,
        request: SaveAutomationRequest,
    ) -> Result<Automation, AppError> {
        let me = ctx.user()?.user_id;
        let a = request
            .automation
            .ok_or_else(|| AppError::invalid("automation_required", "automation"))?;
        let id = parse_id(&a.id)?;
        let workspace_id = parse_id(&a.workspace_id)?;
        if a.name.trim().is_empty() {
            return Err(AppError::invalid("name_required", "name"));
        }
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let row = repo::upsert_automation(
                &mut *tx,
                id,
                workspace_id,
                a.project_id.trim(),
                a.name.trim(),
                a.enabled,
                &a.trigger_json,
                &a.plan_json,
                a.require_approval,
                a.max_active_runs.max(1),
                a.max_runs_per_day.max(1),
            )
            .await?;
            Ok(automation_to_proto(row))
        })
        .await
    }

    async fn delete_automation(
        &self,
        ctx: &RequestContext,
        request: DeleteAutomationRequest,
    ) -> Result<ScoutDone, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        let id = parse_id(&request.id)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            repo::delete_automation(&mut *tx, workspace_id, id).await?;
            Ok(ScoutDone {})
        })
        .await
    }

    async fn run_automation_now(
        &self,
        ctx: &RequestContext,
        request: RunAutomationNowRequest,
    ) -> Result<RunStarted, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let job_id = Uuid::now_v7();
            let payload = serde_json::json!({ "automation_id": request.id }).to_string();
            repo::enqueue_job(&mut *tx, job_id, workspace_id, "automation_run", &request.id, &payload).await?;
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
            Ok(RunStarted {
                job_id: job_id.to_string(),
            })
        })
        .await
    }

    async fn list_automations(
        &self,
        ctx: &RequestContext,
        request: ListAutomationsRequest,
    ) -> Result<AutomationList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let project = request.project_id.as_deref().filter(|s| !s.is_empty());
        let rows = repo::list_automations(&self.db, workspace_id, project).await?;
        Ok(AutomationList {
            items: rows.into_iter().map(automation_to_proto).collect(),
        })
    }

    async fn get_config(&self, ctx: &RequestContext, request: GetScoutConfig) -> Result<ScoutConfig, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_workspace_permission(&self.db, me, workspace_id, WorkspacePermission::ReadData).await?;
        let cfg = repo::get_config(&self.db, workspace_id).await?;
        Ok(match cfg {
            Some(c) => ScoutConfig {
                workspace_id: c.workspace_id.to_string(),
                enabled: c.enabled,
                daily_budget: c.daily_budget,
                quiet_start_hour: c.quiet_start_hour,
                quiet_end_hour: c.quiet_end_hour,
            },
            None => ScoutConfig {
                workspace_id: workspace_id.to_string(),
                enabled: true,
                daily_budget: 20,
                quiet_start_hour: 22,
                quiet_end_hour: 8,
            },
        })
    }

    async fn update_config(&self, ctx: &RequestContext, request: ScoutConfig) -> Result<ScoutConfig, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        once(&self.db, ctx, async |tx| {
            require_workspace_permission(&mut *tx, me, workspace_id, WorkspacePermission::WriteData).await?;
            let c = repo::upsert_config(
                &mut *tx,
                workspace_id,
                request.enabled,
                request.daily_budget.max(1),
                request.quiet_start_hour.clamp(0, 23),
                request.quiet_end_hour.clamp(0, 23),
            )
            .await?;
            Ok(ScoutConfig {
                workspace_id: c.workspace_id.to_string(),
                enabled: c.enabled,
                daily_budget: c.daily_budget,
                quiet_start_hour: c.quiet_start_hour,
                quiet_end_hour: c.quiet_end_hour,
            })
        })
        .await
    }
}
