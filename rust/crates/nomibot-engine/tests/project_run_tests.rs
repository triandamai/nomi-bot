//! A person can start what the crew built, see what it says, and stop all of it.
#![cfg(unix)]

mod common;

use common::Harness;
use nomibot_core::*;
use nomibot_engine::{ProjectRun, RunState, RunTarget};
use std::path::{Path, PathBuf};
use std::time::Duration;

async fn code_project(parent: &Path) -> (Harness, String, PathBuf) {
    let h = Harness::new(&[]).await;
    let id = h
        .create(Command::StartProject {
            draft: ProjectDraft {
                organization_id: h.organization_id.clone(),
                department_id: None,
                name: "Coffee".into(),
                description: String::new(),
                kind: Some(ProjectKind::Game),
                folder: ProjectFolder::New {
                    parent: Some(parent.to_string_lossy().into_owned()),
                },
            },
        })
        .await;
    let folder = h.engine.storage.get_project(&id).unwrap().unwrap().folder;
    (h, id, PathBuf::from(folder.unwrap()))
}

async fn wait_for(h: &Harness, id: &str, done: impl Fn(&ProjectRun) -> bool) -> ProjectRun {
    for _ in 0..200 {
        if let Some(run) = h.engine.project_run(id).filter(|run| done(run)) {
            return run;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("never happened: {:?}", h.engine.project_run(id));
}

const PYTHON: &str = "python3 main.py";

#[tokio::test]
async fn the_command_comes_from_the_files_in_the_folder() {
    let parent = tempfile::tempdir().unwrap();
    let (h, id, folder) = code_project(parent.path()).await;
    let target = || h.engine.run_target(&id).unwrap();
    let command = |command: &str, script: Option<&str>| {
        Some(RunTarget::Command {
            command: command.into(),
            script: script.map(Into::into),
        })
    };
    let write = |name: &str, text: &str| std::fs::write(folder.join(name), text).unwrap();
    assert_eq!(target(), None);

    write("index.html", "<h1>Hi</h1>");
    assert_eq!(target(), Some(RunTarget::Page(folder.join("index.html"))));
    write("main.py", "");
    assert_eq!(target(), command(PYTHON, None));
    write("Cargo.toml", "");
    // A library has nothing to start.
    assert_eq!(target(), command(PYTHON, None));
    std::fs::create_dir(folder.join("src")).unwrap();
    write("src/main.rs", "");
    assert_eq!(target(), command("cargo run", None));

    write("package.json", "not json");
    assert_eq!(target(), command("cargo run", None));
    write("package.json", r#"{"scripts":{"start":"node ."}}"#);
    assert_eq!(target(), command("npm run start", Some("node .")));
    write(
        "package.json",
        r#"{"scripts":{"start":"node .","dev":"vite"},"devDependencies":{"vite":"1"}}"#,
    );
    assert_eq!(target(), command("npm install && npm run dev", Some("vite")));
    write("pnpm-lock.yaml", "");
    std::fs::create_dir(folder.join("node_modules")).unwrap();
    assert_eq!(target(), command("pnpm run dev", Some("vite")));
}

#[tokio::test]
async fn links_are_not_followed_to_find_something_to_run() {
    let parent = tempfile::tempdir().unwrap();
    let (h, id, folder) = code_project(parent.path()).await;
    let outside = parent.path().join("outside.py");
    std::fs::write(&outside, "").unwrap();
    std::os::unix::fs::symlink(&outside, folder.join("main.py")).unwrap();
    assert_eq!(h.engine.run_target(&id).unwrap(), None);
}

#[tokio::test]
async fn a_program_shows_what_it_says_and_where_to_open_it_until_it_is_stopped() {
    let parent = tempfile::tempdir().unwrap();
    let (h, id, folder) = code_project(parent.path()).await;
    // Starts a helper of its own, as most development servers do.
    std::fs::write(
        folder.join("main.py"),
        "import subprocess, sys, os\n\
         child = subprocess.Popen(['sleep', '60'])\n\
         print(os.getcwd())\n\
         print('helper', child.pid)\n\
         print('\\x1b[32mReady\\x1b[0m on http://localhost:5173/play')\n\
         print('careful', file=sys.stderr)\n\
         child.wait()\n",
    )
    .unwrap();
    assert!(h.engine.project_run(&id).is_none());
    h.engine.start_project_run(&id, PYTHON).unwrap();
    let run = wait_for(&h, &id, |run| run.lines.len() == 4).await;
    assert_eq!(run.state, RunState::Running);
    assert_eq!(run.address.as_deref(), Some("http://localhost:5173/play"));
    assert!(run.lines.contains(&folder.to_string_lossy().into_owned()));
    assert!(run
        .lines
        .contains(&"Ready on http://localhost:5173/play".to_owned()));
    assert!(run.lines.contains(&"careful".to_owned()));

    // One at a time for each project.
    let again = h.engine.start_project_run(&id, PYTHON).unwrap_err();
    assert!(matches!(again, CoreError::Conflict { .. }));

    let helper = run.lines.iter().find_map(|l| l.strip_prefix("helper "));
    let alive = || {
        std::process::Command::new("kill")
            .args(["-0", helper.unwrap()])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    };
    assert!(alive());
    h.engine.stop_project_run(&id);
    let stopped = wait_for(&h, &id, |run| run.state != RunState::Running).await;
    assert_eq!(stopped.state, RunState::Stopped);
    assert!(stopped.address.is_none() && stopped.revision > run.revision);
    for _ in 0..100 {
        if !alive() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(!alive());
    // It can be started again.
    h.engine.start_project_run(&id, PYTHON).unwrap();
    h.engine.stop_all_project_runs();
    wait_for(&h, &id, |run| run.state != RunState::Running).await;
}

#[tokio::test]
async fn the_console_says_how_it_ended_and_keeps_only_the_newest_lines() {
    let parent = tempfile::tempdir().unwrap();
    let (h, id, folder) = code_project(parent.path()).await;
    let write = |text: &str| std::fs::write(folder.join("main.py"), text).unwrap();
    write("for i in range(2000): print(i)\nprint('x' * 100000)\nprint('sk-ant-abcdefghijklmnopqrstuv')");
    h.engine.start_project_run(&id, PYTHON).unwrap();
    let run = wait_for(&h, &id, |run| run.state != RunState::Running).await;
    assert_eq!(run.state, RunState::Finished);
    assert_eq!(run.lines.len(), 500);
    assert!(run.lines.iter().all(|line| line.len() <= 4_096));
    assert_eq!(run.lines.last().unwrap(), "[REDACTED]");

    write("raise SystemExit(3)");
    h.engine.start_project_run(&id, PYTHON).unwrap();
    let run = wait_for(&h, &id, |run| run.state != RunState::Running).await;
    assert_eq!(run.state, RunState::Failed);
    assert!(run.lines.is_empty());
}

#[tokio::test]
async fn only_the_command_the_person_saw_is_started() {
    let parent = tempfile::tempdir().unwrap();
    let (h, id, folder) = code_project(parent.path()).await;
    std::fs::write(folder.join("main.py"), "").unwrap();
    let error = h.engine.start_project_run(&id, "rm -rf .").unwrap_err();
    assert!(matches!(error, CoreError::Conflict { .. }));
    assert!(h.engine.project_run(&id).is_none() && folder.join("main.py").exists());
}
