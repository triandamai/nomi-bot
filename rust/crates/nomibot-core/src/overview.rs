//! What people see about an organization's work, and how plain requests become work.

use crate::model::{Artifact, ArtifactKind, Project, ProjectKind, Task};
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

/// A new thread is named after its first message. Until then it has this title.
pub const NEW_THREAD_TITLE: &str = "New thread";

/// A conversation with one crew member, or in a crew room, and the last thing said in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentThread {
    /// The crew member or the room.
    pub conversation_id: String,
    pub thread_id: String,
    pub is_room: bool,
    pub title: String,
    pub last: String,
    /// Whether the person, not the crew, spoke last.
    pub from_person: bool,
    pub updated_at_ms: u64,
    /// Whether a crew member asked for approval here.
    pub waiting: bool,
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

/// The type of project a request describes, judged by its own words. Nothing when they do not say.
pub fn project_kind_for(request: &str) -> Option<ProjectKind> {
    use ProjectKind::*;
    #[rustfmt::skip]
    const NAMES: [(ProjectKind, &[&str]); 8] = [
        (Game, &["game", "games", "gim", "permainan"]),
        (Website, &["website", "websites", "webpage", "homepage", "landing", "site", "web", "situs"]),
        (App, &["app", "apps", "application", "aplikasi", "dashboard"]),
        (Software, &["software", "program", "script", "python", "javascript", "rust", "api", "cli", "library", "backend", "database", "bot", "plugin"]),
        (Presentation, &["presentation", "presentations", "presentasi", "deck", "slides", "slide", "slideshow", "pitch"]),
        (Video, &["video", "videos", "trailer", "film", "animation", "animasi"]),
        (Design, &["logo", "logos", "poster", "banner", "illustration", "ilustrasi", "image", "images", "gambar", "icon", "flyer"]),
        (Document, &["document", "dokumen", "article", "artikel", "report", "laporan", "proposal", "newsletter", "letter", "surat", "essay", "blog", "announcement", "pengumuman", "resume"]),
    ];
    /// What people do, used only when they name nothing.
    #[rustfmt::skip]
    const VERBS: [(ProjectKind, &[&str]); 3] = [
        (Design, &["design", "draw", "desain", "gambarkan"]),
        (Document, &["write", "tulis", "tuliskan", "summarize"]),
        (Software, &["code", "refactor", "debug"]),
    ];
    let words: Vec<String> = request
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words
        .windows(2)
        .any(|pair| pair[0] == "video" && pair[1].trim_end_matches('s') == "game")
    {
        return Some(Game);
    }
    // The first thing mentioned is the one being asked for.
    let first = |list: &[(ProjectKind, &[&str])]| {
        words.iter().find_map(|word| {
            list.iter()
                .find(|(_, names)| names.contains(&word.as_str()))
                .map(|(kind, _)| *kind)
        })
    };
    first(&NAMES).or_else(|| first(&VERBS))
}

/// A short name for a project, taken from what was asked for.
pub fn project_title(request: &str) -> String {
    const MAX_WORDS: usize = 6;
    const MAX_CHARS: usize = 60;
    #[rustfmt::skip]
    const OPENING: [&str; 32] = [
        "please", "hi", "hello", "can", "could", "you", "i", "we", "want", "need", "would", "like",
        "to", "help", "me", "us", "build", "make", "create", "design", "write", "a", "an", "the",
        "tolong", "buat", "buatkan", "bikin", "bikinkan", "saya", "mau", "ingin",
    ];
    const DETAILS: [&str; 6] = ["where", "that", "which", "with", "yang", "dengan"];
    let line = request.trim().lines().next().unwrap_or_default();
    let bare = |word: &str| -> String {
        word.trim_matches(|c: char| !c.is_alphanumeric()).to_owned()
    };
    let mut words: Vec<String> = Vec::new();
    for word in line.split_whitespace() {
        let clean = bare(word);
        let lower = clean.to_lowercase();
        if clean.is_empty() || (words.is_empty() && OPENING.contains(&lower.as_str())) {
            continue;
        }
        if !words.is_empty() && DETAILS.contains(&lower.as_str()) {
            break;
        }
        words.push(clean);
        if words.len() == MAX_WORDS || word.ends_with(['.', ',', ';', ':', '!', '?']) {
            break;
        }
    }
    if words.is_empty() {
        words.extend(line.split_whitespace().map(bare).find(|w| !w.is_empty()));
    }
    let title: String = words.join(" ").chars().take(MAX_CHARS).collect();
    let mut letters = title.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).take(MAX_CHARS).collect(),
        None => "New project".into(),
    }
}
