//! What people see about an organization's work, and how plain requests become work.

use crate::model::{Artifact, ArtifactKind, Project, Task};
use crate::plan::{DeliverableSpec, TaskDeliverable, TaskPlanDraft, TaskPlanStep};
use crate::snapshot::ExecutionAttemptView;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectProgress {
    pub project: Project,
    /// Plans and standalone tasks, newest first.
    pub plans: Vec<Task>,
    pub total_steps: u32,
    pub finished_steps: u32,
    pub running_steps: u32,
    pub failed_steps: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DecisionKind {
    Artifact {
        approval_id: String,
        artifact_id: String,
        version: u64,
    },
    AutomationRun {
        run_id: String,
    },
    Tool {
        request_id: String,
        tool_name: String,
    },
}

/// Something waiting for a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingDecision {
    pub kind: DecisionKind,
    pub project_id: String,
    pub title: String,
    pub requested_at_ms: u64,
}

/// Something a crew member asked for in a conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatApproval {
    pub agent_id: String,
    pub conversation_id: String,
    pub thread_id: String,
    pub summary: String,
    pub requested_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewActivity {
    pub agent_id: String,
    pub name: String,
    pub title: String,
    pub project_ids: Vec<String>,
    pub current_task: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityItem {
    pub at_ms: u64,
    pub project_id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrganizationOverview {
    pub projects: Vec<ProjectProgress>,
    pub decisions: Vec<PendingDecision>,
    pub crew: Vec<CrewActivity>,
    /// Newest first.
    pub activity: Vec<ActivityItem>,
    /// Newest first.
    pub artifacts: Vec<Artifact>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanStepView {
    pub task: Task,
    pub depends_on: Vec<String>,
    pub attempts: Vec<ExecutionAttemptView>,
    /// What the agent wrote.
    pub result: Option<String>,
    /// Why the step last stopped, when it failed.
    pub problem: Option<String>,
    pub deliverable: Option<TaskDeliverable>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanDetail {
    pub plan: Task,
    pub steps: Vec<PlanStepView>,
}

impl PlanDetail {
    /// The same plan with steps named `step-1`, `step-2`, and so on, ready to change or run again.
    pub fn repeat_draft(&self) -> TaskPlanDraft {
        let key = |task_id: &str| {
            self.steps
                .iter()
                .position(|s| s.task.id == task_id)
                .map(|index| format!("step-{}", index + 1))
        };
        TaskPlanDraft {
            title: self.plan.title.clone(),
            description: self.plan.description.clone(),
            steps: self
                .steps
                .iter()
                .enumerate()
                .map(|(index, step)| TaskPlanStep {
                    key: format!("step-{}", index + 1),
                    title: step.task.title.clone(),
                    description: step.task.description.clone(),
                    priority: step.task.priority,
                    assignee: step.task.assignee.clone(),
                    depends_on: step.depends_on.iter().filter_map(|id| key(id)).collect(),
                    deliverable: step.deliverable.as_ref().map(|saved| DeliverableSpec {
                        revises_step: saved.revises_task_id.as_deref().and_then(key),
                        ..saved.spec.clone()
                    }),
                })
                .collect(),
        }
    }
}

/// The deliverable a plain request asks for, judged by its own words.
pub fn requested_kind(instruction: &str) -> Option<ArtifactKind> {
    const WORDS: [(ArtifactKind, &[&str]); 7] = [
        (ArtifactKind::Video, &["video", "videos", "trailer"]),
        (
            ArtifactKind::Presentation,
            &[
                "presentation",
                "presentations",
                "deck",
                "slides",
                "slideshow",
            ],
        ),
        (
            ArtifactKind::Audio,
            &["narration", "voiceover", "podcast", "audio"],
        ),
        (ArtifactKind::Campaign, &["campaign", "campaigns"]),
        (
            ArtifactKind::SocialContent,
            &["tweet", "tweets", "social", "linkedin", "instagram"],
        ),
        (
            ArtifactKind::Image,
            &[
                "image",
                "images",
                "poster",
                "illustration",
                "logo",
                "banner",
            ],
        ),
        (
            ArtifactKind::Document,
            &[
                "document",
                "article",
                "blog",
                "brief",
                "report",
                "proposal",
                "newsletter",
            ],
        ),
    ];
    let words: Vec<String> = instruction
        .split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .collect();
    // The first deliverable mentioned is the one being asked for.
    words.iter().find_map(|word| {
        WORDS
            .iter()
            .find(|(_, names)| names.contains(&word.as_str()))
            .map(|(kind, _)| *kind)
    })
}
