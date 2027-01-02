use crate::error::CoreError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub const MAX_WORKFLOW_NODES: usize = 64;
pub const MAX_WORKFLOW_EDGES: usize = 128;
pub const MAX_WORKFLOW_LOOP_ITERATIONS: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowNodeKind {
    Trigger,
    Agent,
    Condition,
    Approval,
    Http,
    Script,
    Output,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowNode {
    pub id: String,
    pub label: String,
    pub kind: WorkflowNodeKind,
    pub agent_id: Option<String>,
    pub prompt: Option<String>,
    pub condition_expr: Option<String>,
    pub config: Value,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowEdge {
    pub id: String,
    pub from_node: String,
    pub to_node: String,
    pub branch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowGraph {
    pub id: String,
    pub name: String,
    pub description: String,
    pub revision: u64,
    pub nodes: Vec<WorkflowNode>,
    pub edges: Vec<WorkflowEdge>,
    #[serde(default = "default_max_loops")]
    pub max_loop_iterations: u32,
    /// Empty when it only starts by hand.
    #[serde(default)]
    pub schedule: Option<WorkflowSchedule>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "every", rename_all = "snake_case")]
pub enum WorkflowEvery {
    Day,
    /// Monday is 0.
    Week {
        weekday: u8,
    },
    /// On the first day.
    Month,
}

/// When a workflow starts by itself, on the clock of this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowSchedule {
    #[serde(flatten)]
    pub every: WorkflowEvery,
    /// Counted from midnight.
    pub minute: u32,
    pub enabled: bool,
}

fn default_max_loops() -> u32 {
    3
}

pub fn validate_workflow_graph(graph: &WorkflowGraph) -> Result<(), CoreError> {
    if graph.name.trim().is_empty() {
        return Err(CoreError::validation(
            Some("name"),
            "Workflow name is required.",
        ));
    }
    if graph.nodes.is_empty() {
        return Err(CoreError::validation(
            Some("nodes"),
            "Workflow must have at least one node.",
        ));
    }
    if graph.nodes.len() > MAX_WORKFLOW_NODES {
        return Err(CoreError::validation(
            Some("nodes"),
            format!("Workflow supports at most {MAX_WORKFLOW_NODES} nodes."),
        ));
    }
    if graph.edges.len() > MAX_WORKFLOW_EDGES {
        return Err(CoreError::validation(
            Some("edges"),
            format!("Workflow supports at most {MAX_WORKFLOW_EDGES} edges."),
        ));
    }
    if graph.max_loop_iterations == 0 || graph.max_loop_iterations > MAX_WORKFLOW_LOOP_ITERATIONS {
        return Err(CoreError::validation(
            Some("max_loop_iterations"),
            format!("Loop limit must be between 1 and {MAX_WORKFLOW_LOOP_ITERATIONS}."),
        ));
    }

    if let Some(schedule) = &graph.schedule {
        let weekday = match schedule.every {
            WorkflowEvery::Week { weekday } => weekday,
            WorkflowEvery::Day | WorkflowEvery::Month => 0,
        };
        if weekday > 6 || schedule.minute >= 24 * 60 {
            return Err(CoreError::validation(
                Some("schedule"),
                "Choose a day of the week and a time within the day.",
            ));
        }
    }

    let mut nodes_by_id: HashMap<&str, &WorkflowNode> = HashMap::new();
    for node in &graph.nodes {
        if node.id.trim().is_empty() {
            return Err(CoreError::validation(
                Some("nodes.id"),
                "Node id cannot be empty.",
            ));
        }
        if nodes_by_id.insert(node.id.as_str(), node).is_some() {
            return Err(CoreError::validation(
                Some("nodes.id"),
                format!("Duplicate node id '{}'.", node.id),
            ));
        }
        if node.kind == WorkflowNodeKind::Agent
            && node.agent_id.as_deref().unwrap_or("").trim().is_empty()
        {
            return Err(CoreError::validation(
                Some("nodes.agent_id"),
                format!("Agent node '{}' must select an agent.", node.label),
            ));
        }
    }

    let mut seen_edges: HashSet<&str> = HashSet::new();
    for edge in &graph.edges {
        if !seen_edges.insert(edge.id.as_str()) {
            return Err(CoreError::validation(
                Some("edges.id"),
                format!("Duplicate edge id '{}'.", edge.id),
            ));
        }
        let Some(from_node) = nodes_by_id.get(edge.from_node.as_str()) else {
            return Err(CoreError::validation(
                Some("edges.from_node"),
                format!(
                    "Edge '{}' references unknown source node '{}'.",
                    edge.id, edge.from_node
                ),
            ));
        };
        if !nodes_by_id.contains_key(edge.to_node.as_str()) {
            return Err(CoreError::validation(
                Some("edges.to_node"),
                format!(
                    "Edge '{}' references unknown target node '{}'.",
                    edge.id, edge.to_node
                ),
            ));
        }
        if edge.branch.is_some() && from_node.kind != WorkflowNodeKind::Condition {
            return Err(CoreError::validation(
                Some("edges.branch"),
                format!(
                    "Branch edge '{}' must originate from a condition node.",
                    edge.id
                ),
            ));
        }
    }

    Ok(())
}
