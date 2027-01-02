//! Runs due automations and routines, and keeps workers busy in the background.

use crate::NomiBotEngine;
use nomibot_core::*;
use nomibot_scout::{resume_workflow, run_routine, run_workflow, ScoutAgentPort, SystemClock};
use nomibot_storage::now_ms;
use std::sync::Arc;
use std::time::Duration;

const TICK: Duration = Duration::from_secs(15);
const IDLE: Duration = Duration::from_secs(1);
const LEASE_MS: u64 = 60_000;

impl NomiBotEngine {
    /// Starts whatever is due now and closes runs whose plans have finished.
    pub async fn run_due_automations(&self) -> Result<(), CoreError> {
        for event in self.storage.settle_automation_runs(now_ms())? {
            self.publish_event(event);
        }
        for automation in self.storage.list_automations(None)? {
            if let Err(error) = self.run_due_automation(&automation) {
                // One broken automation must not hold up the rest.
                tracing::warn!("automation skipped: {}", error.user_message());
            }
        }
        Ok(())
    }

    fn run_due_automation(&self, automation: &Automation) -> Result<(), CoreError> {
        let due = self.storage.due_triggers(automation, now_ms())?;
        for key in &due.keys {
            self.start_automation(automation, key)?;
        }
        if due.next_due_at_ms != automation.next_due_at_ms
            || due.event_cursor != automation.event_cursor
        {
            self.storage.advance_automation(&automation.id, &due)?;
        }
        Ok(())
    }

    /// Why a plan cannot run right now, for example a missing account.
    fn plan_blocker(&self, plan: &TaskPlanDraft) -> Option<String> {
        plan.steps
            .iter()
            .filter_map(|step| step.deliverable.as_ref())
            .find_map(|d| self.production_adapter(d.capability).err())
            .map(|error| error.user_message().to_owned())
    }

    pub(crate) fn start_automation(
        &self,
        automation: &Automation,
        trigger_key: &str,
    ) -> Result<Option<AutomationRun>, CoreError> {
        let blocker = self.plan_blocker(&automation.plan);
        let started = self.storage.start_automation_run(
            automation,
            trigger_key,
            blocker.as_deref(),
            now_ms(),
        )?;
        Ok(started.map(|(run, events)| {
            for event in events {
                self.publish_event(event);
            }
            run
        }))
    }

    pub(crate) fn resolve_automation_run(
        &self,
        run_id: &str,
        approve: bool,
    ) -> Result<(), CoreError> {
        if approve {
            let automation = self.storage.automation_for_run(run_id)?;
            if let Some(reason) = self.plan_blocker(&automation.plan) {
                return Err(CoreError::validation(Some("run_id"), reason));
            }
        }
        for event in self
            .storage
            .resolve_automation_run(run_id, approve, now_ms())?
        {
            self.publish_event(event);
        }
        Ok(())
    }

    /// Runs every interval routine whose time has come. Returns how many ran.
    pub async fn run_due_routines(&self) -> Result<usize, CoreError> {
        let mut ran = 0;
        for routine in self.storage.list_routines()? {
            let Some(interval) = parse_routine_interval_ms(&routine.schedule) else {
                continue;
            };
            if !routine.enabled || routine.trigger_kind != RoutineTriggerKind::Interval {
                continue;
            }
            let now = now_ms();
            let is_new = routine.last_run_at_ms.is_none();
            if routine
                .last_run_at_ms
                .is_some_and(|last| last + interval > now)
                || !self.storage.claim_due_routine(&routine, now)?
                || is_new
            {
                // A new routine waits one full interval before its first run.
                continue;
            }
            let run = run_routine(&self.storage, &SystemClock, self, &routine, None).await?;
            self.emit_event(DomainEvent::RoutineRunFinished {
                run_id: run.id,
                routine_id: routine.id,
                status: run.status,
            });
            ran += 1;
        }
        Ok(ran)
    }

    /// Starts every workflow whose time has come. They run side by side, so none waits for another.
    pub fn start_due_workflows(
        self: &Arc<Self>,
        now_ms: u64,
    ) -> Result<Vec<tokio::task::JoinHandle<()>>, CoreError> {
        let due = self.storage.claim_due_workflows(now_ms)?;
        let start = |id: String| {
            let engine = self.clone();
            tokio::spawn(async move {
                // One that is still going, or waits for a person, skips this turn.
                let run = engine.run_saved_workflow(&id, serde_json::json!({}));
                if let Err(error) = run.await {
                    tracing::warn!("workflow skipped: {}", error.user_message());
                }
            })
        };
        Ok(due.into_iter().map(start).collect())
    }

    /// Runs a workflow to its end. Returns the run and the number of its last event.
    pub(crate) async fn run_saved_workflow(
        &self,
        workflow_id: &str,
        input: serde_json::Value,
    ) -> Result<(String, u64), CoreError> {
        let workflows = self.storage.list_workflows()?;
        let graph = workflows.iter().find(|w| w.id == workflow_id).ok_or_else(|| {
            CoreError::not_found("workflow", workflow_id, "Workflow not found.")
        })?;
        let run = run_workflow(&self.storage, &SystemClock, self, graph, input).await?;
        let seq = self.emit_event(DomainEvent::WorkflowRunUpdated {
            run_id: run.id.clone(),
            workflow_id: run.workflow_id,
            status: run.status,
        });
        Ok((run.id, seq))
    }

    /// Ends a running workflow, together with the step that is being done.
    pub(crate) fn stop_workflow_run(&self, run_id: &str) -> Result<(), CoreError> {
        if !self.storage.stop_workflow_run(run_id, now_ms())? {
            return Err(CoreError::conflict("This workflow is not running.", None));
        }
        let Some(run) = self.storage.get_workflow_run(run_id)? else {
            return Ok(());
        };
        let graphs = self.storage.list_workflows()?;
        let step = graphs
            .iter()
            .filter(|graph| graph.id == run.workflow_id)
            .flat_map(|graph| &graph.nodes)
            .find(|node| Some(&node.id) == run.current_node.as_ref());
        if let Some(agent_id) = step.and_then(|node| node.agent_id.as_deref()) {
            self.cancel_agent_turn(agent_id);
        }
        self.workflow_changed(&run);
        Ok(())
    }

    pub(crate) async fn resolve_workflow_run(
        &self,
        run_id: &str,
        approve: bool,
    ) -> Result<(), CoreError> {
        let run = self.storage.get_workflow_run(run_id)?.ok_or_else(|| {
            CoreError::not_found("workflow run", run_id, "Workflow run not found.")
        })?;
        let graph = self
            .storage
            .list_workflows()?
            .into_iter()
            .find(|graph| graph.id == run.workflow_id)
            .ok_or_else(|| {
                CoreError::not_found("workflow", &run.workflow_id, "Workflow not found.")
            })?;
        let waiting_here = graph.nodes.iter().any(|node| {
            node.kind == WorkflowNodeKind::Approval && Some(&node.id) == run.current_node.as_ref()
        });
        if approve && !waiting_here {
            return Err(CoreError::conflict(
                "This workflow changed while it was waiting. Run it again.",
                None,
            ));
        }
        if !self.storage.claim_workflow_approval(run_id)? {
            return Err(CoreError::conflict("This run was already decided.", None));
        }
        let run = resume_workflow(&self.storage, &SystemClock, self, &graph, run, approve).await?;
        self.emit_event(DomainEvent::WorkflowRunUpdated {
            run_id: run.id,
            workflow_id: run.workflow_id,
            status: run.status,
        });
        Ok(())
    }

    /// Runs queued work and schedules until the engine is dropped.
    /// Call once per app, from inside a Tokio runtime.
    pub fn start_background_work(self: &Arc<Self>, workers: usize) {
        for index in 0..workers {
            let engine = Arc::downgrade(self);
            let worker_id = format!("{}-{index}", uuid::Uuid::new_v4());
            tokio::spawn(async move {
                while let Some(engine) = engine.upgrade() {
                    let outcome = engine.run_next_execution(&worker_id, LEASE_MS).await;
                    drop(engine);
                    match outcome {
                        Ok(Some(_)) => {}
                        Ok(None) => tokio::time::sleep(IDLE).await,
                        Err(error) => {
                            tracing::warn!("task run stopped: {}", error.user_message());
                            tokio::time::sleep(IDLE).await;
                        }
                    }
                }
            });
        }
        let engine = Arc::downgrade(self);
        tokio::spawn(async move {
            while let Some(engine) = engine.upgrade() {
                if let Err(error) = engine.run_due_automations().await {
                    tracing::warn!("automations skipped: {}", error.user_message());
                }
                if let Err(error) = engine.start_due_workflows(now_ms()) {
                    tracing::warn!("workflows skipped: {}", error.user_message());
                }
                if let Err(error) = engine.watcher.flush_ready(Some(engine.as_ref())) {
                    tracing::warn!("follow-ups skipped: {}", error.user_message());
                }
                drop(engine);
                tokio::time::sleep(TICK).await;
            }
        });
        // Routines wait for an agent, so they must not hold up automations.
        let engine = Arc::downgrade(self);
        tokio::spawn(async move {
            while let Some(engine) = engine.upgrade() {
                if let Err(error) = engine.run_due_routines().await {
                    tracing::warn!("routines skipped: {}", error.user_message());
                }
                drop(engine);
                tokio::time::sleep(TICK).await;
            }
        });
    }
}
