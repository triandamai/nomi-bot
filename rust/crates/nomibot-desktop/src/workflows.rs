//! Workflows: steps the crew does again and again, one after another.

use crate::navigation::Place;
use crate::organization::ago;
use crate::state::DesktopAppState;
use nomibot_core::*;

#[derive(Default)]
pub struct WorkflowsState {
    pub selected: Option<String>,
    /// The workflow being written. The list is hidden while there is one.
    pub draft: Option<WorkflowDraft>,
    /// The step whose crew member is being chosen.
    pub choosing: Option<usize>,
    /// Whether the person is being asked if the open workflow may be removed.
    pub removing: bool,
    /// The last run of every workflow.
    pub runs: Vec<WorkflowRunView>,
}

#[derive(Debug, Default)]
pub struct WorkflowDraft {
    /// Empty for a new one.
    pub id: Option<String>,
    pub revision: Option<u64>,
    pub name: String,
    pub steps: Vec<StepDraft>,
    pub ask: bool,
    /// Empty when it only starts by hand.
    pub schedule: Option<WorkflowSchedule>,
    /// The time as it was typed.
    pub time: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct StepDraft {
    pub agent_id: String,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunProgress {
    Idle,
    Running,
    Waiting,
}

pub struct WorkflowRow {
    pub id: String,
    pub name: String,
    pub about: String,
    pub status: Option<&'static str>,
}

pub struct WorkflowDetails {
    pub id: String,
    pub name: String,
    pub when: String,
    /// Whether the schedule is on. Empty without one.
    pub scheduled: Option<bool>,
    pub steps: Vec<StepRow>,
    pub progress: RunProgress,
    pub last: String,
    pub result: Option<String>,
    pub can_edit: bool,
}

pub struct StepRow {
    /// Empty for what the person does.
    pub agent_id: Option<String>,
    pub who: String,
    pub text: String,
    pub state: Option<&'static str>,
}

const ASK_TEXT: &str = "Say yes before the last step";

/// The steps one after another, or nothing when they branch or repeat.
fn in_order(graph: &WorkflowGraph) -> Option<Vec<&WorkflowNode>> {
    let start = graph.nodes.iter().find(|n| n.kind == WorkflowNodeKind::Trigger);
    let mut next = start.or(graph.nodes.first());
    let mut found = Vec::new();
    while let Some(node) = next {
        if found.len() == graph.nodes.len() {
            return None;
        }
        found.push(node);
        let mut ways = graph.edges.iter().filter(|e| e.from_node == node.id);
        next = match (ways.next(), ways.next()) {
            (None, _) => None,
            (Some(way), None) if way.branch.is_none() => {
                graph.nodes.iter().find(|n| n.id == way.to_node)
            }
            _ => return None,
        };
    }
    (found.len() == graph.nodes.len()).then_some(found)
}

/// Where a run starts and ends is not a step for the person who reads it.
fn is_step(node: &WorkflowNode) -> bool {
    !matches!(node.kind, WorkflowNodeKind::Trigger | WorkflowNodeKind::Output)
}

fn step_text(node: &WorkflowNode) -> String {
    match &node.prompt {
        Some(prompt) if !prompt.trim().is_empty() => prompt.clone(),
        _ if node.kind == WorkflowNodeKind::Approval => ASK_TEXT.into(),
        _ => node.label.clone(),
    }
}

impl WorkflowDraft {
    /// Nothing when the editor cannot show this workflow without losing a part of it.
    fn from_graph(graph: &WorkflowGraph) -> Option<Self> {
        let mut nodes = in_order(graph)?;
        nodes.retain(|n| is_step(n));
        let ask = nodes.len() >= 2 && nodes[nodes.len() - 2].kind == WorkflowNodeKind::Approval;
        if ask {
            nodes.remove(nodes.len() - 2);
        }
        let steps = nodes.into_iter().map(|node| {
            let agent_id = node.agent_id.clone()?;
            (node.kind == WorkflowNodeKind::Agent).then(|| StepDraft {
                agent_id,
                text: step_text(node),
            })
        });
        Some(Self {
            id: Some(graph.id.clone()),
            revision: Some(graph.revision),
            name: graph.name.clone(),
            steps: steps.collect::<Option<_>>()?,
            ask,
            schedule: graph.schedule,
            time: graph.schedule.map_or_else(String::new, |s| clock(s.minute)),
            error: None,
        })
    }

    fn to_graph(&self, description: String) -> WorkflowGraph {
        let node = |id: String, kind, label: String, step: Option<&StepDraft>| WorkflowNode {
            id,
            label,
            kind,
            agent_id: step.map(|s| s.agent_id.clone()),
            prompt: step.map(|s| s.text.clone()),
            condition_expr: None,
            config: serde_json::json!({}),
            x: 0.0,
            y: 0.0,
        };
        let mut nodes = vec![node("start".into(), WorkflowNodeKind::Trigger, "Start".into(), None)];
        for (index, step) in self.steps.iter().enumerate() {
            if self.ask && index + 1 == self.steps.len() {
                nodes.push(node("ask".into(), WorkflowNodeKind::Approval, ASK_TEXT.into(), None));
            }
            let label = step.text.chars().take(60).collect();
            let id = format!("step-{}", index + 1);
            nodes.push(node(id, WorkflowNodeKind::Agent, label, Some(step)));
        }
        let edges = nodes.windows(2).map(|pair| WorkflowEdge {
            id: format!("{}-{}", pair[0].id, pair[1].id),
            from_node: pair[0].id.clone(),
            to_node: pair[1].id.clone(),
            branch: None,
        });
        WorkflowGraph {
            id: self.id.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
            name: self.name.clone(),
            description,
            revision: self.revision.unwrap_or(1),
            edges: edges.collect(),
            nodes,
            max_loop_iterations: 1,
            schedule: self.schedule,
        }
    }
}

pub const WEEKDAYS: [&str; 7] =
    ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

fn clock(minute: u32) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

/// Reads a time such as 08:00 or 9:30.
fn minute_of(text: &str) -> Option<u32> {
    let (hour, minute) = text.trim().split_once(':')?;
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if !digits(hour) || !digits(minute) || minute.len() != 2 || hour.len() > 2 {
        return None;
    }
    let (hour, minute): (u32, u32) = (hour.parse().ok()?, minute.parse().ok()?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

fn when_text(schedule: &WorkflowSchedule) -> String {
    let day = match schedule.every {
        WorkflowEvery::Day => "Every day".into(),
        WorkflowEvery::Week { weekday } => {
            format!("Every {}", WEEKDAYS[usize::from(weekday) % WEEKDAYS.len()])
        }
        WorkflowEvery::Month => "The first day of every month".to_owned(),
    };
    format!("{day} at {}", clock(schedule.minute))
}

fn progress(run: Option<&WorkflowRunView>) -> RunProgress {
    match run.map(|r| r.status.as_str()) {
        Some("running") => RunProgress::Running,
        Some("awaiting_approval") => RunProgress::Waiting,
        _ => RunProgress::Idle,
    }
}

fn output_text(run: &WorkflowRunView, key: &str) -> Option<String> {
    let text = run.output.as_ref()?.get(key)?.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn last_run_text(run: &WorkflowRunView) -> String {
    let how = match run.status.as_str() {
        "running" => return "Running now. You can leave this page.".into(),
        "awaiting_approval" => return "Waiting for you. Should the last step start?".into(),
        "completed" => "It went well.".into(),
        "stopped" => "You stopped it.".into(),
        "declined" => "You said no, so the last step was not done.".into(),
        "interrupted" => "Nomi was closed before it finished.".into(),
        "loop_limit_reached" => "It repeated too often and was ended.".into(),
        _ => output_text(run, "error").unwrap_or_else(|| "It did not finish.".into()),
    };
    let when = ago(run.finished_at_ms.unwrap_or(run.started_at_ms)).to_lowercase();
    format!("Last run {when}. {how}")
}

impl DesktopAppState {
    fn graphs(&self) -> &[WorkflowGraph] {
        self.workflows.as_ref().map_or(&[], |w| &w.workflows)
    }

    /// The workflow that was chosen, or else the first.
    fn open_graph(&self) -> Option<&WorkflowGraph> {
        let chosen = |g: &&WorkflowGraph| Some(&g.id) == self.flows.selected.as_ref();
        self.graphs().iter().find(chosen).or(self.graphs().first())
    }

    fn last_run(&self, workflow_id: &str) -> Option<&WorkflowRunView> {
        self.flows.runs.iter().find(|r| r.workflow_id == workflow_id)
    }

    pub fn crew_name(&self, agent_id: &str) -> String {
        let mut crew = self.overview.iter().flat_map(|o| &o.agents);
        crew.find(|a| a.agent.id == agent_id)
            .map_or_else(|| "Former crew member".into(), |a| a.agent.name.clone())
    }

    pub fn workflow_rows(&self) -> Vec<WorkflowRow> {
        let row = |graph: &WorkflowGraph| {
            let work = |n: &&WorkflowNode| is_step(n) && n.kind != WorkflowNodeKind::Approval;
            let about = match graph.nodes.iter().filter(work).count() {
                1 => "1 step".to_owned(),
                steps => format!("{steps} steps"),
            };
            WorkflowRow {
                id: graph.id.clone(),
                name: graph.name.clone(),
                about: match &graph.schedule {
                    Some(schedule) => format!("{about} · {}", when_text(schedule)),
                    None => about,
                },
                status: match progress(self.last_run(&graph.id)) {
                    RunProgress::Idle => {
                        graph.schedule.map(|s| if s.enabled { "On" } else { "Off" })
                    }
                    RunProgress::Running => Some("Running"),
                    RunProgress::Waiting => Some("Waiting for you"),
                },
            }
        };
        self.graphs().iter().map(row).collect()
    }

    pub fn workflow_details(&self) -> Option<WorkflowDetails> {
        let graph = self.open_graph()?;
        let run = self.last_run(&graph.id);
        let progress = progress(run);
        let ordered = in_order(graph);
        let nodes = ordered.clone().unwrap_or_else(|| graph.nodes.iter().collect());
        let here = run.and_then(|r| {
            let at = nodes.iter().position(|n| Some(&n.id) == r.current_node.as_ref())?;
            Some((at, r.status.as_str()))
        });
        let state = |index: usize| {
            let (at, status) = here?;
            if index == at {
                return match status {
                    "running" => Some("Working"),
                    "awaiting_approval" => Some("Waiting for you"),
                    "failed" => Some("Did not finish"),
                    _ => None,
                };
            }
            // Only steps in a row are surely done or next.
            if progress == RunProgress::Idle || ordered.is_none() {
                None
            } else if index < at {
                Some("Done")
            } else {
                Some("Next")
            }
        };
        let steps = nodes.iter().enumerate().filter(|(_, n)| is_step(n));
        let steps = steps.map(|(index, node)| StepRow {
            agent_id: node.agent_id.clone(),
            who: match (&node.agent_id, node.kind) {
                (Some(id), _) => self.crew_name(id),
                (None, WorkflowNodeKind::Approval) => "You".into(),
                (None, _) => "Nomi".into(),
            },
            text: step_text(node),
            state: state(index),
        });
        Some(WorkflowDetails {
            id: graph.id.clone(),
            name: graph.name.clone(),
            when: graph.schedule.map_or_else(|| "When you press Run".into(), |s| when_text(&s)),
            scheduled: graph.schedule.map(|s| s.enabled),
            steps: steps.collect(),
            progress,
            last: run.map_or_else(|| "Never run.".into(), last_run_text),
            result: run
                .filter(|r| matches!(r.status.as_str(), "completed" | "awaiting_approval"))
                .and_then(|r| output_text(r, "output")),
            can_edit: progress == RunProgress::Idle && WorkflowDraft::from_graph(graph).is_some(),
        })
    }

    pub fn new_workflow(&mut self) {
        self.flows.draft = Some(WorkflowDraft::default());
        self.add_workflow_step();
    }

    pub fn edit_workflow(&mut self) {
        let can_edit = self.workflow_details().is_some_and(|d| d.can_edit);
        if let Some(graph) = self.open_graph().filter(|_| can_edit) {
            self.flows.draft = WorkflowDraft::from_graph(graph);
        }
    }

    pub fn close_workflow_draft(&mut self) {
        self.flows.draft = None;
        self.flows.choosing = None;
        self.flows.removing = false;
    }

    pub fn add_workflow_step(&mut self) {
        let agent_id = self.lead_id();
        if let Some(draft) = &mut self.flows.draft {
            let text = String::new();
            draft.steps.push(StepDraft { agent_id, text });
        }
        self.flows.choosing = None;
    }

    pub fn remove_workflow_step(&mut self, index: usize) {
        if let Some(draft) = &mut self.flows.draft {
            if index < draft.steps.len() {
                draft.steps.remove(index);
            }
        }
        self.flows.choosing = None;
    }

    pub fn set_workflow_crew(&mut self, index: usize, agent_id: &str) {
        let draft = self.flows.draft.as_mut();
        if let Some(step) = draft.and_then(|d| d.steps.get_mut(index)) {
            step.agent_id = agent_id.to_owned();
        }
        self.flows.choosing = None;
    }

    /// Saves the workflow being written, with the words typed for each step.
    pub fn save_workflow(&mut self, name: &str, steps: &[String]) -> bool {
        let old = self.flows.draft.as_ref().and_then(|d| d.id.clone());
        let old = self.graphs().iter().find(|g| Some(&g.id) == old.as_ref());
        let description = old.map(|g| g.description.clone()).unwrap_or_default();
        let Some(draft) = &mut self.flows.draft else {
            return false;
        };
        draft.name = name.trim().to_owned();
        for (step, text) in draft.steps.iter_mut().zip(steps) {
            step.text = text.trim().to_owned();
        }
        let described = steps.len() == draft.steps.len() && !steps.is_empty();
        if draft.name.is_empty() || !described || draft.steps.iter().any(|s| s.text.is_empty()) {
            draft.error = Some("Give it a name and describe each step to save.".into());
            return false;
        }
        if let Some(schedule) = &mut draft.schedule {
            let Some(minute) = minute_of(&draft.time) else {
                draft.error = Some("Write the time like 08:00.".into());
                return false;
            };
            schedule.minute = minute;
        }
        draft.error = None;
        let save = Command::SaveWorkflow {
            graph: draft.to_graph(description),
            expected_revision: draft.revision,
        };
        match self.dispatch(save) {
            Ok(outcome) => {
                if let CommandResult::Created { id } = outcome.result {
                    self.flows.selected = Some(id);
                }
                self.close_workflow_draft();
                true
            }
            Err(error) => {
                if let Some(draft) = &mut self.flows.draft {
                    draft.error = Some(error.user_message().to_owned());
                }
                false
            }
        }
    }

    /// A run takes as long as its steps, so the window does not wait for it. Every step sends news.
    fn run_in_background(&mut self, command: Command) {
        let command = self.envelope(command);
        let engine = self.engine.clone();
        self.runtime.spawn(async move {
            // What went wrong is saved with the run.
            let _ = engine.dispatch_command(command).await;
        });
    }

    pub fn run_workflow(&mut self) {
        if let Some(graph) = self.open_graph() {
            let workflow_id = graph.id.clone();
            let input = serde_json::json!({});
            self.run_in_background(Command::RunWorkflow { workflow_id, input });
        }
    }

    /// Chooses whether the workflow being written starts by itself.
    pub fn set_workflow_schedule(&mut self, every: Option<WorkflowEvery>) {
        let Some(draft) = &mut self.flows.draft else {
            return;
        };
        if draft.time.trim().is_empty() {
            draft.time = clock(8 * 60);
        }
        let enabled = draft.schedule.is_none_or(|s| s.enabled);
        draft.schedule = every.map(|every| WorkflowSchedule { every, minute: 0, enabled });
    }

    /// Turns the schedule of the open workflow on or off.
    pub fn flip_workflow_schedule(&mut self) {
        let Some(mut graph) = self.open_graph().cloned() else {
            return;
        };
        if let Some(schedule) = &mut graph.schedule {
            schedule.enabled = !schedule.enabled;
            let expected_revision = Some(graph.revision);
            self.flows.selected = Some(graph.id.clone());
            let _ = self.dispatch(Command::SaveWorkflow { graph, expected_revision });
        }
    }

    pub fn show_workflow(&mut self, id: &str) {
        self.open_place(Place::Workflows);
        self.flows.selected = Some(id.to_owned());
    }

    fn open_run_id(&self) -> Option<String> {
        Some(self.last_run(&self.open_graph()?.id)?.id.clone())
    }

    pub fn answer_workflow(&mut self, approve: bool) {
        if let Some(run_id) = self.open_run_id() {
            self.run_in_background(Command::ResolveWorkflowRun { run_id, approve });
        }
    }

    pub fn stop_workflow(&mut self) {
        if let Some(run_id) = self.open_run_id() {
            let _ = self.dispatch(Command::StopWorkflowRun { run_id });
        }
    }

    pub fn remove_workflow(&mut self) {
        self.flows.removing = false;
        if let Some(graph) = self.open_graph() {
            let workflow_id = graph.id.clone();
            let _ = self.dispatch(Command::DeleteWorkflow { workflow_id });
        }
    }
}

#[cfg(test)]
#[path = "workflows_tests.rs"]
mod tests;
