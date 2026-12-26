//! Making a project: what kind it is, what it should be, and where its files live.

use crate::organization::OrganizationTab;
use crate::new_crew::Creation;
use crate::state::{DesktopAppState, NavPage};
use nomibot_core::*;
use std::path::{Path, PathBuf};

pub const CODE_KINDS: [(ProjectKind, &str); 4] = [
    (ProjectKind::Game, "Game"),
    (ProjectKind::App, "App"),
    (ProjectKind::Website, "Website"),
    (ProjectKind::Software, "Something else"),
];

pub const CREATIVE_KINDS: [(ProjectKind, &str); 4] = [
    (ProjectKind::Presentation, "Presentation"),
    (ProjectKind::Video, "Video"),
    (ProjectKind::Design, "Design"),
    (ProjectKind::Document, "Document"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilesFrom {
    NewFolder,
    ExistingFolder,
    Repository,
}

pub struct NewProjectState {
    pub kind: ProjectKind,
    pub files: FilesFrom,
    pub repository: String,
    /// Copying a repository can take minutes.
    pub creating: bool,
    /// Where a new folder is made. Without one, Nomi keeps it with its data.
    pub parent: Option<String>,
    pub existing: Option<String>,
}

impl Default for NewProjectState {
    fn default() -> Self {
        Self {
            kind: ProjectKind::Game,
            files: FilesFrom::NewFolder,
            repository: String::new(),
            creating: false,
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
    pub fn start_new_project(&mut self, name: &str, about: &str) -> Option<Creation> {
        let form = &self.new_project;
        if form.creating {
            return None;
        }
        let missing = match form.files {
            _ if name.trim().is_empty() => Some("Give your project a name."),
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
        let envelope = self.envelope(Command::StartProject {
            draft: ProjectDraft {
                organization_id,
                department_id: None,
                name: name.trim().into(),
                description: about.trim().into(),
                kind: Some(kind),
                folder,
            },
        });
        let engine = self.engine.clone();
        self.new_project.creating = true;
        self.status_banner = None;
        Some(
            self.runtime
                .spawn(async move { engine.dispatch_command(envelope).await }),
        )
    }

    /// Opens the finished project where its work starts. Returns whether it is now on screen.
    pub fn finish_new_project(&mut self, result: Result<CommandOutcome, CoreError>) -> bool {
        self.new_project.creating = false;
        self.settle(&result);
        let Ok(CommandOutcome {
            result: CommandResult::Created { id },
            ..
        }) = result
        else {
            return false;
        };
        self.new_project = NewProjectState::default();
        self.toast_message = Some("Project created".into());
        // Someone who moved on to another page stays there.
        if self.active_page != NavPage::NewProject {
            return false;
        }
        let Ok(Some(project)) = self.engine.storage.get_project(&id) else {
            return false;
        };
        let kind = project.kind.unwrap_or(ProjectKind::Software);
        self.organization.selected_id = Some(project.organization_id);
        self.organization.project_id = Some(id);
        self.organization.studio_kind = match kind {
            ProjectKind::Presentation => Some(ArtifactKind::Presentation),
            ProjectKind::Video => Some(ArtifactKind::Video),
            ProjectKind::Design => Some(ArtifactKind::Image),
            ProjectKind::Document => Some(ArtifactKind::Document),
            _ => None,
        };
        self.close_organization_details();
        self.open_organization(if kind.is_code() {
            OrganizationTab::Work
        } else {
            OrganizationTab::Studio
        });
        true
    }
}

#[cfg(test)]
#[path = "new_project_tests.rs"]
mod tests;
