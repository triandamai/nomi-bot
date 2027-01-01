use async_trait::async_trait;
use nomibot_core::*;
use nomibot_storage::Storage;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use tokio::process::Command;

pub trait Clock: Send + Sync {
    fn now_ms(&self) -> u64;
    fn local_hour(&self) -> u8;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        nomibot_storage::now_ms()
    }

    fn local_hour(&self) -> u8 {
        ((self.now_ms() / 3_600_000) % 24) as u8
    }
}

/// Callback port letting Scout trigger an agent turn without depending directly on `nomibot-agent`.
#[async_trait]
pub trait ScoutAgentPort: Send + Sync {
    async fn run_prompt(&self, agent_id: &str, prompt: &str, quiet: bool) -> Result<String, String>;
    fn emit_alert(&self, item_id: &str, title: &str, agent_id: &str);
    /// A workflow run moved on.
    fn workflow_changed(&self, _run: &WorkflowRunView) {}
}

#[derive(Default)]
struct PendingReview {
    agent_id: String,
    thread_id: String,
    messages: Vec<String>,
    last_message_at_ms: u64,
}

/// Proactive Follow-up Watcher:
/// - 60s debounce after completed direct chats
/// - Skips short acks via `should_retrieve_memories`
/// - Respects topic toggles, daily review cap, and alert window
/// - Parks items when an agent is hidden
pub struct FollowUpWatcher {
    storage: Storage,
    clock: Arc<dyn Clock>,
    pending: Mutex<HashMap<String, PendingReview>>,
    debounce_ms: u64,
}

impl FollowUpWatcher {
    pub fn new(storage: Storage, clock: Arc<dyn Clock>) -> Self {
        Self {
            storage,
            clock,
            pending: Mutex::new(HashMap::new()),
            debounce_ms: 60_000,
        }
    }

    pub fn with_debounce_ms(mut self, debounce_ms: u64) -> Self {
        self.debounce_ms = debounce_ms;
        self
    }

    pub fn observe_user_message(&self, agent_id: &str, thread_id: &str, text: &str) {
        if !should_retrieve_memories(text) {
            return;
        }
        let key = format!("{agent_id}:{thread_id}");
        if let Ok(mut guard) = self.pending.lock() {
            let entry = guard.entry(key).or_insert_with(|| PendingReview {
                agent_id: agent_id.to_owned(),
                thread_id: thread_id.to_owned(),
                messages: Vec::new(),
                last_message_at_ms: 0,
            });
            entry.messages.push(text.to_owned());
            entry.last_message_at_ms = self.clock.now_ms();
        }
    }

    /// Scans ready debounced reviews and extracts heuristic follow-ups (deadlines, replies, next steps, ideas).
    pub fn flush_ready(&self, port: Option<&dyn ScoutAgentPort>) -> Result<Vec<FollowUpItem>, CoreError> {
        let mut cfg = self.storage.load_scout_config()?;
        if !cfg.enabled {
            return Ok(Vec::new());
        }
        let now = self.clock.now_ms();
        let ready: Vec<PendingReview> = {
            let mut guard = self.pending.lock().map_err(|_| CoreError::lifecycle("Scout lock poisoned"))?;
            let due_keys: Vec<String> = guard
                .iter()
                .filter(|(_, p)| now.saturating_sub(p.last_message_at_ms) >= self.debounce_ms)
                .map(|(k, _)| k.clone())
                .collect();
            due_keys.into_iter().filter_map(|k| guard.remove(&k)).collect()
        };

        let mut created = Vec::new();
        for review in ready {
            if cfg.reviews_today >= cfg.daily_review_cap {
                break;
            }
            cfg.reviews_today += 1;
            for text in review.messages {
                if let Some((topic, title)) = classify_follow_up(&text, &cfg) {
                    let due_at_ms = if topic == FollowUpTopic::Deadlines {
                        Some(now + 12 * 3_600_000)
                    } else {
                        None
                    };
                    let item = FollowUpItem {
                        id: uuid::Uuid::new_v4().to_string(),
                        agent_id: review.agent_id.clone(),
                        thread_id: Some(review.thread_id.clone()),
                        source_message_id: None,
                        topic,
                        title: title.clone(),
                        detail: text.chars().take(240).collect(),
                        draft_reply: None,
                        status: FollowUpStatus::Open,
                        pinned: false,
                        due_at_ms,
                        snoozed_until_ms: None,
                        created_at_ms: now,
                        updated_at_ms: now,
                    };
                    self.storage.upsert_follow_up(&item)?;
                    if cfg.notify_enabled
                        && topic != FollowUpTopic::Ideas
                        && is_within_alert_window(self.clock.local_hour(), cfg.alert_window_start_hour, cfg.alert_window_end_hour)
                    {
                        if let Some(p) = port {
                            p.emit_alert(&item.id, &title, &item.agent_id);
                        }
                    }
                    created.push(item);
                }
            }
        }
        self.storage.save_scout_config(&cfg)?;
        Ok(created)
    }

    pub fn act(&self, item_id: &str, action: FollowUpAction) -> Result<FollowUpItem, CoreError> {
        let now = self.clock.now_ms();
        let mut items = self.storage.list_follow_ups()?;
        let Some(item) = items.iter_mut().find(|i| i.id == item_id) else {
            return Err(CoreError::not_found("follow_up", item_id, "Follow-up item not found."));
        };
        match action {
            FollowUpAction::Complete => item.status = FollowUpStatus::Completed,
            FollowUpAction::Dismiss => item.status = FollowUpStatus::Dismissed,
            FollowUpAction::Pin => item.pinned = true,
            FollowUpAction::Unpin => item.pinned = false,
            FollowUpAction::Snooze { until_ms } => {
                item.status = FollowUpStatus::Snoozed;
                item.snoozed_until_ms = Some(until_ms);
            }
            FollowUpAction::Reopen => {
                item.status = FollowUpStatus::Open;
                item.snoozed_until_ms = None;
            }
        }
        item.updated_at_ms = now;
        let saved = item.clone();
        self.storage.upsert_follow_up(&saved)?;
        Ok(saved)
    }

    pub fn build_dashboard(&self) -> Result<ScoutDashboardSnapshot, CoreError> {
        let config = self.storage.load_scout_config()?;
        let all = self.storage.list_follow_ups()?;
        let now = self.clock.now_ms();
        let today = rank_scout_today(&all, now, 3);
        let all_open: Vec<FollowUpItem> = all
            .iter()
            .filter(|i| matches!(i.status, FollowUpStatus::Open | FollowUpStatus::Snoozed))
            .cloned()
            .collect();
        let history: Vec<FollowUpItem> = all
            .into_iter()
            .filter(|i| matches!(i.status, FollowUpStatus::Completed | FollowUpStatus::Dismissed))
            .collect();
        let routines = self.storage.list_routines()?;
        let recent_runs = self.storage.list_routine_runs(25)?;
        Ok(ScoutDashboardSnapshot { config, today, all_open, history, routines, recent_runs })
    }
}

fn classify_follow_up(text: &str, cfg: &ScoutConfig) -> Option<(FollowUpTopic, String)> {
    let lower = text.to_lowercase();
    let short: String = text.trim().chars().take(72).collect();
    if cfg.topic_deadlines
        && ["deadline", "due ", "by friday", "by tomorrow", "by monday", "ship ", "before "].iter().any(|k| lower.contains(k))
    {
        return Some((FollowUpTopic::Deadlines, format!("Deadline: {short}")));
    }
    if cfg.topic_replies
        && ["waiting on", "reply to", "follow up with", "send email", "check back"].iter().any(|k| lower.contains(k))
    {
        return Some((FollowUpTopic::Replies, format!("Follow up: {short}")));
    }
    if cfg.topic_next_steps
        && ["todo", "next step", "remind me", "don't forget", "need to "].iter().any(|k| lower.contains(k))
    {
        return Some((FollowUpTopic::NextSteps, format!("Next step: {short}")));
    }
    if cfg.topic_ideas && ["idea:", "maybe we", "what if we", "could explore"].iter().any(|k| lower.contains(k)) {
        return Some((FollowUpTopic::Ideas, format!("Idea: {short}")));
    }
    None
}

/// Runs a routine with optional zero-LLM check script gating.
/// Only invokes the agent LLM when the check script exits 0 (or no check script is configured).
pub async fn run_routine(
    storage: &Storage,
    clock: &dyn Clock,
    port: &dyn ScoutAgentPort,
    routine: &RoutineSpec,
    payload: Option<&str>,
) -> Result<RoutineRunView, CoreError> {
    let run_id = uuid::Uuid::new_v4().to_string();
    let started_at_ms = clock.now_ms();

    let mut check_output = String::new();
    if let Some(script) = routine.check_script.as_deref().filter(|s| !s.trim().is_empty()) {
        let out = Command::new("sh")
            .arg("-c")
            .arg(script)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await;
        match out {
            Ok(res) if res.status.success() => {
                check_output = String::from_utf8_lossy(&res.stdout).trim().to_owned();
            }
            Ok(res) => {
                let run = RoutineRunView {
                    id: run_id,
                    routine_id: routine.id.clone(),
                    status: "skipped_by_check".into(),
                    check_triggered: false,
                    summary: format!("Check script exited {} (0 LLM tokens used).", res.status),
                    started_at_ms,
                    finished_at_ms: Some(clock.now_ms()),
                };
                storage.record_routine_run(&run)?;
                return Ok(run);
            }
            Err(e) => {
                let run = RoutineRunView {
                    id: run_id,
                    routine_id: routine.id.clone(),
                    status: "failed".into(),
                    check_triggered: false,
                    summary: format!("Check script failed to start: {e}"),
                    started_at_ms,
                    finished_at_ms: Some(clock.now_ms()),
                };
                storage.record_routine_run(&run)?;
                return Ok(run);
            }
        }
    }

    let mut prompt = routine.prompt.clone();
    if !check_output.is_empty() {
        prompt.push_str(&format!("\n\nCheck output:\n{check_output}"));
    }
    if let Some(p) = payload.filter(|s| !s.trim().is_empty()) {
        prompt.push_str(&format!("\n\nPayload:\n{p}"));
    }

    match port.run_prompt(&routine.agent_id, &prompt, routine.quiet_run).await {
        Ok(summary) => {
            // Routine flows: hand result off to downstream agents if configured.
            for target_agent in &routine.flow_targets {
                let handoff = format!("Routine '{}' finished with:\n{summary}", routine.name);
                let _ = port.run_prompt(target_agent, &handoff, routine.quiet_run).await;
            }
            let run = RoutineRunView {
                id: run_id,
                routine_id: routine.id.clone(),
                status: "completed".into(),
                check_triggered: true,
                summary: summary.chars().take(600).collect(),
                started_at_ms,
                finished_at_ms: Some(clock.now_ms()),
            };
            storage.record_routine_run(&run)?;
            Ok(run)
        }
        Err(err) => {
            let run = RoutineRunView {
                id: run_id,
                routine_id: routine.id.clone(),
                status: "failed".into(),
                check_triggered: true,
                summary: err,
                started_at_ms,
                finished_at_ms: Some(clock.now_ms()),
            };
            storage.record_routine_run(&run)?;
            Ok(run)
        }
    }
}

/// Executes a validated workflow graph step-by-step with bounded loops.
pub async fn run_workflow(
    storage: &Storage,
    clock: &dyn Clock,
    port: &dyn ScoutAgentPort,
    graph: &WorkflowGraph,
    input: Value,
) -> Result<WorkflowRunView, CoreError> {
    let start = graph
        .nodes
        .iter()
        .find(|n| n.kind == WorkflowNodeKind::Trigger)
        .or_else(|| graph.nodes.first())
        .map(|n| n.id.clone());
    validate_workflow_graph(graph)?;
    let run = WorkflowRunView {
        id: uuid::Uuid::new_v4().to_string(),
        workflow_id: graph.id.clone(),
        status: "running".into(),
        current_node: start.clone(),
        output: Some(input),
        started_at_ms: clock.now_ms(),
        finished_at_ms: None,
    };
    if !storage.start_workflow_run(&run)? {
        return Err(CoreError::conflict(
            "This workflow is already running. Wait for it to finish, or stop it.",
            None,
        ));
    }
    walk_workflow(storage, clock, port, graph, run, start).await
}

/// Continues a run that stopped at an approval step, or ends it when the person declined.
pub async fn resume_workflow(
    storage: &Storage,
    clock: &dyn Clock,
    port: &dyn ScoutAgentPort,
    graph: &WorkflowGraph,
    run: WorkflowRunView,
    approve: bool,
) -> Result<WorkflowRunView, CoreError> {
    if !approve {
        let declined = WorkflowRunView {
            status: "declined".into(),
            finished_at_ms: Some(clock.now_ms()),
            ..run
        };
        storage.record_workflow_run(&declined)?;
        return Ok(declined);
    }
    let next = graph
        .edges
        .iter()
        .find(|e| Some(&e.from_node) == run.current_node.as_ref() && e.branch.is_none())
        .map(|e| e.to_node.clone());
    let run = WorkflowRunView {
        status: "running".into(),
        ..run
    };
    walk_workflow(storage, clock, port, graph, run, next).await
}

/// Does the steps one by one and saves each move, so the run can be watched and stopped.
async fn walk_workflow(
    storage: &Storage,
    clock: &dyn Clock,
    port: &dyn ScoutAgentPort,
    graph: &WorkflowGraph,
    mut run: WorkflowRunView,
    mut current: Option<String>,
) -> Result<WorkflowRunView, CoreError> {
    validate_workflow_graph(graph)?;
    let mut current_data = run.output.take().unwrap_or(Value::Null);
    let mut visits: HashMap<String, u32> = HashMap::new();
    let mut status = "completed".to_owned();

    while let Some(node_id) = current {
        let count = visits.entry(node_id.clone()).or_insert(0);
        *count += 1;
        if *count > graph.max_loop_iterations {
            status = "loop_limit_reached".into();
            break;
        }
        let Some(node) = graph.nodes.iter().find(|n| n.id == node_id) else { break };
        run.current_node = Some(node.id.clone());
        run.output = Some(current_data.clone());
        if !storage.update_workflow_run(&run)? {
            return stopped(storage, run);
        }
        port.workflow_changed(&run);

        let mut chosen_branch: Option<&str> = None;
        match node.kind {
            WorkflowNodeKind::Trigger | WorkflowNodeKind::Output => {}
            WorkflowNodeKind::Agent => {
                if let Some(agent_id) = &node.agent_id {
                    let prompt = format!(
                        "{}\n\nInput:\n{}",
                        node.prompt.as_deref().unwrap_or("Process the workflow input."),
                        current_data
                    );
                    match port.run_prompt(agent_id, &prompt, false).await {
                        Ok(reply) => current_data = json!({ "output": reply }),
                        Err(e) => {
                            current_data = json!({ "error": e });
                            status = "failed".into();
                            break;
                        }
                    }
                }
            }
            WorkflowNodeKind::Condition => {
                let expr = node.condition_expr.as_deref().unwrap_or("").trim().to_lowercase();
                let hay = current_data.to_string().to_lowercase();
                chosen_branch = if !expr.is_empty() && hay.contains(&expr) {
                    Some("yes")
                } else {
                    Some("no")
                };
            }
            WorkflowNodeKind::Approval => {
                status = "awaiting_approval".into();
                break;
            }
            WorkflowNodeKind::Script => {
                if let Some(cmd) = node.config.get("command").and_then(Value::as_str) {
                    let out = Command::new("sh").arg("-c").arg(cmd).output().await;
                    if let Ok(res) = out {
                        current_data = json!({ "stdout": String::from_utf8_lossy(&res.stdout).trim() });
                    }
                }
            }
            WorkflowNodeKind::Http => {
                current_data = json!({ "status": "http_skipped_in_minimal_runner", "prev": current_data });
            }
        }

        current = graph
            .edges
            .iter()
            .find(|e| {
                e.from_node == node.id
                    && match chosen_branch {
                        Some(b) => e.branch.as_deref() == Some(b),
                        None => e.branch.is_none(),
                    }
            })
            .map(|e| e.to_node.clone());
    }

    run.finished_at_ms = (status != "awaiting_approval").then(|| clock.now_ms());
    run.status = status;
    run.output = Some(current_data);
    if !storage.update_workflow_run(&run)? {
        return stopped(storage, run);
    }
    Ok(run)
}

/// The run as it was saved when someone stopped it.
fn stopped(storage: &Storage, run: WorkflowRunView) -> Result<WorkflowRunView, CoreError> {
    Ok(storage.get_workflow_run(&run.id)?.unwrap_or(run))
}
