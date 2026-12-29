//! A project has a type and one folder that its whole crew works in.

mod common;

use common::{envelope, Harness};
use nomibot_core::*;
use nomibot_engine::EngineGatewayAdapter;
use nomibot_host_gateway::GatewayEnginePort;
use nomibot_llm::{FakeLlmProvider, LlmContentBlock, LlmResponse, StopReason};
use serde_json::json;
use std::path::Path;
use std::sync::Arc;

fn start(h: &Harness, name: &str, folder: ProjectFolder) -> Command {
    Command::StartProject {
        draft: ProjectDraft {
            organization_id: h.organization_id.clone(),
            department_id: None,
            name: name.into(),
            description: String::new(),
            kind: Some(ProjectKind::Game),
            folder,
        },
    }
}

fn existing(path: &Path) -> ProjectFolder {
    ProjectFolder::Existing {
        path: path.to_string_lossy().into_owned(),
    }
}

fn project(h: &Harness, id: &str) -> Project {
    h.engine.storage.get_project(id).unwrap().unwrap()
}

fn real(path: &Path) -> String {
    path.canonicalize().unwrap().to_string_lossy().into_owned()
}

fn call(name: &str, input: serde_json::Value) -> LlmResponse {
    LlmResponse {
        content: vec![LlmContentBlock::ToolUse {
            id: "call-1".into(),
            name: name.into(),
            input,
        }],
        stop_reason: StopReason::ToolUse,
        input_tokens: 0,
        output_tokens: 0,
    }
}

fn say(text: &str) -> LlmResponse {
    LlmResponse {
        content: vec![LlmContentBlock::Text(text.into())],
        stop_reason: StopReason::EndTurn,
        input_tokens: 0,
        output_tokens: 0,
    }
}

/// Atlas does the first step and Forge the second.
async fn run_two_steps(h: &Harness, project_id: &str) -> String {
    for agent_id in ["atlas", "forge"] {
        h.run(Command::AddProjectAgent {
            project_id: project_id.into(),
            agent_id: agent_id.into(),
            role: agent_id.into(),
        })
        .await
        .unwrap();
    }
    let step = |key: &str, agent: &str, depends_on: &[&str]| TaskPlanStep {
        key: key.into(),
        title: key.into(),
        description: String::new(),
        priority: TaskPriority::Normal,
        assignee: Some(TaskAssignee {
            participant_id: agent.into(),
            participant_kind: ParticipantKind::Agent,
        }),
        depends_on: depends_on.iter().map(|s| s.to_string()).collect(),
        deliverable: None,
    };
    let plan = h
        .create(Command::CreateTaskPlan {
            project_id: project_id.into(),
            plan: TaskPlanDraft {
                title: "Plan".into(),
                description: String::new(),
                steps: vec![
                    step("write", "atlas", &[]),
                    step("read", "forge", &["write"]),
                ],
            },
            start: true,
        })
        .await;
    h.drain().await;
    plan
}

#[tokio::test]
async fn a_new_project_gets_its_own_folder_and_keeps_its_type_after_a_restart() {
    let h = Harness::on_disk(&[]).await;
    let parent = tempfile::tempdir().unwrap();
    let new = || ProjectFolder::New {
        parent: Some(parent.path().join("Nomi").to_string_lossy().into_owned()),
    };
    let first = h.create(start(&h, "Coffee Catch!", new())).await;
    let second = h.create(start(&h, "coffee catch", new())).await;
    let hidden = h
        .create(start(&h, "../..", ProjectFolder::New { parent: None }))
        .await;

    let h = h.restart(&[]);
    let root = real(parent.path());
    let saved = project(&h, &first);
    assert_eq!(saved.kind, Some(ProjectKind::Game));
    assert_eq!(saved.folder, Some(format!("{root}/Nomi/coffee-catch")));
    assert_eq!(
        project(&h, &second).folder,
        Some(format!("{root}/Nomi/coffee-catch-2"))
    );
    let inside = project(&h, &hidden).folder.unwrap();
    assert!(Path::new(&inside).is_dir());
    assert!(inside.starts_with(&format!("{}/projects/", real(h._dir.path()))));
    assert!(h
        .engine
        .storage
        .list_projects(&h.organization_id)
        .unwrap()
        .contains(&saved));
}

#[tokio::test]
async fn projects_made_before_folders_existed_still_work_in_each_agents_own_folder() {
    let provider = Arc::new(FakeLlmProvider::new(vec![
        call("write_file", json!({"path": "a.txt", "content": "own"})),
        say("done"),
        say("done"),
    ]));
    let h = Harness::with_provider(provider).await;
    let id = h.create_project("Old").await;
    let old = project(&h, &id);
    assert_eq!((old.kind, old.folder), (None, None));
    run_two_steps(&h, &id).await;
    let atlas = h.engine.storage.get_agent("atlas").unwrap().unwrap();
    assert!(Path::new(&atlas.workspace_dir).join("a.txt").is_file());
}

#[tokio::test]
async fn the_whole_crew_works_in_the_chosen_folder() {
    let provider = Arc::new(FakeLlmProvider::new(vec![
        call(
            "write_file",
            json!({"path": "src/game.js", "content": "beans"}),
        ),
        say("written"),
        call("read_file", json!({"path": "src/game.js"})),
        say("read"),
    ]));
    let h = Harness::with_provider(provider.clone()).await;
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("keep.txt"), "mine").unwrap();
    let id = h.create(start(&h, "Game", existing(folder.path()))).await;
    run_two_steps(&h, &id).await;

    assert_eq!(
        std::fs::read_to_string(folder.path().join("src/game.js")).unwrap(),
        "beans"
    );
    assert_eq!(
        std::fs::read_to_string(folder.path().join("keep.txt")).unwrap(),
        "mine"
    );
    let requests = provider.requests();
    assert!(format!("{:?}", requests[0]).contains("This is a game project."));
    assert!(format!("{:?}", requests[3]).contains("beans"));
    // Their own folder, used in chats, stays as it was.
    let atlas = h.engine.storage.get_agent("atlas").unwrap().unwrap();
    assert!(!Path::new(&atlas.workspace_dir).join("src").exists());
}

#[tokio::test]
async fn work_stops_with_a_clear_reason_when_the_folder_is_gone() {
    let provider = Arc::new(FakeLlmProvider::from_texts(["never", "used"]));
    let h = Harness::with_provider(provider.clone()).await;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_path_buf();
    let id = h.create(start(&h, "Game", existing(&path))).await;
    drop(folder);
    let plan = run_two_steps(&h, &id).await;

    assert!(provider.requests().is_empty());
    assert!(!path.exists(), "a missing folder must not be made again");
    let step = h.engine.storage.list_task_children(&plan).unwrap()[0].clone();
    let messages = h
        .engine
        .storage
        .list_messages(
            &format!("task-{}", step.id),
            &format!("task-thread-{}", step.id),
            10,
        )
        .unwrap();
    assert!(format!("{messages:?}").contains("project folder could not be found"));
}

#[tokio::test]
async fn unsafe_or_shared_folders_are_refused_and_nothing_is_left_behind() {
    let h = Harness::new(&[]).await;
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir(folder.path().join("inner")).unwrap();
    std::fs::write(folder.path().join("file"), "").unwrap();
    let before = h
        .engine
        .storage
        .list_projects(&h.organization_id)
        .unwrap()
        .len();
    for path in [
        Path::new("/"),
        Path::new("relative/folder"),
        &folder.path().join("missing"),
        &folder.path().join("file"),
        h._dir.path(),
        &h._dir.path().join("workspaces"),
    ] {
        let refused = h.run(start(&h, "Bad", existing(path))).await;
        assert!(
            matches!(refused, Err(CoreError::Validation { .. })),
            "{path:?}: {refused:?}"
        );
    }
    assert_eq!(
        h.engine
            .storage
            .list_projects(&h.organization_id)
            .unwrap()
            .len(),
        before
    );

    h.create(start(&h, "One", existing(&folder.path().join("inner"))))
        .await;
    // Two projects never share files, not even through a folder inside another.
    for path in [folder.path().join("inner"), folder.path().to_path_buf()] {
        assert!(h.run(start(&h, "Two", existing(&path))).await.is_err());
    }

    let parent = tempfile::tempdir().unwrap();
    let again = ProjectFolder::New {
        parent: Some(parent.path().to_string_lossy().into_owned()),
    };
    let error = h.run(start(&h, "One", again)).await.unwrap_err();
    assert!(error.user_message().contains("already"), "{error:?}");
    assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn removing_an_organization_keeps_the_files() {
    let h = Harness::new(&[]).await;
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("keep.txt"), "mine").unwrap();
    h.create(start(&h, "Game", existing(folder.path()))).await;
    h.run(Command::DeleteOrganization {
        organization_id: h.organization_id.clone(),
        remove_unused_crew: true,
    })
    .await
    .unwrap();
    assert!(folder.path().join("keep.txt").is_file());
}

#[tokio::test]
async fn a_paired_device_cannot_choose_folders_on_this_computer() {
    let h = Harness::new(&[]).await;
    let gateway = EngineGatewayAdapter(h.engine.clone());
    let folder = tempfile::tempdir().unwrap();
    let parent = ProjectFolder::New {
        parent: Some(folder.path().to_string_lossy().into_owned()),
    };
    for choice in [existing(folder.path()), parent] {
        assert!(matches!(
            gateway.dispatch(envelope(start(&h, "Game", choice))).await,
            Err(CoreError::PermissionDenied { .. })
        ));
    }
    gateway
        .dispatch(envelope(start(
            &h,
            "Game",
            ProjectFolder::New { parent: None },
        )))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_typed_project_starts_with_the_right_crew_who_know_what_it_is_for() {
    let provider = Arc::new(FakeLlmProvider::from_texts(["a", "b"]));
    let h = Harness::with_provider(provider.clone()).await;
    let new = |name: &str, kind: Option<ProjectKind>| Command::StartProject {
        draft: ProjectDraft {
            organization_id: h.organization_id.clone(),
            department_id: None,
            name: name.into(),
            description: "Catch falling coffee beans.".into(),
            kind,
            folder: ProjectFolder::New { parent: None },
        },
    };
    let roles = |id: &str| {
        let mut roles: Vec<String> = h
            .engine
            .storage
            .list_project_participants(id)
            .unwrap()
            .into_iter()
            .filter(|p| p.participant_kind == ParticipantKind::Agent)
            .map(|p| p.role)
            .collect();
        roles.sort();
        roles
    };
    let game = h.create(new("Game", Some(ProjectKind::Game))).await;
    assert_eq!(roles(&game), ["engineer", "qa-engineer", "reviewer"]);
    let deck = h.create(new("Deck", Some(ProjectKind::Presentation))).await;
    assert!(roles(&deck).contains(&"creative-director".to_owned()));
    let plain = h.create(new("Plain", None)).await;
    assert!(roles(&plain).is_empty());

    run_two_steps(&h, &game).await;
    assert!(format!("{:?}", provider.requests()[0]).contains("Catch falling coffee beans."));
}

#[tokio::test]
async fn a_repository_that_cannot_be_copied_leaves_nothing_behind() {
    let h = Harness::new(&[]).await;
    let parent = tempfile::tempdir().unwrap();
    // Nothing listens there, so this fails at once without using the network.
    let folder = || ProjectFolder::Repository {
        url: "https://127.0.0.1:1/sari/game.git".into(),
        parent: Some(parent.path().to_string_lossy().into_owned()),
    };
    let error = h.run(start(&h, "Game", folder())).await.unwrap_err();
    assert!(error.user_message().contains("copied"), "{error:?}");
    // A name that is taken is noticed before anything is downloaded.
    let error = h.run(start(&h, "Launch", folder())).await.unwrap_err();
    assert!(error.user_message().contains("already"), "{error:?}");
    assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0);
    let gateway = EngineGatewayAdapter(h.engine.clone());
    assert!(matches!(
        gateway.dispatch(envelope(start(&h, "Game", folder()))).await,
        Err(CoreError::PermissionDenied { .. })
    ));
}

fn files(h: &Harness, id: &str) -> ProjectFilesSnapshot {
    let query = SnapshotQuery::ProjectFiles {
        project_id: id.into(),
    };
    match h.engine.query_snapshot(query).unwrap().data {
        SnapshotData::ProjectFiles(files) => files,
        _ => panic!("wrong snapshot"),
    }
}

fn file(h: &Harness, id: &str, path: &str) -> Result<ProjectFileSnapshot, CoreError> {
    let query = SnapshotQuery::ProjectFile {
        project_id: id.into(),
        path: path.into(),
    };
    Ok(match h.engine.query_snapshot(query)?.data {
        SnapshotData::ProjectFile(file) => file,
        _ => panic!("wrong snapshot"),
    })
}

#[tokio::test]
async fn project_files_can_be_listed_and_read_but_nothing_outside_the_folder() {
    let h = Harness::new(&[]).await;
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    for path in ["src", ".git", "node_modules/left-pad"] {
        std::fs::create_dir_all(root.join(path)).unwrap();
    }
    for (path, text) in [
        ("src/game.js", "beans"),
        ("README.md", "# Game"),
        (".env", "KEY=secret"),
        (".git/config", "x"),
        ("node_modules/left-pad/index.js", "x"),
    ] {
        std::fs::write(root.join(path), text).unwrap();
    }
    std::fs::write(root.join("cup.png"), [0u8, 159, 146, 150]).unwrap();
    std::fs::write(root.join("long.txt"), "é".repeat(200_000)).unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret"), "s").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path(), root.join("link")).unwrap();

    let id = h.create(start(&h, "Game", existing(root))).await;
    let listed = files(&h, &id);
    assert_eq!(
        listed.files,
        ["src/game.js", "README.md", "cup.png", "long.txt"]
    );
    assert!(!listed.truncated);
    assert_eq!(
        file(&h, &id, "src/game.js").unwrap().text.as_deref(),
        Some("beans")
    );
    assert_eq!(file(&h, &id, "cup.png").unwrap().text, None);
    let long = file(&h, &id, "long.txt").unwrap();
    assert!(long.truncated && long.text.unwrap().len() <= MAX_PROJECT_FILE_CHARS);
    for bad in [
        "../secret",
        "/etc/hosts",
        "link/secret",
        ".env",
        ".git/config",
        "missing",
        "src",
        "",
    ] {
        assert!(file(&h, &id, bad).is_err(), "{bad}");
    }
    // Older projects have no folder to show.
    assert!(files(&h, &h.project_id).files.is_empty());

    let gateway = EngineGatewayAdapter(h.engine.clone());
    for query in [
        SnapshotQuery::ProjectFiles {
            project_id: id.clone(),
        },
        SnapshotQuery::ProjectFile {
            project_id: id.clone(),
            path: "README.md".into(),
        },
    ] {
        assert!(matches!(
            gateway.query(query).await,
            Err(CoreError::PermissionDenied { .. })
        ));
    }
}

fn give(project_id: &str, folder: ProjectFolder) -> Command {
    Command::SetProjectFolder {
        project_id: project_id.into(),
        folder,
    }
}

async fn older_project(h: &Harness, name: &str) -> String {
    h.create(Command::CreateProject {
        organization_id: h.organization_id.clone(),
        department_id: None,
        name: name.into(),
        description: String::new(),
    })
    .await
}

#[tokio::test]
async fn an_older_project_can_be_given_a_folder_once() {
    let h = Harness::new(&[]).await;
    let files = tempfile::tempdir().unwrap();
    let id = older_project(&h, "Old").await;
    h.run(give(&id, existing(files.path()))).await.unwrap();
    assert_eq!(project(&h, &id).folder, Some(real(files.path())));
    std::fs::write(files.path().join("notes.txt"), "beans").unwrap();
    assert_eq!(self::files(&h, &id).files, ["notes.txt"]);

    // Its files would be left behind, so it cannot move to another one.
    let other = tempfile::tempdir().unwrap();
    assert!(h.run(give(&id, existing(other.path()))).await.is_err());
    assert_eq!(project(&h, &id).folder, Some(real(files.path())));

    // Without a choice it gets a new one named after the project.
    let id = older_project(&h, "Older one").await;
    h.run(give(&id, ProjectFolder::New { parent: None })).await.unwrap();
    let folder = project(&h, &id).folder.unwrap();
    assert!(folder.ends_with("older-one") && Path::new(&folder).is_dir());
}

#[tokio::test]
async fn an_older_project_only_gets_a_safe_and_free_folder() {
    let h = Harness::new(&[]).await;
    let files = tempfile::tempdir().unwrap();
    h.create(start(&h, "Taken", existing(files.path()))).await;
    let id = older_project(&h, "Old").await;
    let inside = files.path().join("inside");
    for folder in [
        existing(files.path()),
        existing(Path::new("/")),
        existing(Path::new("relative")),
        existing(&files.path().join("missing")),
        ProjectFolder::New {
            parent: Some(inside.to_string_lossy().into_owned()),
        },
        ProjectFolder::Repository {
            url: "https://example.com/a/b".into(),
            parent: None,
        },
    ] {
        assert!(h.run(give(&id, folder.clone())).await.is_err(), "{folder:?}");
    }
    assert_eq!(project(&h, &id).folder, None);
    assert!(!inside.join("old").exists());
    let free = ProjectFolder::New { parent: None };
    assert!(h.run(give("nobody", free)).await.is_err());

    assert!(give(&id, existing(files.path())).names_host_folder());
    assert!(!give(&id, ProjectFolder::New { parent: None }).names_host_folder());
}

#[tokio::test]
async fn a_folder_waits_until_the_crew_has_stopped() {
    let h = Harness::new(&[]).await;
    let id = older_project(&h, "Busy").await;
    let task_id = h
        .create(Command::CreateTask {
            project_id: id.clone(),
            title: "Write".into(),
            description: String::new(),
            priority: TaskPriority::Normal,
            assignee: None,
        })
        .await;
    let set = |status| Command::SetTaskStatus {
        task_id: task_id.clone(),
        status,
    };
    h.run(set(TaskStatus::InProgress)).await.unwrap();
    let free = ProjectFolder::New { parent: None };
    let error = h.run(give(&id, free.clone())).await.unwrap_err();
    assert!(error.user_message().contains("Stop"), "{error:?}");
    h.run(set(TaskStatus::Cancelled)).await.unwrap();
    h.run(give(&id, free)).await.unwrap();
}
