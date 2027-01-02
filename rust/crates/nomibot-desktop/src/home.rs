//! What the start page shows: work from every organization, what needs a person first.

use crate::organization::OrganizationTab;
use crate::projects::questions;
use crate::state::{DesktopAppState, NavPage};
use nomibot_core::*;

const RECENT: usize = 3;

pub struct HomeDecision {
    pub organization_id: String,
    pub project: String,
    pub decision: PendingDecision,
}

#[derive(Clone)]
pub struct HomePlan {
    pub organization_id: String,
    pub project_id: String,
    pub project: String,
    pub id: String,
    pub title: String,
    pub updated_at_ms: u64,
}

#[derive(Clone)]
pub struct HomeFile {
    pub organization_id: String,
    pub project: String,
    pub item: Artifact,
}

/// The last run of a workflow that needs a person.
#[derive(Clone)]
pub struct HomeWorkflow {
    pub id: String,
    pub name: String,
    pub started_at_ms: u64,
}

#[derive(Default)]
pub struct HomeState {
    /// Oldest first, so nothing waits forever.
    pub decisions: Vec<HomeDecision>,
    pub chats: Vec<ChatApproval>,
    pub workflows: Vec<HomeWorkflow>,
    /// Scheduled workflows that did not finish. Nobody was watching them.
    pub missed: Vec<HomeWorkflow>,
    pub running: Vec<HomePlan>,
    pub failed: Vec<HomePlan>,
    pub finished: Vec<HomePlan>,
    pub files: Vec<HomeFile>,
    /// Why the page could not load.
    pub error: Option<String>,
}

impl HomeState {
    pub fn is_empty(&self) -> bool {
        self.decisions.is_empty()
            && self.chats.is_empty()
            && self.workflows.is_empty()
            && self.missed.is_empty()
            && self.running.is_empty()
            && self.failed.is_empty()
            && self.finished.is_empty()
            && self.files.is_empty()
    }
}

impl DesktopAppState {
    pub fn open_home(&mut self) {
        self.go_to(NavPage::Home);
    }

    /// Reloads the start page. Does nothing while another page is open.
    pub fn refresh_home(&mut self) {
        if self.active_page != NavPage::Home {
            return;
        }
        match self.load_home() {
            Ok(home) => self.home = home,
            Err(error) => self.home.error = Some(error.user_message().to_owned()),
        }
    }

    fn load_home(&self) -> Result<HomeState, CoreError> {
        let mut home = HomeState {
            chats: self.engine.storage.pending_chat_approvals()?,
            ..HomeState::default()
        };
        let workflows = self.engine.storage.list_workflows()?;
        // Oldest first, like everything else that waits.
        for run in self.engine.storage.last_workflow_runs()?.into_iter().rev() {
            let Some(graph) = workflows.iter().find(|w| w.id == run.workflow_id) else {
                continue;
            };
            let list = match run.status.as_str() {
                "awaiting_approval" => &mut home.workflows,
                "failed" | "interrupted" | "loop_limit_reached" if graph.schedule.is_some() => {
                    &mut home.missed
                }
                _ => continue,
            };
            list.push(HomeWorkflow {
                id: run.workflow_id,
                name: graph.name.clone(),
                started_at_ms: run.started_at_ms,
            });
        }
        for organization in self.engine.storage.list_organizations()? {
            let organization_id = organization.id;
            let query = SnapshotQuery::OrganizationOverview {
                organization_id: organization_id.clone(),
            };
            let SnapshotData::OrganizationOverview(overview) =
                self.engine.query_snapshot(query)?.data
            else {
                return Err(CoreError::runtime("Could not load your work.", true));
            };
            let project = |id: &str| {
                overview
                    .projects
                    .iter()
                    .find(|p| p.project.id == id)
                    .map(|p| p.project.name.clone())
                    .unwrap_or_default()
            };
            home.decisions
                .extend(questions(&overview).map(|decision| HomeDecision {
                    organization_id: organization_id.clone(),
                    project: project(&decision.project_id),
                    decision: decision.clone(),
                }));
            home.files
                .extend(overview.artifacts.iter().map(|item| HomeFile {
                    organization_id: organization_id.clone(),
                    project: project(&item.project_id),
                    item: item.clone(),
                }));
            for plan in overview.projects.iter().flat_map(|p| &p.plans) {
                let list = match plan.status {
                    TaskStatus::InProgress => &mut home.running,
                    TaskStatus::Failed => &mut home.failed,
                    TaskStatus::Succeeded => &mut home.finished,
                    TaskStatus::Pending | TaskStatus::Cancelled => continue,
                };
                list.push(HomePlan {
                    organization_id: organization_id.clone(),
                    project_id: plan.project_id.clone(),
                    project: project(&plan.project_id),
                    id: plan.id.clone(),
                    title: plan.title.clone(),
                    updated_at_ms: plan.updated_at_ms,
                });
            }
        }
        home.decisions.sort_by_key(|d| d.decision.requested_at_ms);
        for list in [&mut home.running, &mut home.failed, &mut home.finished] {
            list.sort_by_key(|p| std::cmp::Reverse(p.updated_at_ms));
        }
        home.files
            .sort_by_key(|f| std::cmp::Reverse(f.item.updated_at_ms));
        home.failed.truncate(RECENT);
        home.finished.truncate(RECENT);
        home.files.truncate(RECENT);
        Ok(home)
    }

    pub fn show_file(&mut self, organization_id: &str, artifact_id: &str) {
        self.show_organization(organization_id);
        let overview = self.organization.overview.iter();
        let project_id = overview
            .flat_map(|o| &o.artifacts)
            .find(|a| a.id == artifact_id)
            .map(|a| a.project_id.clone());
        if let Some(id) = project_id.filter(|id| self.has_own_page(id)) {
            self.open_project(&id);
        }
        self.open_artifact(artifact_id);
    }

    pub fn show_plan(&mut self, organization_id: &str, project_id: &str, plan_id: &str) {
        self.show_organization(organization_id);
        if self.has_own_page(project_id) {
            self.open_project(project_id);
            return;
        }
        self.select_project(project_id);
        self.organization.tab = OrganizationTab::Work;
        self.open_plan(plan_id);
    }

    /// Projects with a type open on their own page, with the chat beside the result.
    fn has_own_page(&self, project_id: &str) -> bool {
        let overview = self.organization.overview.iter();
        overview
            .flat_map(|o| &o.projects)
            .any(|p| p.project.id == project_id && p.project.kind.is_some())
    }

    pub(crate) fn show_organization(&mut self, id: &str) {
        self.active_page = NavPage::Organization;
        if self.organization.selected_id.as_deref() == Some(id) {
            self.close_organization_details();
            self.refresh_organization();
        } else {
            self.select_organization(id);
        }
    }

    /// Opens the conversation where someone asked for approval.
    pub fn show_chat(&mut self, chat: &ChatApproval) {
        let is_room = self
            .overview
            .iter()
            .flat_map(|o| &o.channels)
            .any(|c| c.id == chat.conversation_id);
        self.reset_chat_pagination();
        if is_room {
            self.selected_channel_id = Some(chat.conversation_id.clone());
            self.go_to(NavPage::Channels);
        } else {
            self.selected_agent_id = chat.agent_id.clone();
            self.selected_thread_id = Some(chat.thread_id.clone());
            self.go_to(NavPage::Chats);
        }
    }
}

#[cfg(test)]
#[path = "home_tests.rs"]
mod tests;
