//! What the Projects page lists: every project in a group, and how each one is going.

use crate::new_project::{home_folder, kind_name, short_path};
use crate::organization::ago;
use crate::state::DesktopAppState;
use crate::workspace::ResultStatus;
use nomibot_core::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectGroup {
    Code,
    Creative,
    /// Made before projects had a type.
    Other,
}

pub struct ProjectRow {
    pub id: String,
    pub name: String,
    pub about: String,
    /// Only what a person should notice. Anything else is part of `about`.
    pub status: Option<ResultStatus>,
}

pub type ProjectGroups = Vec<(ProjectGroup, Vec<ProjectRow>)>;

impl ProjectGroup {
    pub const ALL: [Self; 3] = [Self::Code, Self::Creative, Self::Other];

    pub fn label(self) -> &'static str {
        match self {
            Self::Code => "Code",
            Self::Creative => "Creative",
            Self::Other => "Other projects",
        }
    }

    fn of(kind: Option<ProjectKind>) -> Self {
        match kind {
            Some(kind) if kind.is_code() => Self::Code,
            Some(_) => Self::Creative,
            None => Self::Other,
        }
    }
}

/// What waits for a person. A finished file in a project with its own page is no question: it can
/// be saved, or changed with a message.
pub fn questions(overview: &OrganizationOverview) -> impl Iterator<Item = &PendingDecision> {
    let has_page = |id: &str| {
        let project = overview.projects.iter().find(|p| p.project.id == id);
        project.is_some_and(|p| p.project.kind.is_some())
    };
    overview.decisions.iter().filter(move |decision| {
        !matches!(decision.kind, DecisionKind::Artifact { .. }) || !has_page(&decision.project_id)
    })
}

pub(crate) fn last_change(progress: &ProjectProgress) -> u64 {
    let plans = progress.plans.iter().map(|plan| plan.updated_at_ms);
    plans.fold(progress.project.updated_at_ms, u64::max)
}

pub(crate) fn describe(progress: &ProjectProgress, waiting: bool) -> ProjectRow {
    // A new plan that waits does not change what the last work came to.
    let last = progress.plans.iter().find(|p| p.status != TaskStatus::Pending);
    let steps = format!("{} of {} steps done", progress.finished_steps, progress.total_steps);
    let (status, words) = match last {
        _ if waiting => (Some(ResultStatus::WaitingForYou), None),
        Some(plan) => match plan.status {
            TaskStatus::InProgress => (Some(ResultStatus::Working), Some(steps)),
            TaskStatus::Failed => (Some(ResultStatus::Paused), Some(steps)),
            TaskStatus::Cancelled => (None, Some("Stopped".into())),
            _ => (None, Some(format!("Finished {}", ago(plan.updated_at_ms).to_lowercase()))),
        },
        None if progress.plans.is_empty() => (None, Some("Nothing started yet".into())),
        None => (None, Some("Plan is ready to start".into())),
    };
    let project = &progress.project;
    let folder = project.folder.as_deref();
    let about = [
        project.kind.map(|kind| kind_name(kind).to_owned()),
        words,
        folder.map(|path| short_path(path, home_folder().as_deref())),
    ];
    ProjectRow {
        id: project.id.clone(),
        name: project.name.clone(),
        about: about.into_iter().flatten().collect::<Vec<_>>().join(" · "),
        status,
    }
}

impl DesktopAppState {
    /// Every group that has a project, with the latest work first.
    pub fn project_groups(&self) -> ProjectGroups {
        let Some(overview) = &self.organization.overview else {
            return Vec::new();
        };
        let mut projects: Vec<_> = overview.projects.iter().collect();
        projects.sort_by_key(|p| std::cmp::Reverse(last_change(p)));
        let rows = |group| {
            let own = projects.iter().filter(|p| ProjectGroup::of(p.project.kind) == group);
            own.map(|p| {
                let waiting = questions(overview).any(|q| q.project_id == p.project.id);
                describe(p, waiting)
            })
            .collect::<Vec<_>>()
        };
        let groups = ProjectGroup::ALL.into_iter().map(|group| (group, rows(group)));
        groups.filter(|(_, rows)| !rows.is_empty()).collect()
    }

    /// The groups on screen. A choice that has no projects any more shows everything.
    pub fn shown_project_groups(&self) -> ProjectGroups {
        let mut groups = self.project_groups();
        let chosen = self.organization.project_group;
        if groups.iter().any(|(group, _)| Some(*group) == chosen) {
            groups.retain(|(group, _)| Some(*group) == chosen);
        }
        groups
    }
}

#[cfg(test)]
#[path = "projects_tests.rs"]
mod tests;
