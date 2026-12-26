//! One open project: chat on the left, its result on the right. The chat is the project's plans:
//! each request, who does what, and what they answered.

use crate::organization::snapshot;
use crate::state::{DesktopAppState, NavPage};
use crate::web_view::WebTarget;
use nomibot_core::*;
use nomibot_engine::{ProjectRun, RunTarget};

/// Older requests stay in Projects, under Work.
pub const SHOWN_PLANS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResultTab {
    #[default]
    Preview,
    Files,
}

#[derive(Default)]
pub struct WorkspaceState {
    pub tab: ResultTab,
    /// Oldest first, like a chat.
    pub plans: Vec<PlanDetail>,
    pub files: ProjectFilesSnapshot,
    pub file: Option<ProjectFileSnapshot>,
    /// Why the files could not be shown.
    pub files_error: Option<String>,
    /// How a code project can be tried now.
    pub run_target: Option<RunTarget>,
    pub run: Option<ProjectRun>,
    /// What a person chose to see inside the page.
    pub web: Option<WebTarget>,
    /// Which file is playing, and its version.
    playing: Option<(String, u64)>,
    /// The newest result shown by itself, so choosing another one is respected.
    shown_result: Option<(String, u64)>,
}

/// What a person can do with a plan now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanAction {
    Start,
    Stop,
    Continue,
}

pub fn plan_action(status: TaskStatus) -> Option<PlanAction> {
    match status {
        TaskStatus::Pending => Some(PlanAction::Start),
        TaskStatus::InProgress => Some(PlanAction::Stop),
        TaskStatus::Failed | TaskStatus::Cancelled => Some(PlanAction::Continue),
        TaskStatus::Succeeded => None,
    }
}

/// What Nomi says about a plan.
pub fn plan_message(plan: &PlanDetail) -> &'static str {
    match plan.plan.status {
        TaskStatus::Pending => "Here is my plan. Change anything, then press Start.",
        TaskStatus::InProgress => "Your crew is on it. You can close this and come back.",
        TaskStatus::Succeeded => "Done. Look at the result on the right, or ask for a change.",
        TaskStatus::Failed => "This stopped before it was finished. What is done is kept.",
        TaskStatus::Cancelled => "Stopped. Nobody is working on this now, and what is done is kept.",
    }
}

impl DesktopAppState {
    pub fn open_project(&mut self, project_id: &str) {
        self.workspace = WorkspaceState::default();
        self.close_organization_details();
        self.organization.project_id = Some(project_id.to_owned());
        self.go_to(NavPage::Project);
    }

    pub(crate) fn load_workspace(&mut self) -> Result<(), CoreError> {
        let Some(progress) = self.selected_project() else {
            self.workspace.plans.clear();
            return Ok(());
        };
        let project_id = progress.project.id.clone();
        let is_code = progress.project.kind.is_some_and(ProjectKind::is_code);
        let mut ids: Vec<String> = progress
            .plans
            .iter()
            .take(SHOWN_PLANS)
            .map(|plan| plan.id.clone())
            .collect();
        ids.reverse();
        self.workspace.plans = ids
            .into_iter()
            .map(|task_id| snapshot!(self, SnapshotQuery::PlanDetail { task_id }, PlanDetail))
            .collect::<Result<_, _>>()?;

        let newest = self
            .organization
            .overview
            .iter()
            .flat_map(|o| &o.artifacts)
            .find(|a| a.project_id == project_id)
            .map(|a| (a.id.clone(), a.current_version));
        if newest.is_some() && newest != self.workspace.shown_result {
            if let Some((id, _)) = &newest {
                self.open_artifact(id);
            }
            self.workspace.shown_result = newest;
        }
        self.workspace.run = self.engine.project_run(&project_id);
        self.workspace.run_target = if is_code {
            self.engine.run_target(&project_id).ok().flatten()
        } else {
            None
        };
        self.drop_stale_web();
        if self.workspace.tab == ResultTab::Files {
            self.load_project_files(&project_id);
        }
        Ok(())
    }

    fn load_project_files(&mut self, project_id: &str) {
        let project_id = project_id.to_owned();
        let query = SnapshotQuery::ProjectFiles {
            project_id: project_id.clone(),
        };
        match snapshot!(self, query, ProjectFiles) {
            Ok(files) => {
                self.workspace.files = files;
                self.workspace.files_error = None;
            }
            Err(error) => {
                self.workspace.files = ProjectFilesSnapshot::default();
                self.workspace.files_error = Some(error.user_message().to_owned());
            }
        }
        // Shows what the crew just changed in the open file.
        if let Some(open) = self.workspace.file.take() {
            let query = SnapshotQuery::ProjectFile {
                project_id,
                path: open.path,
            };
            self.workspace.file = snapshot!(self, query, ProjectFile).ok();
        }
    }

    pub fn show_result_tab(&mut self, tab: ResultTab) {
        self.workspace.tab = tab;
        self.refresh_organization();
    }

    pub fn open_project_file(&mut self, path: &str) {
        let Some(project_id) = self.organization.project_id.clone() else {
            return;
        };
        let query = SnapshotQuery::ProjectFile {
            project_id,
            path: path.to_owned(),
        };
        match snapshot!(self, query, ProjectFile) {
            Ok(file) => self.workspace.file = Some(file),
            Err(error) => self.status_banner = Some(error.user_message().to_owned()),
        }
    }

    /// Starts the command shown on the page.
    pub fn run_project(&mut self) -> bool {
        let (Some(project_id), Some(RunTarget::Command { command, .. })) = (
            self.organization.project_id.clone(),
            self.workspace.run_target.clone(),
        ) else {
            return false;
        };
        let started = {
            let _runtime = self.runtime.enter();
            self.engine.start_project_run(&project_id, &command)
        };
        self.refresh_organization();
        if let Err(error) = &started {
            self.status_banner = Some(error.user_message().to_owned());
        }
        started.is_ok()
    }

    pub fn stop_project(&mut self) {
        if let Some(project_id) = &self.organization.project_id {
            self.engine.stop_project_run(project_id);
        }
    }

    /// Shows the running program, or the project's page, inside Nomi.
    pub fn show_site(&mut self) {
        let running = self.workspace.run.as_ref().and_then(|r| r.address.clone());
        self.workspace.web = match (running, &self.workspace.run_target) {
            (Some(address), _) => Some(WebTarget::Address(address)),
            (None, Some(RunTarget::Page(page))) => page.parent().map(|folder| WebTarget::Page {
                folder: folder.to_owned(),
            }),
            _ => None,
        };
    }

    pub fn show_media(&mut self) {
        let Some(file) = self.playable_file() else {
            return;
        };
        let open = self.organization.artifact.as_ref();
        self.workspace.playing =
            open.map(|open| (open.artifact.id.clone(), open.artifact.current_version));
        let video = open.is_some_and(|open| open.preview.media_type.starts_with("video/"));
        self.workspace.web = Some(WebTarget::Media { file, video });
    }

    /// Closes what is shown when it stopped, was removed, or another file took its place.
    fn drop_stale_web(&mut self) {
        let current = match &self.workspace.web {
            None => return,
            Some(WebTarget::Address(address)) => {
                let run = self.workspace.run.as_ref();
                run.and_then(|run| run.address.as_ref()) == Some(address)
            }
            Some(WebTarget::Page { folder }) => matches!(
                &self.workspace.run_target,
                Some(RunTarget::Page(page)) if page.parent() == Some(folder)
            ),
            Some(WebTarget::Media { .. }) => {
                let open = self.organization.artifact.as_ref();
                self.workspace.playing
                    == open.map(|open| (open.artifact.id.clone(), open.artifact.current_version))
            }
        };
        if !current {
            self.workspace.web = None;
        }
    }

    /// The system draws the web view above everything else, so it hides for other layers.
    pub fn web_is_on_top(&self) -> bool {
        self.workspace.web.is_some()
            && self.active_page == NavPage::Project
            && self.workspace.tab == ResultTab::Preview
            && self.organization.error.is_none()
            && self.organization.dialog.is_none()
            && !self.command_palette_open
            && !self.model_picker_open
            && !self.profile.editing
            && self.profile.legal_modal.is_none()
    }

    /// Loads new console lines of the open project. Says whether there were any.
    pub fn poll_project_run(&mut self) -> bool {
        let Some(project_id) = &self.organization.project_id else {
            return false;
        };
        if self.active_page != NavPage::Project
            || self.engine.project_run_revision(project_id)
                == self.workspace.run.as_ref().map(|run| run.revision)
        {
            return false;
        }
        self.workspace.run = self.engine.project_run(project_id);
        self.drop_stale_web();
        true
    }

    /// Asks for something in the open project. Nothing runs until the plan is started.
    pub fn ask_project(&mut self, text: &str) -> bool {
        let Some(project_id) = self.organization.project_id.clone() else {
            return false;
        };
        if text.trim().is_empty() {
            return false;
        }
        self.dispatch(Command::ProposeWork {
            project_id,
            instruction: text.trim().into(),
        })
        .is_ok()
    }

    pub fn act_on_plan(&mut self, plan_id: &str, action: PlanAction) -> bool {
        let task_id = plan_id.to_owned();
        self.dispatch(match action {
            PlanAction::Start => Command::StartTaskPlan { task_id },
            PlanAction::Stop => Command::SetTaskStatus {
                task_id,
                status: TaskStatus::Cancelled,
            },
            PlanAction::Continue => Command::ResumeTaskPlan { task_id },
        })
        .is_ok()
    }

    /// The plan whose steps can still change.
    pub fn open_draft(&self) -> Option<&PlanDetail> {
        let is_draft = |plan: &&PlanDetail| plan.plan.status == TaskStatus::Pending;
        self.workspace.plans.iter().rev().find(is_draft)
    }

    pub fn remove_plan_step(&mut self, plan_id: &str, step: usize) -> bool {
        self.change_plan(plan_id, |plan| {
            plan.without_step(&format!("step-{}", step + 1))
        })
    }

    pub fn add_plan_step(&mut self, plan_id: &str, title: &str) -> bool {
        !title.trim().is_empty() && self.change_plan(plan_id, |plan| plan.with_step(title))
    }

    fn change_plan(
        &mut self,
        plan_id: &str,
        change: impl FnOnce(TaskPlanDraft) -> TaskPlanDraft,
    ) -> bool {
        let Some(plan) = self.workspace.plans.iter().find(|p| p.plan.id == plan_id) else {
            return false;
        };
        let plan = change(plan.repeat_draft());
        self.dispatch(Command::UpdateTaskPlan {
            task_id: plan_id.to_owned(),
            plan,
        })
        .is_ok()
    }

    /// The crew member whose step stopped, so a person can give them another model.
    pub fn stuck_agent(plan: &PlanDetail) -> Option<&str> {
        let step = plan
            .steps
            .iter()
            .find(|s| s.task.status == TaskStatus::Failed)?;
        let assignee = step.task.assignee.as_ref()?;
        (assignee.participant_kind == ParticipantKind::Agent)
            .then_some(assignee.participant_id.as_str())
    }
}

#[cfg(test)]
#[path = "workspace_tests.rs"]
mod tests;
