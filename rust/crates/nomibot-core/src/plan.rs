//! Task plans: a named set of steps with dependencies and the files each step must deliver.

use crate::command::{MAX_TASK_DESCRIPTION_LEN, MAX_TASK_TITLE_LEN};
use crate::error::CoreError;
use crate::model::{ArtifactKind, CapabilityId, TaskAssignee, TaskPriority};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const MAX_PLAN_STEPS: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPlanDraft {
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub steps: Vec<TaskPlanStep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPlanStep {
    /// Names this step within the plan so other steps can depend on it.
    pub key: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub priority: TaskPriority,
    pub assignee: Option<TaskAssignee>,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub deliverable: Option<DeliverableSpec>,
}

/// The file a step must produce.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliverableSpec {
    pub kind: ArtifactKind,
    pub capability: CapabilityId,
    pub title: String,
    /// Ask a person to approve the result.
    #[serde(default)]
    pub request_review: bool,
    /// Save a new version of the artifact that this earlier step produced.
    #[serde(default)]
    pub revises_step: Option<String>,
    /// Save a new version of this existing artifact.
    #[serde(default)]
    pub revises_artifact_id: Option<String>,
}

/// A saved deliverable requirement and, once produced, the artifact that met it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskDeliverable {
    pub task_id: String,
    pub spec: DeliverableSpec,
    pub revises_task_id: Option<String>,
    pub artifact_id: Option<String>,
    pub version: Option<u64>,
}

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::validation(Some("plan"), message)
}

fn check_text(label: &str, value: &str, max: usize) -> Result<(), CoreError> {
    if value.trim().is_empty() {
        return Err(invalid(format!("{label} is required.")));
    }
    if value.chars().count() > max {
        return Err(invalid(format!(
            "{label} must be {max} characters or fewer."
        )));
    }
    Ok(())
}

impl TaskPlanDraft {
    pub fn validate(&self) -> Result<(), CoreError> {
        check_text("The plan title", &self.title, MAX_TASK_TITLE_LEN)?;
        if self.steps.is_empty() || self.steps.len() > MAX_PLAN_STEPS {
            return Err(invalid(format!(
                "A plan needs between 1 and {MAX_PLAN_STEPS} steps."
            )));
        }
        let mut keys = HashSet::new();
        for step in &self.steps {
            check_text("Each step key", &step.key, 80)?;
            check_text("Each step title", &step.title, MAX_TASK_TITLE_LEN)?;
            if step.description.chars().count() > MAX_TASK_DESCRIPTION_LEN {
                return Err(invalid(format!("Step \"{}\" is too long.", step.title)));
            }
            if !keys.insert(step.key.as_str()) {
                return Err(invalid(format!("Step key \"{}\" is used twice.", step.key)));
            }
        }
        for step in &self.steps {
            if let Some(missing) = step.depends_on.iter().find(|d| !keys.contains(d.as_str())) {
                return Err(invalid(format!(
                    "Step \"{}\" depends on \"{missing}\", which is not in the plan.",
                    step.title
                )));
            }
            if let Some(deliverable) = &step.deliverable {
                check_text("Each deliverable title", &deliverable.title, 200)?;
                if let Some(target) = &deliverable.revises_step {
                    let revisable = self
                        .steps
                        .iter()
                        .any(|s| &s.key == target && s.deliverable.is_some());
                    if !step.depends_on.contains(target) || !revisable {
                        return Err(invalid(format!(
                            "Step \"{}\" can only revise a deliverable from a step it depends on.",
                            step.title
                        )));
                    }
                    if deliverable.revises_artifact_id.is_some() {
                        return Err(invalid("A deliverable can revise only one thing."));
                    }
                }
            }
        }
        self.execution_order().map(|_| ())
    }

    /// Leaves out a step. Steps that waited for it wait for what it waited for.
    pub fn without_step(mut self, key: &str) -> Self {
        let Some(index) = self.steps.iter().position(|s| s.key == key) else {
            return self;
        };
        let removed = self.steps.remove(index);
        for step in &mut self.steps {
            if let Some(at) = step.depends_on.iter().position(|d| d == key) {
                step.depends_on.remove(at);
                for earlier in &removed.depends_on {
                    if !step.depends_on.contains(earlier) {
                        step.depends_on.push(earlier.clone());
                    }
                }
            }
            if let Some(deliverable) = &mut step.deliverable {
                if deliverable.revises_step.as_deref() == Some(key) {
                    deliverable.revises_step = None;
                }
            }
        }
        self
    }

    /// Adds a last step, done by whoever has the step before it.
    pub fn with_step(mut self, title: &str) -> Self {
        let waits_for = |key: &String| self.steps.iter().any(|s| s.depends_on.contains(key));
        let depends_on = self
            .steps
            .iter()
            .map(|s| s.key.clone())
            .filter(|key| !waits_for(key))
            .collect();
        let mut number = self.steps.len() + 1;
        while self.steps.iter().any(|s| s.key == format!("step-{number}")) {
            number += 1;
        }
        self.steps.push(TaskPlanStep {
            key: format!("step-{number}"),
            title: title.trim().into(),
            description: self.description.clone(),
            priority: TaskPriority::Normal,
            assignee: self.steps.last().and_then(|s| s.assignee.clone()),
            depends_on,
            deliverable: None,
        });
        self
    }

    /// Step indexes ordered so every step follows the steps it depends on.
    pub fn execution_order(&self) -> Result<Vec<usize>, CoreError> {
        let index: HashMap<&str, usize> = self
            .steps
            .iter()
            .enumerate()
            .map(|(i, step)| (step.key.as_str(), i))
            .collect();
        let mut done = vec![false; self.steps.len()];
        let mut order = Vec::with_capacity(self.steps.len());
        while order.len() < self.steps.len() {
            let before = order.len();
            for (i, step) in self.steps.iter().enumerate() {
                let ready = step
                    .depends_on
                    .iter()
                    .all(|d| index.get(d.as_str()).is_some_and(|&d| done[d]));
                if !done[i] && ready {
                    done[i] = true;
                    order.push(i);
                }
            }
            if order.len() == before {
                return Err(invalid("Plan steps cannot depend on each other in a loop."));
            }
        }
        Ok(order)
    }
}

/// Which accounts and models Studio uses for images and narration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StudioSettings {
    pub image_provider_id: String,
    pub image_model: String,
    pub audio_provider_id: String,
    pub audio_model: String,
    pub voice: String,
}

impl Default for StudioSettings {
    fn default() -> Self {
        Self {
            image_provider_id: "openai".into(),
            image_model: "gpt-image-1".into(),
            audio_provider_id: "openai".into(),
            audio_model: "gpt-4o-mini-tts".into(),
            voice: "alloy".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioCapabilityStatus {
    pub capability: CapabilityId,
    /// What to fix, when this capability cannot run yet.
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioStatusSnapshot {
    pub settings: StudioSettings,
    pub capabilities: Vec<StudioCapabilityStatus>,
}
