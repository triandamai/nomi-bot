//! The folder a project's crew works in. See ADR 0025.

use crate::reference::CODE_CREW;
use crate::NomiBotEngine;
use nomibot_core::*;
use nomibot_storage::now_ms;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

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

pub(crate) const CLONE_PROTOCOLS: &str = "https:ssh";
const CLONE_LIMIT: std::time::Duration = std::time::Duration::from_secs(600);

/// Copies a repository with the person's own Git and its saved sign-ins. Nomi never sees them.
async fn clone_repository(url: &str, folder: &Path, protocols: &str) -> Result<(), CoreError> {
    let failed = |message: &str| Err(CoreError::runtime(message, true));
    let mut command = tokio::process::Command::new("git");
    command
        .args(["clone", "--quiet", "--no-recurse-submodules", "--", url])
        .arg(folder)
        .env("GIT_ALLOW_PROTOCOL", protocols)
        // Fail instead of waiting for an answer nobody can give.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    if std::env::var_os("GIT_SSH_COMMAND").is_none() {
        command.env("GIT_SSH_COMMAND", "ssh -oBatchMode=yes");
    }
    match tokio::time::timeout(CLONE_LIMIT, command.output()).await {
        Ok(Ok(output)) if output.status.success() => Ok(()),
        Ok(Ok(output)) => {
            let reason = String::from_utf8_lossy(&output.stderr);
            tracing::warn!("git clone failed: {}", mask_secrets_in_text(reason.trim()));
            failed("The repository could not be copied. Check the address, your connection, and that Git on this computer can open it.")
        }
        Ok(Err(_)) => failed("Git is needed for this. Install Git, then try again."),
        Err(_) => failed("The repository could not be copied within 10 minutes. Copy it yourself, then choose its folder."),
    }
}

/// What a person asked for on the start page. Only the request is needed.
pub struct ProjectRequest {
    pub organization_id: String,
    /// Chosen from the request when empty.
    pub name: String,
    pub request: String,
    /// Chosen from the request when a person did not.
    pub kind: Option<ProjectKind>,
    pub folder: ProjectFolder,
}

pub struct StartedProject {
    pub project_id: String,
    /// Why the crew could not begin, when the project itself was made.
    pub problem: Option<CoreError>,
}

/// A folder for a project, and what to do with it when the project can't be made.
struct Prepared {
    folder: PathBuf,
    made: bool,
}

impl Prepared {
    /// Removes only what was made a moment ago for this project.
    fn undo(&self) {
        if self.made {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }
}

impl NomiBotEngine {
    /// Makes a project from one request and puts its crew to work, with nothing more to press.
    pub async fn begin_project(self: &Arc<Self>, ask: ProjectRequest) -> Result<StartedProject, CoreError> {
        let request = ask.request.trim();
        if request.is_empty() && ask.name.trim().is_empty() {
            return Err(CoreError::validation(
                Some("request"),
                "Say what you need first.",
            ));
        }
        let kind = match ask.kind {
            Some(kind) => kind,
            None => self.choose_project_kind(request).await,
        };
        let name = match ask.name.trim() {
            "" => self.free_project_name(&ask.organization_id, request, &ask.folder)?,
            name => name.to_owned(),
        };
        let start = Command::StartProject {
            draft: ProjectDraft {
                organization_id: ask.organization_id,
                department_id: None,
                name,
                description: request.to_owned(),
                kind: Some(kind),
                folder: ask.folder,
            },
        };
        let CommandResult::Created { id } = self.dispatch_own(start).await? else {
            return Err(CoreError::runtime("The project could not be made.", true));
        };
        let problem = if request.is_empty() {
            None
        } else {
            self.dispatch_own(Command::AssignWork {
                project_id: id.clone(),
                instruction: request.to_owned(),
            })
            .await
            .err()
        };
        Ok(StartedProject {
            project_id: id,
            problem,
        })
    }

    async fn dispatch_own(self: &Arc<Self>, command: Command) -> Result<CommandResult, CoreError> {
        let envelope = CommandEnvelope {
            schema_version: CURRENT_COMMAND_SCHEMA_VERSION,
            command_id: uuid::Uuid::new_v4().to_string(),
            issued_at_ms: now_ms(),
            host_id: None,
            command,
        };
        self.dispatch_command(envelope)
            .await
            .map(|outcome| outcome.result)
    }

    /// The name people already use for the files, or one from the request, with a number when
    /// another project has it.
    fn free_project_name(
        &self,
        organization_id: &str,
        request: &str,
        folder: &ProjectFolder,
    ) -> Result<String, CoreError> {
        let known = match folder {
            ProjectFolder::Existing { path } => Path::new(path)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned()),
            ProjectFolder::Repository { url, .. } => {
                let last = url.trim().trim_end_matches('/').rsplit(['/', ':']).next();
                last.map(|name| name.trim_end_matches(".git").to_owned())
            }
            ProjectFolder::New { .. } => None,
        };
        let name = known
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| project_title(request));
        let projects = self.storage.list_projects(organization_id)?;
        let taken = |name: &str| projects.iter().any(|project| project.name == name);
        Ok((1..)
            .map(|number| match number {
                1 => name.clone(),
                _ => format!("{name} {number}"),
            })
            .find(|name| !taken(name))
            .unwrap_or(name.clone()))
    }

    pub(crate) async fn start_project(
        &self,
        draft: &ProjectDraft,
        protocols: &str,
    ) -> Result<(Project, DomainEventEnvelope), CoreError> {
        let taken = |project: &Project| project.name == draft.name;
        if self
            .storage
            .list_projects(&draft.organization_id)?
            .iter()
            .any(taken)
        {
            return Err(CoreError::validation(
                Some("name"),
                "A project with that name already exists.",
            ));
        }
        let prepared = self.prepare_folder(&draft.name, &draft.folder)?;
        let copied = match &draft.folder {
            ProjectFolder::Repository { url, .. } => {
                clone_repository(url, &prepared.folder, protocols).await
            }
            _ => Ok(()),
        };
        let result = copied.and_then(|()| match prepared.folder.to_str() {
            Some(path) => self.storage.start_project(draft, path, now_ms()),
            None => Err(refuse("That folder's name can't be read. Rename it first.")),
        });
        if result.is_err() {
            prepared.undo();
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

    /// Gives a project made before folders existed one to work in. What was made earlier stays
    /// where it is.
    pub(crate) fn set_project_folder(
        &self,
        project_id: &str,
        folder: &ProjectFolder,
    ) -> Result<DomainEventEnvelope, CoreError> {
        let project = self
            .storage
            .get_project(project_id)?
            .ok_or_else(|| CoreError::not_found("project", project_id, "Project not found."))?;
        self.storage.check_folder_can_be_set(project_id)?;
        let prepared = self.prepare_folder(&project.name, folder)?;
        let result = match prepared.folder.to_str() {
            Some(path) => self.storage.set_project_folder(project_id, path, now_ms()),
            None => Err(refuse("That folder's name can't be read. Rename it first.")),
        };
        if result.is_err() {
            prepared.undo();
        }
        result
    }

    /// Finds or makes the folder, without links in its path.
    fn prepare_folder(&self, name: &str, folder: &ProjectFolder) -> Result<Prepared, CoreError> {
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
        match folder {
            ProjectFolder::Existing { path } => {
                let folder = Path::new(path)
                    .canonicalize()
                    .ok()
                    .filter(|folder| folder.is_dir())
                    .ok_or_else(|| refuse("That folder could not be found."))?;
                check(&folder)?;
                Ok(Prepared {
                    folder,
                    made: false,
                })
            }
            ProjectFolder::New { parent } | ProjectFolder::Repository { parent, .. } => {
                let name = folder_name(name);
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
                Ok(Prepared {
                    folder: make_folder(&parent, &name)?,
                    made: true,
                })
            }
        }
    }

    /// Where a project's crew works. Older projects have none.
    pub(crate) fn project_folder(&self, project_id: &str) -> Result<Option<PathBuf>, CoreError> {
        let project = self.storage.get_project(project_id)?;
        let Some(folder) = project.and_then(|project| project.folder) else {
            return Ok(None);
        };
        let folder = PathBuf::from(folder);
        // Compared again in case the folder was replaced with a link since.
        if !folder.is_dir() || folder.canonicalize().ok().as_ref() != Some(&folder) {
            return Err(CoreError::runtime(
                "The project folder could not be found. Put it back where it was, then try again.",
                false,
            ));
        }
        Ok(Some(folder))
    }

    /// Puts the agent in the project's folder and says what kind of project it is.
    /// Projects without a folder keep using each agent's own.
    pub(crate) fn enter_project_folder(
        &self,
        project_id: &str,
        agent: &mut AgentProfile,
    ) -> Result<String, CoreError> {
        let Some(folder) = self.project_folder(project_id)? else {
            return Ok(String::new());
        };
        agent.workspace_dir = folder.to_string_lossy().into_owned();
        let project = self.storage.get_project(project_id)?;
        let kind = project
            .and_then(|project| project.kind)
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

    fn git(folder: &Path, args: &[&str]) {
        let done = std::process::Command::new("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.com",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(folder)
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
    }

    #[tokio::test]
    async fn a_repository_becomes_the_project_folder() {
        let source = tempfile::tempdir().unwrap();
        std::fs::write(source.path().join("game.js"), "beans").unwrap();
        git(source.path(), &["init", "--quiet"]);
        git(source.path(), &["add", "."]);
        git(source.path(), &["commit", "--quiet", "-m", "first"]);

        let data = tempfile::tempdir().unwrap();
        let engine = NomiBotEngine::open_in_memory_with_provider(
            crate::EngineConfig {
                host_id: "test".into(),
                host_name: "Test".into(),
                data_dir: data.path().to_path_buf(),
                listen_addr: "127.0.0.1:0".into(),
            },
            std::sync::Arc::new(nomibot_llm::FakeLlmProvider::from_texts([""])),
        )
        .unwrap();
        let organization = engine.storage.create_organization("Acme", 1).unwrap().0;
        let draft = |name: &str| ProjectDraft {
            organization_id: organization.id.clone(),
            department_id: None,
            name: name.into(),
            description: String::new(),
            kind: Some(ProjectKind::Game),
            folder: ProjectFolder::Repository {
                url: format!("file://{}", source.path().display()),
                parent: None,
            },
        };
        // Local addresses are only for this test: the app allows https and ssh.
        assert!(engine
            .start_project(&draft("Blocked"), CLONE_PROTOCOLS)
            .await
            .is_err());
        let (project, _) = engine.start_project(&draft("Game"), "file").await.unwrap();
        let folder = PathBuf::from(project.folder.unwrap());
        assert_eq!(
            std::fs::read_to_string(folder.join("game.js")).unwrap(),
            "beans"
        );
        assert!(folder.join(".git").is_dir());
        assert!(!folder.with_file_name("blocked").exists());
    }
}
