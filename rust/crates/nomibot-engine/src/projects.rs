//! The folder a project's crew works in. See ADR 0025.

use crate::reference::CODE_CREW;
use crate::NomiBotEngine;
use nomibot_core::*;
use nomibot_storage::now_ms;
use std::path::{Component, Path, PathBuf};

fn refuse(message: &str) -> CoreError {
    CoreError::validation(Some("folder"), message)
}

/// Keeps agents away from the whole disk, the whole home folder, hidden settings
/// such as `.ssh`, and Nomi's own data. Both folders must have no links in them.
fn check_folder(folder: &Path, home: Option<&Path>, data_dir: &Path) -> Result<(), CoreError> {
    let hidden = |path: &Path| {
        path.components().any(|part| match part {
            Component::Normal(name) => name.to_string_lossy().starts_with('.'),
            _ => false,
        })
    };
    if folder.parent().is_none() || home.is_some_and(|home| home.starts_with(folder)) {
        return Err(refuse(
            "That folder holds too much. Choose a folder made for this project.",
        ));
    }
    if home.is_some_and(|home| folder.strip_prefix(home).is_ok_and(hidden)) {
        return Err(refuse(
            "Hidden folders can hold passwords and settings. Choose another folder.",
        ));
    }
    if folder.starts_with(data_dir) || data_dir.starts_with(folder) {
        return Err(refuse(
            "Nomi keeps its own data there. Choose another folder.",
        ));
    }
    Ok(())
}

fn folder_name(project: &str) -> String {
    let words: Vec<String> = project
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    let name: String = words.join("-").chars().take(60).collect();
    if name.is_empty() {
        "project".into()
    } else {
        name
    }
}

/// Makes an empty folder that nothing else uses.
fn make_folder(parent: &Path, name: &str) -> Result<PathBuf, CoreError> {
    for number in 1..1_000 {
        let folder = parent.join(if number == 1 {
            name.to_owned()
        } else {
            format!("{name}-{number}")
        });
        match std::fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => break,
        }
    }
    Err(refuse("The project folder could not be made there."))
}

impl NomiBotEngine {
    pub(crate) fn start_project(
        &self,
        draft: &ProjectDraft,
    ) -> Result<(Project, DomainEventEnvelope), CoreError> {
        let (folder, made) = self.prepare_folder(draft)?;
        let result = match folder.to_str() {
            Some(path) => self.storage.start_project(draft, path, now_ms()),
            None => Err(refuse("That folder's name can't be read. Rename it first.")),
        };
        if result.is_err() && made {
            // Only ever removes the empty folder made a moment ago.
            let _ = std::fs::remove_dir(&folder);
        }
        result
    }

    /// Tells the crew what the project is for, and adds the crew that suits its type.
    pub(crate) fn staff_project(&self, project: &Project) -> Result<(), CoreError> {
        if !project.description.trim().is_empty() {
            let (_, event) = self.storage.update_project_context(
                &project.id,
                project.context_revision,
                &project.description,
                now_ms(),
            )?;
            self.publish_event(event);
        }
        match project.kind {
            Some(kind) if kind.is_code() => {
                self.install_crew(&project.id, crate::reference::CATALOG, CODE_CREW)?;
                self.install_reviewer(&project.id)
            }
            Some(_) => self.install_studio_crew(&project.id),
            None => Ok(()),
        }
    }

    /// The folder without links, and whether it was made just now.
    fn prepare_folder(&self, draft: &ProjectDraft) -> Result<(PathBuf, bool), CoreError> {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .and_then(|home| Path::new(&home).canonicalize().ok());
        let data_dir = self
            .config
            .data_dir
            .canonicalize()
            .unwrap_or_else(|_| self.config.data_dir.clone());
        let check = |folder: &Path| check_folder(folder, home.as_deref(), &data_dir);
        let cannot_make = |_| refuse("The project folder could not be made there.");
        match &draft.folder {
            ProjectFolder::Existing { path } => {
                let folder = Path::new(path)
                    .canonicalize()
                    .ok()
                    .filter(|folder| folder.is_dir())
                    .ok_or_else(|| refuse("That folder could not be found."))?;
                check(&folder)?;
                Ok((folder, false))
            }
            ProjectFolder::New { parent } => {
                let name = folder_name(&draft.name);
                let parent = match parent {
                    Some(parent) => {
                        let parent = Path::new(parent);
                        // Once before anything is made, and once with links followed.
                        check(&parent.join(&name))?;
                        std::fs::create_dir_all(parent).map_err(cannot_make)?;
                        let parent = parent.canonicalize().map_err(cannot_make)?;
                        check(&parent.join(&name))?;
                        parent
                    }
                    None => {
                        let parent = data_dir.join("projects");
                        std::fs::create_dir_all(&parent).map_err(cannot_make)?;
                        parent
                    }
                };
                Ok((make_folder(&parent, &name)?, true))
            }
        }
    }

    /// Puts the agent in the project's folder and says what kind of project it is.
    /// Projects without a folder keep using each agent's own.
    pub(crate) fn enter_project_folder(
        &self,
        project_id: &str,
        agent: &mut AgentProfile,
    ) -> Result<String, CoreError> {
        let Some(project) = self.storage.get_project(project_id)? else {
            return Ok(String::new());
        };
        let Some(folder) = project.folder else {
            return Ok(String::new());
        };
        let path = Path::new(&folder);
        // Compared again in case the folder was replaced with a link since.
        if !path.is_dir() || path.canonicalize().ok().as_deref() != Some(path) {
            return Err(CoreError::runtime(
                "The project folder could not be found. Put it back where it was, then try again.",
                false,
            ));
        }
        agent.workspace_dir = folder;
        let kind = project
            .kind
            .map(|kind| format!("This is a {} project. ", kind.label()))
            .unwrap_or_default();
        Ok(format!(
            "\n\n{kind}You are in the project folder, which the whole crew shares. \
             Look at the files that are already there before you change them."
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_that_hold_too_much_or_secrets_are_refused() {
        let home = Path::new("/Users/sari");
        let data = Path::new("/Users/sari/.nomibot");
        let check = |path: &str| check_folder(Path::new(path), Some(home), data);
        for bad in [
            "/",
            "/Users",
            "/Users/sari",
            "/Users/sari/.ssh",
            "/Users/sari/work/.config/app",
            "/Users/sari/.nomibot/workspaces",
        ] {
            assert!(check(bad).is_err(), "{bad}");
        }
        for good in [
            "/Users/sari/Projects/game",
            "/Users/sari/game",
            "/Volumes/Work/game",
        ] {
            assert!(check(good).is_ok(), "{good}");
        }
    }

    #[test]
    fn folder_names_are_plain_in_any_language() {
        assert_eq!(folder_name("Coffee Catch!"), "coffee-catch");
        assert_eq!(folder_name("../../etc"), "etc");
        assert_eq!(folder_name("Café 店"), "café-店");
        assert_eq!(folder_name("..."), "project");
        assert_eq!(folder_name(&"é".repeat(100)).chars().count(), 60);
    }
}
