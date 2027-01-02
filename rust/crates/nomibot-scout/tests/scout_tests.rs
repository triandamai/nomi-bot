use async_trait::async_trait;
use nomibot_core::*;
use nomibot_scout::*;
use nomibot_storage::Storage;
use serde_json::json;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

struct FakeClock {
    ms: AtomicU64,
    hour: u8,
}

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        self.ms.load(Ordering::SeqCst)
    }
    fn local_hour(&self) -> u8 {
        self.hour
    }
}

struct MockAgentPort {
    calls: AtomicUsize,
    alerts: Mutex<Vec<String>>,
    reply: String,
}

#[async_trait]
impl ScoutAgentPort for MockAgentPort {
    async fn run_prompt(&self, _agent_id: &str, _prompt: &str, _quiet: bool) -> Result<String, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.reply.clone())
    }
    fn emit_alert(&self, _item_id: &str, title: &str, _agent_id: &str) {
        self.alerts.lock().unwrap().push(title.to_owned());
    }
}

#[test]
fn followup_watcher_debounces_respects_acks_and_alert_window() {
    let storage = Storage::open_in_memory().unwrap();
    let clock = Arc::new(FakeClock { ms: AtomicU64::new(100_000), hour: 10 });
    let watcher = FollowUpWatcher::new(storage.clone(), clock.clone()).with_debounce_ms(60_000);
    let port = MockAgentPort { calls: AtomicUsize::new(0), alerts: Mutex::new(vec![]), reply: "ok".into() };

    // Short ack skipped
    watcher.observe_user_message("a1", "t1", "ok");
    // Real deadline captured
    watcher.observe_user_message("a1", "t1", "Remember the launch deadline is due Friday");

    // Before debounce: nothing flushed
    assert!(watcher.flush_ready(Some(&port)).unwrap().is_empty());

    // After debounce: flushed + alert emitted inside window
    clock.ms.store(170_000, Ordering::SeqCst);
    let created = watcher.flush_ready(Some(&port)).unwrap();
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].topic, FollowUpTopic::Deadlines);
    assert_eq!(port.alerts.lock().unwrap().len(), 1);

    let done = watcher.act(&created[0].id, FollowUpAction::Complete).unwrap();
    assert_eq!(done.status, FollowUpStatus::Completed);
}

#[tokio::test]
async fn routine_check_script_prevents_llm_calls_when_unchanged() {
    let storage = Storage::open_in_memory().unwrap();
    let clock = FakeClock { ms: AtomicU64::new(500), hour: 12 };
    let port = MockAgentPort { calls: AtomicUsize::new(0), alerts: Mutex::new(vec![]), reply: "Reported!".into() };

    let routine_skip = RoutineSpec {
        id: "r1".into(),
        agent_id: "a1".into(),
        name: "Check PR".into(),
        prompt: "Summarize failure".into(),
        trigger_kind: RoutineTriggerKind::Interval,
        schedule: "1h".into(),
        check_script: Some("exit 1".into()),
        quiet_run: true,
        enabled: true,
        flow_targets: vec![],
        last_run_at_ms: None,
        last_status: None,
    };
    let res = run_routine(&storage, &clock, &port, &routine_skip, None).await.unwrap();
    assert_eq!(res.status, "skipped_by_check");
    assert_eq!(port.calls.load(Ordering::SeqCst), 0);

    let routine_go = RoutineSpec {
        id: "r2".into(),
        check_script: Some("echo 'PR #42 failing'".into()),
        flow_targets: vec!["a2".into()],
        ..routine_skip
    };
    let res2 = run_routine(&storage, &clock, &port, &routine_go, None).await.unwrap();
    assert_eq!(res2.status, "completed");
    assert_eq!(port.calls.load(Ordering::SeqCst), 2); // primary + flow target
}

#[tokio::test]
async fn workflow_runner_branches_on_condition_and_pauses_at_approval() {
    let storage = Storage::open_in_memory().unwrap();
    let clock = FakeClock { ms: AtomicU64::new(1_000), hour: 12 };
    let port = MockAgentPort { calls: AtomicUsize::new(0), alerts: Mutex::new(vec![]), reply: "DEPLOY_READY".into() };

    let graph = WorkflowGraph {
        id: "wf1".into(),
        name: "Ship".into(),
        description: "".into(),
        revision: 1,
        nodes: vec![
            WorkflowNode { id: "t".into(), label: "Start".into(), kind: WorkflowNodeKind::Trigger, agent_id: None, prompt: None, condition_expr: None, config: json!({}), x: 0.0, y: 0.0 },
            WorkflowNode { id: "a".into(), label: "Build".into(), kind: WorkflowNodeKind::Agent, agent_id: Some("a1".into()), prompt: Some("check".into()), condition_expr: None, config: json!({}), x: 1.0, y: 0.0 },
            WorkflowNode { id: "c".into(), label: "Ready?".into(), kind: WorkflowNodeKind::Condition, agent_id: None, prompt: None, condition_expr: Some("deploy_ready".into()), config: json!({}), x: 2.0, y: 0.0 },
            WorkflowNode { id: "ap".into(), label: "Approve".into(), kind: WorkflowNodeKind::Approval, agent_id: None, prompt: None, condition_expr: None, config: json!({}), x: 3.0, y: 0.0 },
        ],
        edges: vec![
            WorkflowEdge { id: "e1".into(), from_node: "t".into(), to_node: "a".into(), branch: None },
            WorkflowEdge { id: "e2".into(), from_node: "a".into(), to_node: "c".into(), branch: None },
            WorkflowEdge { id: "e3".into(), from_node: "c".into(), to_node: "ap".into(), branch: Some("yes".into()) },
        ],
        max_loop_iterations: 3,
        schedule: None,
    };

    let run = run_workflow(&storage, &clock, &port, &graph, json!({})).await.unwrap();
    assert_eq!(run.status, "awaiting_approval");
    assert_eq!(run.current_node.as_deref(), Some("ap"));
}

/// Looks at the run while a step is being done, and stops it there when asked to.
struct WatchingPort {
    storage: Storage,
    stop: bool,
    seen: Mutex<Vec<(String, Option<String>)>>,
}

#[async_trait]
impl ScoutAgentPort for WatchingPort {
    async fn run_prompt(&self, _: &str, _: &str, _: bool) -> Result<String, String> {
        let run = self.storage.last_workflow_runs().unwrap().remove(0);
        let seen = (run.status, run.current_node);
        self.seen.lock().unwrap().push(seen);
        if self.stop {
            assert!(self.storage.stop_workflow_run(&run.id, 5).unwrap());
        }
        Ok("done".into())
    }
    fn emit_alert(&self, _: &str, _: &str, _: &str) {}
}

fn two_steps() -> WorkflowGraph {
    let step = |id: &str| WorkflowNode {
        id: id.into(),
        label: id.into(),
        kind: WorkflowNodeKind::Agent,
        agent_id: Some("a1".into()),
        prompt: Some(id.into()),
        condition_expr: None,
        config: json!({}),
        x: 0.0,
        y: 0.0,
    };
    WorkflowGraph {
        id: "wf".into(),
        name: "Two steps".into(),
        description: String::new(),
        revision: 1,
        nodes: vec![step("read"), step("write")],
        edges: vec![WorkflowEdge {
            id: "e".into(),
            from_node: "read".into(),
            to_node: "write".into(),
            branch: None,
        }],
        max_loop_iterations: 1,
        schedule: None,
    }
}

async fn watch(stop: bool) -> (WatchingPort, WorkflowRunView) {
    let storage = Storage::open_in_memory().unwrap();
    let clock = FakeClock { ms: AtomicU64::new(1_000), hour: 12 };
    let port = WatchingPort { storage: storage.clone(), stop, seen: Mutex::new(vec![]) };
    let run = run_workflow(&storage, &clock, &port, &two_steps(), json!({})).await.unwrap();
    (port, run)
}

#[tokio::test]
async fn a_workflow_run_shows_which_step_is_being_done() {
    let (port, run) = watch(false).await;
    let running = |node: &str| ("running".to_owned(), Some(node.to_owned()));
    assert_eq!(*port.seen.lock().unwrap(), [running("read"), running("write")]);
    assert_eq!(run.status, "completed");
    assert_eq!(port.storage.last_workflow_runs().unwrap(), [run]);
}

#[tokio::test]
async fn a_stopped_workflow_does_no_more_steps_and_stays_stopped() {
    let (port, run) = watch(true).await;
    assert_eq!(port.seen.lock().unwrap().len(), 1);
    assert_eq!(run.status, "stopped");
    assert_eq!(run.finished_at_ms, Some(5));
    assert_eq!(port.storage.last_workflow_runs().unwrap(), [run]);
}
