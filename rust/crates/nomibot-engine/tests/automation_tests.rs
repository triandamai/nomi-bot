mod common;

use async_trait::async_trait;
use common::Harness;
use nomibot_core::*;
use nomibot_llm::{FakeLlmProvider, LlmContentBlock, LlmResponse, StopReason};
use nomibot_plugins::{ProductionAdapter, ProductionOutput, ProductionRequest};
use std::sync::Arc;

fn plan() -> TaskPlanDraft {
    TaskPlanDraft {
        title: "Weekly report".into(),
        description: String::new(),
        steps: vec![TaskPlanStep {
            key: "write".into(),
            title: "Write it".into(),
            description: String::new(),
            priority: TaskPriority::Normal,
            assignee: Some(TaskAssignee {
                participant_id: "atlas".into(),
                participant_kind: ParticipantKind::Agent,
            }),
            depends_on: vec![],
            deliverable: None,
        }],
    }
}

fn draft(h: &Harness, trigger: AutomationTrigger) -> AutomationDraft {
    AutomationDraft {
        id: None,
        project_id: h.project_id.clone(),
        name: "Report".into(),
        enabled: true,
        trigger,
        plan: plan(),
        require_approval: false,
        max_active_runs: 1,
        max_runs_per_day: 10,
    }
}

async fn save(h: &Harness, automation: AutomationDraft) -> String {
    h.create(Command::SaveAutomation { automation }).await
}

const HOURLY: AutomationTrigger = AutomationTrigger::Interval { every_minutes: 60 };

fn sql(h: &Harness, statement: &str) {
    h.engine
        .storage
        .with_conn(|conn| {
            conn.execute_batch(statement).unwrap();
            Ok(())
        })
        .unwrap();
}

/// Moves every schedule into the past, as if the app had been closed for years.
fn make_due(h: &Harness) {
    sql(h, "UPDATE automations SET next_due_at_ms = 1000");
}

async fn runs(h: &Harness) -> Vec<AutomationRun> {
    h.engine.run_due_automations().await.unwrap();
    let SnapshotData::ProjectAutomations(snapshot) = h
        .engine
        .query_snapshot(SnapshotQuery::ProjectAutomations {
            project_id: h.project_id.clone(),
        })
        .unwrap()
        .data
    else {
        panic!("wrong snapshot")
    };
    snapshot.runs
}

#[tokio::test]
async fn invalid_automations_are_refused() {
    let h = Harness::new(&[]).await;
    let mut no_limit = draft(&h, HOURLY);
    no_limit.max_active_runs = 0;
    let mut empty = draft(&h, HOURLY);
    empty.plan.steps.clear();
    for automation in [
        draft(&h, AutomationTrigger::Interval { every_minutes: 1 }),
        draft(&h, AutomationTrigger::Daily { utc_minute: 1440 }),
        no_limit,
        empty,
    ] {
        assert!(matches!(
            h.run(Command::SaveAutomation { automation }).await,
            Err(CoreError::Validation { .. })
        ));
    }
}

#[tokio::test]
async fn missed_schedules_catch_up_once_even_across_a_restart() {
    let h = Harness::on_disk(&[]).await;
    save(&h, draft(&h, HOURLY)).await;
    assert!(runs(&h).await.is_empty(), "not due yet");
    make_due(&h);
    let h = h.restart(&["done", "unused"]);
    assert_eq!(runs(&h).await.len(), 1);
    assert_eq!(
        runs(&h).await.len(),
        1,
        "one catch-up, not one per missed hour"
    );
    h.drain().await;
    assert_eq!(runs(&h).await[0].status, AutomationRunStatus::Succeeded);
}

#[tokio::test]
async fn the_same_trigger_never_starts_two_runs() {
    let h = Harness::new(&["done"]).await;
    let mut automation = draft(&h, HOURLY);
    automation.max_active_runs = 5;
    save(&h, automation).await;
    make_due(&h);
    assert_eq!(runs(&h).await.len(), 1);
    // The process stopped before the next due time was saved.
    make_due(&h);
    assert_eq!(runs(&h).await.len(), 1);
}

#[tokio::test]
async fn limits_skip_runs_and_say_why() {
    let h = Harness::new(&["done", "done"]).await;
    let mut automation = draft(&h, AutomationTrigger::Manual);
    automation.max_runs_per_day = 2;
    let id = save(&h, automation).await;
    let start = || {
        h.run(Command::RunAutomationNow {
            automation_id: id.clone(),
        })
    };
    start().await.unwrap();
    start().await.unwrap();
    let list = runs(&h).await;
    assert_eq!(list.len(), 2);
    let skipped = list
        .iter()
        .find(|r| r.status == AutomationRunStatus::Skipped)
        .expect("a second run waits its turn");
    assert!(skipped.note.is_some());
    h.drain().await;
    runs(&h).await;
    start().await.unwrap();
    h.drain().await;
    runs(&h).await;
    start().await.unwrap();
    let list = runs(&h).await;
    assert_eq!(
        list.iter()
            .filter(|r| r.status == AutomationRunStatus::Succeeded)
            .count(),
        2,
        "the daily limit counts only runs that started"
    );
    assert_eq!(list.len(), 4);
}

#[tokio::test]
async fn runs_wait_for_approval_and_resume_after_a_restart() {
    let h = Harness::on_disk(&[]).await;
    let mut automation = draft(&h, HOURLY);
    automation.require_approval = true;
    save(&h, automation).await;
    make_due(&h);
    let waiting = runs(&h).await.remove(0);
    assert_eq!(waiting.status, AutomationRunStatus::AwaitingApproval);
    assert!(h.tasks(&h.project_id).is_empty());

    let h = h.restart(&["done"]);
    let approve = Command::ResolveAutomationRun {
        run_id: waiting.id.clone(),
        approve: true,
    };
    h.run(approve.clone()).await.unwrap();
    assert!(h.run(approve).await.is_err(), "a run is approved once");
    h.drain().await;
    assert_eq!(runs(&h).await[0].status, AutomationRunStatus::Succeeded);
}

#[tokio::test]
async fn a_declined_run_never_starts() {
    let h = Harness::new(&[]).await;
    let mut automation = draft(&h, HOURLY);
    automation.require_approval = true;
    save(&h, automation).await;
    make_due(&h);
    let waiting = runs(&h).await.remove(0);
    h.run(Command::ResolveAutomationRun {
        run_id: waiting.id,
        approve: false,
    })
    .await
    .unwrap();
    assert_eq!(runs(&h).await[0].status, AutomationRunStatus::Cancelled);
    assert!(h.tasks(&h.project_id).is_empty());
}

#[tokio::test]
async fn cancelling_the_plan_cancels_the_run() {
    let h = Harness::new(&[]).await;
    save(&h, draft(&h, HOURLY)).await;
    make_due(&h);
    let run = runs(&h).await.remove(0);
    h.run(Command::SetTaskStatus {
        task_id: run.plan_task_id.unwrap(),
        status: TaskStatus::Cancelled,
    })
    .await
    .unwrap();
    assert_eq!(runs(&h).await[0].status, AutomationRunStatus::Cancelled);
    assert_eq!(h.drain().await, 0);
}

struct BusyAdapter;

#[async_trait]
impl ProductionAdapter for BusyAdapter {
    fn capability(&self) -> CapabilityId {
        CapabilityId::DocumentCreate
    }
    fn unavailable_reason(&self) -> Option<String> {
        None
    }
    async fn produce(&self, _: ProductionRequest) -> Result<ProductionOutput, CoreError> {
        Err(CoreError::transport("Too busy.", true))
    }
}

#[tokio::test]
async fn a_run_fails_after_its_retries_run_out() {
    let h = Harness::new(&["a", "b", "c", "d", "e", "f", "g", "h"]).await;
    h.engine.production.register(Arc::new(BusyAdapter));
    let mut automation = draft(&h, HOURLY);
    automation.plan.steps[0].deliverable = Some(DeliverableSpec {
        kind: ArtifactKind::Document,
        capability: CapabilityId::DocumentCreate,
        title: "Report".into(),
        request_review: false,
        revises_step: None,
        revises_artifact_id: None,
    });
    save(&h, automation).await;
    make_due(&h);
    runs(&h).await;
    let mut attempts = 0;
    while h.drain().await > 0 {
        attempts += 1;
        assert!(attempts < 8, "retries must stop");
        sql(&h, "UPDATE task_execution_attempts SET available_at_ms = 1");
    }
    assert!(attempts > 1);
    assert_eq!(runs(&h).await[0].status, AutomationRunStatus::Failed);
}

#[tokio::test]
async fn finished_plans_trigger_other_automations_but_not_their_own() {
    let h = Harness::new(&["one", "two", "three", "four"]).await;
    save(
        &h,
        draft(
            &h,
            AutomationTrigger::Event {
                event: AutomationEvent::PlanSucceeded,
            },
        ),
    )
    .await;
    assert!(runs(&h).await.is_empty());
    h.create(Command::CreateTaskPlan {
        project_id: h.project_id.clone(),
        plan: plan(),
        start: true,
    })
    .await;
    h.drain().await;
    assert_eq!(runs(&h).await.len(), 1);
    h.drain().await;
    assert_eq!(
        runs(&h).await.len(),
        1,
        "its own result must not restart it"
    );
}

#[tokio::test]
async fn disabled_automations_do_nothing() {
    let h = Harness::new(&[]).await;
    let mut automation = draft(&h, HOURLY);
    automation.enabled = false;
    save(&h, automation).await;
    make_due(&h);
    assert!(runs(&h).await.is_empty());
}

#[tokio::test]
async fn interval_routines_run_when_due_and_only_once() {
    let h = Harness::new(&["checked"]).await;
    h.run(Command::UpsertRoutine {
        routine: RoutineSpec {
            id: "r1".into(),
            agent_id: "scout".into(),
            name: "Check".into(),
            prompt: "Check".into(),
            trigger_kind: RoutineTriggerKind::Interval,
            schedule: "1h".into(),
            check_script: None,
            quiet_run: true,
            enabled: true,
            flow_targets: vec![],
            last_run_at_ms: Some(1),
            last_status: None,
        },
    })
    .await
    .unwrap();
    assert_eq!(h.engine.run_due_routines().await.unwrap(), 1);
    assert_eq!(h.engine.run_due_routines().await.unwrap(), 0);
    assert_eq!(
        h.engine.storage.list_routine_runs(10).unwrap()[0].status,
        "completed"
    );
}

#[tokio::test]
async fn workflows_continue_after_approval() {
    let h = Harness::new(&["published"]).await;
    let node = |id: &str, kind| WorkflowNode {
        id: id.into(),
        kind,
        label: id.into(),
        agent_id: (kind == WorkflowNodeKind::Agent).then(|| "atlas".into()),
        prompt: None,
        condition_expr: None,
        config: serde_json::Value::Null,
        x: 0.0,
        y: 0.0,
    };
    let edge = |from: &str, to: &str| WorkflowEdge {
        id: format!("{from}-{to}"),
        from_node: from.into(),
        to_node: to.into(),
        branch: None,
    };
    let workflow_id = h
        .create(Command::SaveWorkflow {
            graph: WorkflowGraph {
                id: "w".into(),
                name: "Publish".into(),
                description: String::new(),
                revision: 1,
                nodes: vec![
                    node("start", WorkflowNodeKind::Trigger),
                    node("ok", WorkflowNodeKind::Approval),
                    node("publish", WorkflowNodeKind::Agent),
                ],
                edges: vec![edge("start", "ok"), edge("ok", "publish")],
                max_loop_iterations: 5,
                schedule: None,
            },
            expected_revision: None,
        })
        .await;
    let CommandResult::WorkflowStarted { run_id } = h
        .run(Command::RunWorkflow {
            workflow_id,
            input: serde_json::json!({}),
        })
        .await
        .unwrap()
    else {
        panic!()
    };
    let status = || {
        h.engine.storage.list_workflow_runs(5).unwrap()[0]
            .status
            .clone()
    };
    assert_eq!(status(), "awaiting_approval");
    let resolve = Command::ResolveWorkflowRun {
        run_id,
        approve: true,
    };
    h.run(resolve.clone()).await.unwrap();
    assert_eq!(status(), "completed");
    assert!(h.run(resolve).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn background_work_finishes_started_plans_without_help() {
    let h = Harness::new(&["done"]).await;
    let id = h
        .create(Command::CreateTaskPlan {
            project_id: h.project_id.clone(),
            plan: plan(),
            start: true,
        })
        .await;
    h.engine.start_background_work(1);
    for _ in 0..100 {
        if h.engine.storage.get_task(&id).unwrap().unwrap().status == TaskStatus::Succeeded {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("the plan never finished");
}

/// One step that Forge does.
async fn save_workflow(h: &Harness) -> String {
    let graph = WorkflowGraph {
        id: "w".into(),
        name: "Tidy up".into(),
        description: String::new(),
        revision: 1,
        nodes: vec![WorkflowNode {
            id: "tidy".into(),
            kind: WorkflowNodeKind::Agent,
            label: "Tidy".into(),
            agent_id: Some("forge".into()),
            prompt: Some("Tidy the folder".into()),
            condition_expr: None,
            config: serde_json::Value::Null,
            x: 0.0,
            y: 0.0,
        }],
        edges: vec![],
        max_loop_iterations: 1,
        schedule: None,
    };
    let expected_revision = None;
    h.create(Command::SaveWorkflow { graph, expected_revision }).await
}

fn run_it(workflow_id: &str) -> Command {
    Command::RunWorkflow {
        workflow_id: workflow_id.into(),
        input: serde_json::json!({}),
    }
}

fn last_run(h: &Harness) -> WorkflowRunView {
    h.engine.storage.last_workflow_runs().unwrap().remove(0)
}

fn still_running(workflow_id: &str) -> WorkflowRunView {
    WorkflowRunView {
        id: "r".into(),
        workflow_id: workflow_id.into(),
        status: "running".into(),
        current_node: Some("tidy".into()),
        output: None,
        started_at_ms: 1,
        finished_at_ms: None,
    }
}

#[tokio::test]
async fn a_workflow_step_that_needs_permission_is_not_counted_as_done() {
    let provider = FakeLlmProvider::new(vec![LlmResponse {
        content: vec![LlmContentBlock::ToolUse {
            id: "c1".into(),
            name: "run_command".into(),
            input: serde_json::json!({"command": "echo hi"}),
        }],
        stop_reason: StopReason::ToolUse,
        input_tokens: 1,
        output_tokens: 1,
    }]);
    let h = Harness::with_provider(Arc::new(provider)).await;
    let mut forge = h.engine.storage.get_agent("forge").unwrap().unwrap();
    forge.permission_level = PermissionLevel::Confined;
    h.engine.storage.upsert_agent(&forge).unwrap();
    let id = save_workflow(&h).await;
    h.run(run_it(&id)).await.unwrap();
    let run = last_run(&h);
    assert_eq!(run.status, "failed");
    let reason = run.output.unwrap()["error"].as_str().unwrap().to_owned();
    assert!(reason.contains("permission") && !reason.contains('{'), "{reason}");
}

#[tokio::test]
async fn a_running_workflow_is_not_started_twice_and_can_be_stopped() {
    let h = Harness::new(&["tidy"]).await;
    let id = save_workflow(&h).await;
    let run = still_running(&id);
    assert!(h.engine.storage.start_workflow_run(&run).unwrap());
    assert!(h.run(run_it(&id)).await.is_err());

    let stop = Command::StopWorkflowRun { run_id: run.id };
    h.run(stop.clone()).await.unwrap();
    assert_eq!(last_run(&h).status, "stopped");
    assert!(h.run(stop).await.is_err());

    // The next run is not stopped by the earlier one.
    h.run(run_it(&id)).await.unwrap();
    assert_eq!(last_run(&h).status, "completed");
}

#[tokio::test]
async fn a_workflow_cut_off_by_a_restart_can_be_run_again() {
    let h = Harness::on_disk(&[]).await;
    let id = save_workflow(&h).await;
    assert!(h.engine.storage.start_workflow_run(&still_running(&id)).unwrap());
    let h = h.restart(&["tidy"]);
    let run = last_run(&h);
    assert_eq!(run.status, "interrupted");
    assert!(run.finished_at_ms.is_some());
    h.run(run_it(&id)).await.unwrap();
    assert_eq!(last_run(&h).status, "completed");
}

#[tokio::test]
async fn a_scheduled_workflow_starts_by_itself() {
    let h = Harness::new(&["tidy"]).await;
    let id = save_workflow(&h).await;
    let mut graph = h.engine.storage.list_workflows().unwrap().remove(0);
    graph.schedule =
        Some(WorkflowSchedule { every: WorkflowEvery::Day, minute: 480, enabled: true });
    h.run(Command::SaveWorkflow { graph, expected_revision: None }).await.unwrap();

    let now = nomibot_storage::now_ms();
    assert!(h.engine.start_due_workflows(now).unwrap().is_empty());
    let tomorrow = now + 90_000_000;
    let started = h.engine.start_due_workflows(tomorrow).unwrap();
    assert_eq!(started.len(), 1);
    for run in started {
        run.await.unwrap();
    }
    assert_eq!((last_run(&h).workflow_id, last_run(&h).status.as_str()), (id, "completed"));
    assert!(h.engine.start_due_workflows(tomorrow).unwrap().is_empty());
}

#[tokio::test]
async fn the_background_clock_starts_scheduled_workflows() {
    let h = Harness::new(&["tidy"]).await;
    save_workflow(&h).await;
    let mut graph = h.engine.storage.list_workflows().unwrap().remove(0);
    graph.schedule =
        Some(WorkflowSchedule { every: WorkflowEvery::Month, minute: 480, enabled: true });
    h.run(Command::SaveWorkflow { graph, expected_revision: None }).await.unwrap();
    sql(&h, "UPDATE workflow_schedules SET next_due_at_ms = 1000");
    h.engine.start_background_work(1);
    for _ in 0..100 {
        if !h.engine.storage.last_workflow_runs().unwrap().is_empty() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("the workflow never started");
}
