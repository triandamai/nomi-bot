#![cfg(unix)]

use nomibot_agent::TurnOutcome;
use nomibot_core::*;
use nomibot_engine::{EngineConfig, NomiBotEngine};
use nomibot_llm::FakeLlmProvider;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

const FAKE_CLAUDE: &str = r#"#!/bin/sh
resume=""
prev=""
for a in "$@"; do
  [ "$prev" = "--resume" ] && resume="$a"
  prev="$a"
done
echo "start resume=$resume" >> calls.log
sid="${resume:-s-$$}"
echo '{"type":"system","subtype":"init","session_id":"'"$sid"'"}'
[ -f slow ] && sleep 0.3
echo '{"type":"assistant","message":{"content":[{"type":"text","text":"'"$sid"'"}]}}'
echo "end" >> calls.log
echo '{"type":"result","is_error":false}'
"#;

struct Crew {
    engine: Arc<NomiBotEngine>,
    _data: tempfile::TempDir,
}

impl Crew {
    async fn new() -> Self {
        static BIN: OnceLock<tempfile::TempDir> = OnceLock::new();
        BIN.get_or_init(|| {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("claude");
            std::fs::write(&path, FAKE_CLAUDE).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            let current = std::env::var("PATH").unwrap_or_default();
            std::env::set_var("PATH", format!("{}:{current}", dir.path().display()));
            dir
        });
        let data = tempfile::tempdir().unwrap();
        let engine = NomiBotEngine::open_in_memory_with_provider(
            EngineConfig {
                host_id: "host-test".into(),
                host_name: "Test Mac".into(),
                data_dir: PathBuf::from(data.path()),
                listen_addr: "127.0.0.1:0".into(),
            },
            Arc::new(FakeLlmProvider::from_texts(["unused"])),
        )
        .unwrap();
        let crew = Self {
            engine,
            _data: data,
        };
        crew.patch(AgentPatch {
            runtime_kind: Some(AgentRuntimeKind::AcpCli),
            acp_flavor: Some(AcpFlavor::ClaudeCode),
            ..Default::default()
        })
        .await
        .unwrap();
        crew
    }

    async fn patch(&self, patch: AgentPatch) -> Result<CommandOutcome, CoreError> {
        self.engine
            .dispatch_command(CommandEnvelope {
                schema_version: CURRENT_COMMAND_SCHEMA_VERSION,
                command_id: "c".into(),
                issued_at_ms: 1,
                host_id: None,
                command: Command::UpdateAgent {
                    agent_id: "atlas".into(),
                    patch,
                },
            })
            .await
    }

    async fn use_folder(&self, folder: &Path) -> Result<CommandOutcome, CoreError> {
        self.patch(AgentPatch {
            workspace_dir: Some(folder.to_string_lossy().into_owned()),
            ..Default::default()
        })
        .await
    }

    async fn say(&self, thread: &str) -> String {
        match self
            .engine
            .execute_agent_turn("atlas", "atlas", thread, "hi", vec![], vec![], None)
            .await
            .unwrap()
        {
            TurnOutcome::Reply { text, .. } => text,
            other => panic!("unexpected: {other:?}"),
        }
    }

    fn folder(&self) -> PathBuf {
        PathBuf::from(
            self.engine
                .storage
                .get_agent("atlas")
                .unwrap()
                .unwrap()
                .workspace_dir,
        )
    }
}

#[tokio::test]
async fn cli_crew_continues_the_same_session_in_a_thread() {
    let crew = Crew::new().await;
    let first = crew.say("t1").await;
    assert_eq!(crew.say("t1").await, first);
}

#[tokio::test]
async fn each_thread_has_its_own_session() {
    let crew = Crew::new().await;
    assert_ne!(crew.say("t1").await, crew.say("t2").await);
}

#[tokio::test]
async fn changing_the_project_folder_starts_a_new_session_there() {
    let crew = Crew::new().await;
    let project = tempfile::tempdir().unwrap();
    let first = crew.say("t1").await;
    crew.use_folder(project.path()).await.unwrap();
    assert_ne!(crew.say("t1").await, first);
    assert!(project.path().join("calls.log").exists());
}

#[tokio::test]
async fn messages_sent_together_run_one_after_the_other() {
    let crew = Crew::new().await;
    std::fs::write(crew.folder().join("slow"), "").unwrap();
    let (first, second) = tokio::join!(crew.say("t1"), crew.say("t1"));
    assert_eq!(first, second);
    let calls = std::fs::read_to_string(crew.folder().join("calls.log")).unwrap();
    assert_eq!(
        calls,
        format!("start resume=\nend\nstart resume={first}\nend\n")
    );
}

#[tokio::test]
async fn waiting_message_uses_the_folder_chosen_meanwhile() {
    let crew = Crew::new().await;
    let project = tempfile::tempdir().unwrap();
    std::fs::write(crew.folder().join("slow"), "").unwrap();
    let change = async {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        crew.use_folder(project.path()).await.unwrap();
    };
    tokio::join!(crew.say("t1"), crew.say("t1"), change);
    assert!(project.path().join("calls.log").exists());
}

#[tokio::test]
async fn project_folder_must_be_an_existing_absolute_folder() {
    let crew = Crew::new().await;
    let before = crew.folder();
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("notes.txt");
    std::fs::write(&file, "").unwrap();
    for bad in [
        tmp.path().join("missing"),
        file,
        PathBuf::from("src"),
        PathBuf::new(),
    ] {
        let err = crew.use_folder(&bad).await.unwrap_err();
        assert!(
            matches!(err, CoreError::Validation { .. }),
            "{bad:?}: {err:?}"
        );
    }
    assert_eq!(crew.folder(), before);
}

#[tokio::test]
async fn deleted_project_folder_is_reported_and_not_recreated() {
    let crew = Crew::new().await;
    let project = tempfile::tempdir().unwrap();
    let path = project.path().to_path_buf();
    crew.use_folder(&path).await.unwrap();
    project.close().unwrap();
    let err = crew
        .engine
        .execute_agent_turn("atlas", "atlas", "t1", "hi", vec![], vec![], None)
        .await
        .unwrap_err();
    assert!(
        err.user_message().contains("project folder"),
        "{}",
        err.user_message()
    );
    assert!(!path.exists());
}

#[tokio::test]
async fn stop_also_cancels_messages_waiting_their_turn() {
    let crew = Crew::new().await;
    std::fs::write(crew.folder().join("slow"), "").unwrap();
    let turn = || {
        crew.engine
            .execute_agent_turn("atlas", "atlas", "t1", "hi", vec![], vec![], None)
    };
    let stop = async {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        crew.engine
            .dispatch_command(CommandEnvelope {
                schema_version: CURRENT_COMMAND_SCHEMA_VERSION,
                command_id: "stop".into(),
                issued_at_ms: 1,
                host_id: None,
                command: Command::StopAgent {
                    scope: StopScope::Agent {
                        agent_id: "atlas".into(),
                    },
                },
            })
            .await
            .unwrap();
    };
    let (first, second, ()) = tokio::join!(turn(), turn(), stop);
    assert!(matches!(first, Ok(TurnOutcome::Cancelled)), "{first:?}");
    assert!(matches!(second, Ok(TurnOutcome::Cancelled)), "{second:?}");
    let calls = std::fs::read_to_string(crew.folder().join("calls.log")).unwrap();
    assert_eq!(calls.matches("start").count(), 1);
}
