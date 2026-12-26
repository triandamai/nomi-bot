//! Making a project: what kind it is, what it should be, and where its files live.

use crate::organization::OrganizationTab;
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

pub struct NewProjectState {
    pub kind: ProjectKind,
    pub use_existing: bool,
    /// Where a new folder is made. Without one, Nomi keeps it with its data.
    pub parent: Option<String>,
    pub existing: Option<String>,
}

impl Default for NewProjectState {
    fn default() -> Self {
        Self {
            kind: ProjectKind::Game,
            use_existing: false,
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
        self.new_project = NewProjectState::default();
        self.go_to(NavPage::NewProject);
    }

    /// Uses the folder a person picked for whichever choice is selected.
    pub fn choose_project_folder(&mut self, folder: PathBuf) {
        let folder = Some(folder.to_string_lossy().into_owned());
        if self.new_project.use_existing {
            self.new_project.existing = folder;
        } else {
            self.new_project.parent = folder;
        }
    }

    /// Creates the project and opens it where its work starts.
    pub fn submit_new_project(&mut self, name: &str, about: &str) -> bool {
        let form = &self.new_project;
        let kind = form.kind;
        let folder = match (form.use_existing, &form.existing) {
            (true, None) => {
                self.status_banner = Some("Choose a folder first.".into());
                return false;
            }
            (true, Some(path)) => ProjectFolder::Existing { path: path.clone() },
            (false, _) => ProjectFolder::New {
                parent: form.parent.clone(),
            },
        };
        if name.trim().is_empty() {
            self.status_banner = Some("Give your project a name.".into());
            return false;
        }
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
                _ => return false,
            },
        };
        let command = Command::StartProject {
            draft: ProjectDraft {
                organization_id: organization_id.clone(),
                department_id: None,
                name: name.trim().into(),
                description: about.trim().into(),
                kind: Some(kind),
                folder,
            },
        };
        let Ok(CommandOutcome {
            result: CommandResult::Created { id },
            ..
        }) = self.dispatch(command)
        else {
            return false;
        };
        self.new_project = NewProjectState::default();
        self.organization.selected_id = Some(organization_id);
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
        self.toast_message = Some("Project created".into());
        true
    }
}

#[cfg(test)]
#[path = "new_project_tests.rs"]
mod tests;
