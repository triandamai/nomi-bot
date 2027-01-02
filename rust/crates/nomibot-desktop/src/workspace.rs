//! One open project: chat on the left, its result on the right. The chat is the project's plans:
//! each request, who does what, and what they answered.

use crate::organization::snapshot;
use crate::state::{DesktopAppState, NavPage};
use crate::web_view::WebTarget;
use std::path::PathBuf;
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
    /// The one crew member messages go to. Everyone, when empty.
    pub asking: Option<String>,
    /// Whether the list of whom to ask is open.
    pub choosing: bool,
    /// The file a person is asking to change, while they write what.
    pub changing: Option<String>,
    /// Long answers a person opened, by step.
    pub opened_answers: std::collections::HashSet<String>,
    /// A plan before the first change to it.
    original_plan: Option<(String, TaskPlanDraft)>,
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

/// What a person should know about the newest work, next to the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultStatus {
    WaitingForYou,
    Working,
    Paused,
    Stopped,
    Done,
}

/// A step's state in one word, and the state that gives its color.
pub fn step_label(step: &PlanStepView) -> (&'static str, TaskStatus) {
    match step.task.status {
        TaskStatus::Succeeded => ("Done", TaskStatus::Succeeded),
        TaskStatus::InProgress => ("Working", TaskStatus::InProgress),
        TaskStatus::Failed => ("Stopped", TaskStatus::Failed),
        TaskStatus::Cancelled if !step.attempts.is_empty() => ("Stopped", TaskStatus::Cancelled),
        // Stopping a plan also cancels the steps nobody had begun.
        TaskStatus::Cancelled | TaskStatus::Pending => ("Next", TaskStatus::Pending),
    }
}

/// The beginning of an answer that is too long for the chat, or nothing when it fits.
pub fn short_answer(text: &str) -> Option<String> {
    const MAX_CHARS: usize = 600;
    const MAX_LINES: usize = 12;
    let text = text.trim();
    let lines: Vec<&str> = text.lines().take(MAX_LINES).collect();
    let short: String = lines.join("\n").chars().take(MAX_CHARS).collect();
    (short.len() < text.len()).then(|| format!("{}…", short.trim_end()))
}

/// What Nomi says about a plan.
pub fn plan_message(plan: &PlanDetail) -> &'static str {
    match plan.plan.status {
        TaskStatus::Pending => "Here’s my plan. Change anything, then press Start.",
        TaskStatus::InProgress => "Your crew is on it. You can close this. I’ll tell you when you’re needed.",
        TaskStatus::Succeeded => "All steps are done.",
        TaskStatus::Failed => "What was finished is safe. What should we do?",
        TaskStatus::Cancelled => "Stopped. Nobody is working on this now, and what was finished is kept.",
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

    /// Who can be asked in the open project, by name.
    pub fn project_members(&self) -> Vec<CrewActivity> {
        let Some(project_id) = &self.organization.project_id else {
            return vec![];
        };
        let crew = self.organization.overview.iter().flat_map(|o| &o.crew);
        let mut members: Vec<_> = crew
            .filter(|member| member.project_ids.contains(project_id))
            .cloned()
            .collect();
        members.sort_by_key(|member| member.name.to_lowercase());
        members
    }

    /// The one crew member messages go to, while they are in the project.
    pub fn asked_member(&self) -> Option<CrewActivity> {
        let asking = self.workspace.asking.as_ref()?;
        let mut members = self.project_members().into_iter();
        members.find(|member| &member.agent_id == asking)
    }

    /// Sends the next messages to one crew member, or to everyone again.
    pub fn ask_only(&mut self, agent_id: Option<String>) {
        self.workspace.asking = agent_id;
        self.workspace.choosing = false;
    }

    /// Asks for something in the open project. The crew starts at once.
    pub fn ask_project(&mut self, text: &str) -> bool {
        let Some(project_id) = self.organization.project_id.clone() else {
            return false;
        };
        if text.trim().is_empty() {
            return false;
        }
        let instruction = text.trim().into();
        let asked = self.dispatch(match self.asked_member() {
            Some(member) => Command::AskCrewMember {
                project_id,
                agent_id: member.agent_id,
                instruction,
            },
            None => Command::AssignWork {
                project_id,
                instruction,
            },
        });
        let Ok(CommandOutcome {
            result: CommandResult::Created { id },
            ..
        }) = asked
        else {
            return false;
        };
        self.settle_replaced_reviews(&id);
        true
    }

    /// A version that is being replaced no longer waits for an answer.
    fn settle_replaced_reviews(&mut self, plan_id: &str) {
        let plan = self.workspace.plans.iter().find(|p| p.plan.id == plan_id);
        let replaced: Vec<String> = plan
            .iter()
            .flat_map(|plan| &plan.steps)
            .filter_map(|step| step.deliverable.as_ref()?.spec.revises_artifact_id.clone())
            .collect();
        for id in replaced {
            if let Some(review) = self.review_of(&id) {
                self.decide(&review, false);
            }
        }
    }

    fn review_of(&self, id: &str) -> Option<PendingDecision> {
        self.project_decisions().into_iter().find(|decision| {
            matches!(&decision.kind, DecisionKind::Artifact { artifact_id, .. } if artifact_id == id)
        })
    }

    /// Saving a file is the person's own decision to use it, so it needs no other press.
    pub fn save_open_artifact(&mut self) -> Option<(String, Vec<u8>)> {
        let open = self.organization.artifact.as_ref()?.artifact.id.clone();
        if let Some(review) = self.review_of(&open) {
            self.decide(&review, true);
        }
        self.export_open_artifact()
    }

    /// Requests in one folder take turns, so nobody overwrites someone else's work.
    pub fn waits_its_turn(&self, plan_id: &str) -> bool {
        let started = |plan: &&PlanDetail| plan.plan.status == TaskStatus::InProgress;
        let first = self.workspace.plans.iter().find(started);
        let this = self.workspace.plans.iter().find(|p| p.plan.id == plan_id);
        this.filter(started).is_some() && first.is_some_and(|first| first.plan.id != plan_id)
    }

    /// Gives a project made before folders existed the chosen folder, or a new one.
    pub fn set_project_folder(&mut self, chosen: Option<PathBuf>) -> bool {
        let Some(project_id) = self.organization.project_id.clone() else {
            return false;
        };
        let folder = match chosen {
            Some(path) => ProjectFolder::Existing {
                path: path.to_string_lossy().into_owned(),
            },
            None => ProjectFolder::New {
                parent: self.new_project.parent.clone(),
            },
        };
        self.dispatch(Command::SetProjectFolder { project_id, folder })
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
        let before = plan.repeat_draft();
        let plan = change(before.clone());
        let changed = self.update_plan(plan_id, plan);
        if changed && !self.can_undo_plan(plan_id) {
            self.workspace.original_plan = Some((plan_id.to_owned(), before));
        }
        changed
    }

    fn update_plan(&mut self, plan_id: &str, plan: TaskPlanDraft) -> bool {
        self.dispatch(Command::UpdateTaskPlan {
            task_id: plan_id.to_owned(),
            plan,
        })
        .is_ok()
    }

    pub fn can_undo_plan(&self, plan_id: &str) -> bool {
        matches!(&self.workspace.original_plan, Some((id, _)) if id == plan_id)
    }

    pub fn undo_plan_changes(&mut self, plan_id: &str) -> bool {
        let Some((id, plan)) = self.workspace.original_plan.clone() else {
            return false;
        };
        let undone = id == plan_id && self.update_plan(plan_id, plan);
        if undone {
            self.workspace.original_plan = None;
        }
        undone
    }

    /// Makes the same plan again. It waits when a person wants to change it first.
    pub fn copy_plan(&mut self, plan_id: &str, start: bool) -> bool {
        let Some(project_id) = self.organization.project_id.clone() else {
            return false;
        };
        let Some(plan) = self.workspace.plans.iter().find(|p| p.plan.id == plan_id) else {
            return false;
        };
        let plan = plan.repeat_draft();
        self.dispatch(Command::CreateTaskPlan {
            project_id,
            plan,
            start,
        })
        .is_ok()
    }

    /// Everything in the open project that waits for an answer.
    pub fn project_decisions(&self) -> Vec<PendingDecision> {
        let project_id = self.organization.project_id.as_ref();
        let overview = self.organization.overview.iter();
        overview
            .flat_map(|o| &o.decisions)
            .filter(|d| Some(&d.project_id) == project_id)
            .cloned()
            .collect()
    }

    /// What the crew cannot go on without. A finished file is no question: it can be saved, or
    /// changed with a message.
    pub fn open_questions(&self) -> Vec<PendingDecision> {
        let mut open = self.project_decisions();
        open.retain(|decision| !matches!(decision.kind, DecisionKind::Artifact { .. }));
        open
    }

    pub fn result_status(&self) -> Option<ResultStatus> {
        if !self.open_questions().is_empty() {
            return Some(ResultStatus::WaitingForYou);
        }
        // A new plan that waits does not change what the last work came to.
        let mut started = self.workspace.plans.iter().rev().map(|p| p.plan.status);
        match started.find(|status| *status != TaskStatus::Pending)? {
            TaskStatus::InProgress => Some(ResultStatus::Working),
            TaskStatus::Failed => Some(ResultStatus::Paused),
            TaskStatus::Cancelled => Some(ResultStatus::Stopped),
            TaskStatus::Succeeded => Some(ResultStatus::Done),
            TaskStatus::Pending => None,
        }
    }

    /// Sends what should change to the crew. The version it replaces is kept but declined.
    pub fn send_changes(&mut self, text: &str) -> bool {
        let Some(artifact_id) = self.workspace.changing.clone() else {
            return false;
        };
        if text.trim().is_empty() {
            return false;
        }
        let review = self.review_of(&artifact_id);
        if !self.request_changes(&artifact_id, text) {
            return false;
        }
        self.workspace.changing = None;
        if let Some(review) = review {
            self.decide(&review, false);
        }
        true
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

/// The role next to a name, when it says more than the name does.
pub fn role_tag(name: &str, title: &str) -> Option<String> {
    let title = title.trim();
    (!title.is_empty() && title != name).then(|| title.to_owned())
}

/// A plan of one step often has the request itself as its title, which is already in the chat.
pub fn step_title<'a>(plan: &PlanDetail, step: &'a PlanStepView) -> &'a str {
    if plan.steps.len() == 1 && step.task.title == plan.plan.title {
        "Do what you asked for"
    } else {
        &step.task.title
    }
}

#[cfg(test)]
#[path = "workspace_tests.rs"]
mod tests;
