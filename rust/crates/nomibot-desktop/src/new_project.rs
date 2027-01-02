//! Making a project from one request. Its type, name, and folder choose themselves unless a person
//! wants something else.

use crate::state::{DesktopAppState, NavPage};
use nomibot_core::*;
use nomibot_engine::{ProjectRequest, StartedProject};
use std::path::{Path, PathBuf};
use tokio::task::JoinHandle;

pub const CODE_KINDS: [(ProjectKind, &str); 4] = [
    (ProjectKind::Game, "Game"),
    (ProjectKind::App, "App"),
    (ProjectKind::Website, "Website"),
    (ProjectKind::Software, "Other code"),
];

pub const CREATIVE_KINDS: [(ProjectKind, &str); 4] = [
    (ProjectKind::Presentation, "Presentation"),
    (ProjectKind::Video, "Video"),
    (ProjectKind::Design, "Design"),
    (ProjectKind::Document, "Document"),
];

pub fn kind_name(kind: ProjectKind) -> &'static str {
    let mut all = CODE_KINDS.iter().chain(&CREATIVE_KINDS);
    all.find(|(known, _)| *known == kind).map_or("Project", |(_, name)| name)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilesFrom {
    NewFolder,
    ExistingFolder,
    Repository,
}

/// Which optional choice is open under the message box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartChoice {
    Kind,
    Folder,
}

pub type Beginning = JoinHandle<Result<StartedProject, CoreError>>;

pub struct NewProjectState {
    /// Chosen from the request when a person leaves it.
    pub kind: Option<ProjectKind>,
    pub open: Option<StartChoice>,
    pub files: FilesFrom,
    pub repository: String,
    /// Copying a repository can take minutes.
    pub creating: bool,
    /// The page the request was sent from.
    pub sent_from: Option<NavPage>,
    /// Where a new folder is made. Without one, Nomi keeps it with its data.
    pub parent: Option<String>,
    pub existing: Option<String>,
}

impl Default for NewProjectState {
    fn default() -> Self {
        Self {
            kind: None,
            open: None,
            files: FilesFrom::NewFolder,
            repository: String::new(),
            creating: false,
            sent_from: None,
            parent: home_folder().map(|home| home.join("Nomi").to_string_lossy().into_owned()),
            existing: None,
        }
    }
}

pub fn home_folder() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Shows a path inside the home folder as `~/…`.
pub fn short_path(path: &str, home: Option<&Path>) -> String {
    match home.and_then(|home| Path::new(path).strip_prefix(home).ok()) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.to_owned(),
    }
}

impl DesktopAppState {
    pub fn open_new_project(&mut self) {
        if !self.new_project.creating {
            self.new_project = NewProjectState::default();
        }
        self.go_to(NavPage::NewProject);
    }

    /// Uses the folder a person picked for whichever choice is selected.
    pub fn choose_project_folder(&mut self, folder: PathBuf) {
        let folder = Some(folder.to_string_lossy().into_owned());
        if self.new_project.files == FilesFrom::ExistingFolder {
            self.new_project.existing = folder;
        } else {
            self.new_project.parent = folder;
        }
    }

    /// Starts creating in the background. Says what is missing when it can't.
    pub fn start_new_project(&mut self, name: &str, about: &str) -> Option<Beginning> {
        let form = &self.new_project;
        if form.creating {
            return None;
        }
        let missing = match form.files {
            _ if name.trim().is_empty() && about.trim().is_empty() => Some("Say what you need first."),
            FilesFrom::ExistingFolder if form.existing.is_none() => Some("Choose a folder first."),
            FilesFrom::Repository if form.repository.trim().is_empty() => {
                Some("Paste the address of your repository.")
            }
            _ => None,
        };
        if let Some(missing) = missing {
            self.status_banner = Some(missing.into());
            return None;
        }
        let parent = form.parent.clone();
        let folder = match form.files {
            FilesFrom::NewFolder => ProjectFolder::New { parent },
            FilesFrom::ExistingFolder => ProjectFolder::Existing {
                path: form.existing.clone().unwrap_or_default(),
            },
            FilesFrom::Repository => ProjectFolder::Repository {
                url: form.repository.trim().into(),
                parent,
            },
        };
        let kind = form.kind;
        self.refresh_organization();
        let organization_id = match self.organization.selected_id.clone() {
            Some(id) => id,
            // A first project should not need a lesson about organizations.
            None => match self.dispatch(Command::CreateOrganization {
                name: "My organization".into(),
            }) {
                Ok(CommandOutcome {
                    result: CommandResult::Created { id },
                    ..
                }) => id,
                _ => return None,
            },
        };
        let ask = ProjectRequest {
            organization_id,
            name: name.trim().into(),
            request: about.trim().into(),
            kind,
            folder,
        };
        let engine = self.engine.clone();
        self.new_project.creating = true;
        self.new_project.sent_from = Some(self.active_page);
        self.status_banner = None;
        Some(
            self.runtime
                .spawn(async move { engine.begin_project(ask).await }),
        )
    }

    /// Opens the finished project where its work starts. Returns whether it is now on screen.
    pub fn finish_new_project(&mut self, result: Result<StartedProject, CoreError>) -> bool {
        self.new_project.creating = false;
        self.settle(&result);
        let Ok(StartedProject {
            project_id: id,
            problem,
        }) = result
        else {
            return false;
        };
        let sent_from = std::mem::take(&mut self.new_project).sent_from;
        self.toast_message = Some("Project created".into());
        let problem = problem.map(|error| error.user_message().to_owned());
        self.status_banner = problem.clone();
        // Someone who moved on to another page stays there.
        if sent_from != Some(self.active_page) {
            return false;
        }
        let Ok(Some(project)) = self.engine.storage.get_project(&id) else {
            return false;
        };
        self.organization.selected_id = Some(project.organization_id);
        // Studio, when opened later, starts on the same kind of file.
        self.organization.studio_kind = match project.kind {
            Some(ProjectKind::Presentation) => Some(ArtifactKind::Presentation),
            Some(ProjectKind::Video) => Some(ArtifactKind::Video),
            Some(ProjectKind::Design) => Some(ArtifactKind::Image),
            Some(ProjectKind::Document) => Some(ArtifactKind::Document),
            _ => None,
        };
        self.open_project(&id);
        self.status_banner = problem;
        true
    }
}

#[cfg(test)]
#[path = "new_project_tests.rs"]
mod tests;
