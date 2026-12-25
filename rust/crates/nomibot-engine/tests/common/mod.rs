#![allow(dead_code)]

use nomibot_core::*;
use nomibot_engine::{EngineConfig, NomiBotEngine};
use nomibot_llm::FakeLlmProvider;
use std::sync::Arc;

pub struct Harness {
    pub engine: Arc<NomiBotEngine>,
    pub owner_id: String,
    pub organization_id: String,
    pub project_id: String,
    pub _dir: tempfile::TempDir,
}

impl Harness {
    /// Boots an engine whose agents reply with `replies`, plus one organization
    /// and one project that Atlas, Scout, and Forge have joined.
    pub async fn new(replies: &[&str]) -> Self {
        Self::with_provider(Arc::new(FakeLlmProvider::from_texts(
            replies.iter().copied(),
        )))
        .await
    }

    pub async fn with_provider(provider: Arc<FakeLlmProvider>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let engine = NomiBotEngine::open_in_memory_with_provider(
            EngineConfig {
                host_id: "test-host".into(),
                host_name: "Test Host".into(),
                data_dir: dir.path().to_path_buf(),
                listen_addr: "127.0.0.1:0".into(),
            },
            provider,
        )
        .unwrap();
        Self::prepare(engine, dir).await
    }

    /// Like `new`, but keeps its data on disk so `restart` can reopen it.
    pub async fn on_disk(replies: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let engine = open_on_disk(dir.path(), replies);
        Self::prepare(engine, dir).await
    }

    /// Stops this engine and opens a new one on the same data.
    pub fn restart(self, replies: &[&str]) -> Self {
        let Self {
            engine,
            owner_id,
            organization_id,
            project_id,
            _dir,
        } = self;
        drop(engine);
        Self {
            engine: open_on_disk(_dir.path(), replies),
            owner_id,
            organization_id,
            project_id,
            _dir,
        }
    }

    async fn prepare(engine: Arc<NomiBotEngine>, dir: tempfile::TempDir) -> Self {
        let mut harness = Self {
            engine,
            owner_id: String::new(),
            organization_id: String::new(),
            project_id: String::new(),
            _dir: dir,
        };
        harness.organization_id = harness
            .create(Command::CreateOrganization {
                name: "Acme".into(),
            })
            .await;
        harness.project_id = harness.create_project("Launch").await;
        harness.owner_id = harness
            .engine
            .storage
            .list_project_participants(&harness.project_id)
            .unwrap()
            .into_iter()
            .find(|p| p.participant_kind == ParticipantKind::OrganizationMember)
            .unwrap()
            .participant_id;
        for agent in ["atlas", "scout", "forge"] {
            harness
                .run(Command::AddProjectAgent {
                    project_id: harness.project_id.clone(),
                    agent_id: agent.into(),
                    role: "contributor".into(),
                })
                .await
                .unwrap();
        }
        harness
    }

    pub async fn create_project(&self, name: &str) -> String {
        self.create(Command::CreateProject {
            organization_id: self.organization_id.clone(),
            department_id: None,
            name: name.into(),
            description: String::new(),
        })
        .await
    }

    pub async fn run(&self, command: Command) -> Result<CommandResult, CoreError> {
        self.engine
            .dispatch_command(envelope(command))
            .await
            .map(|outcome| outcome.result)
    }

    pub async fn create(&self, command: Command) -> String {
        match self.run(command).await.unwrap() {
            CommandResult::Created { id } => id,
            other => panic!("expected a created id, got {other:?}"),
        }
    }

    /// Creates a one-version Markdown document owned by an agent.
    pub async fn document(&self, content: &str) -> String {
        match self
            .run(Command::CreateArtifact {
                project_id: self.project_id.clone(),
                participant_id: "forge".into(),
                participant_kind: ParticipantKind::Agent,
                title: "Launch Brief: v1".into(),
                kind: ArtifactKind::Document,
                media_type: "text/markdown".into(),
                content: content.as_bytes().to_vec(),
                provenance: ArtifactProvenance {
                    execution_id: None,
                    agent_id: Some("forge".into()),
                    capability: CapabilityId::DocumentCreate,
                },
                input_artifacts: vec![],
            })
            .await
            .unwrap()
        {
            CommandResult::ArtifactCreated { artifact_id, .. } => artifact_id,
            other => panic!("expected an artifact, got {other:?}"),
        }
    }

    pub fn add_member(&self, member_id: &str, role: &str) {
        self.engine
            .storage
            .with_conn(|conn| {
                conn.execute(
                    "INSERT OR IGNORE INTO organization_members VALUES (?1, ?2, 'member', 1)",
                    [&self.organization_id, member_id],
                )
                .unwrap();
                Ok(())
            })
            .unwrap();
        self.engine
            .storage
            .add_project_member(&self.project_id, member_id, role, 1)
            .unwrap();
    }

    /// Runs queued work until the queue is empty.
    pub async fn drain(&self) -> usize {
        let mut finished = 0;
        while self
            .engine
            .run_next_execution("test-worker", 60_000)
            .await
            .unwrap()
            .is_some()
        {
            finished += 1;
            assert!(finished < 100, "the queue never drained");
        }
        finished
    }

    pub fn tasks(&self, project_id: &str) -> Vec<Task> {
        self.engine.storage.list_tasks(project_id).unwrap()
    }
}

fn open_on_disk(path: &std::path::Path, replies: &[&str]) -> Arc<NomiBotEngine> {
    NomiBotEngine::open_with_provider(
        EngineConfig {
            host_id: "test-host".into(),
            host_name: "Test Host".into(),
            data_dir: path.to_path_buf(),
            listen_addr: "127.0.0.1:0".into(),
        },
        nomibot_plugins::InMemorySecretStore::new(),
        Arc::new(FakeLlmProvider::from_texts(replies.iter().copied())),
    )
    .unwrap()
}

pub fn envelope(command: Command) -> CommandEnvelope {
    CommandEnvelope {
        schema_version: CURRENT_COMMAND_SCHEMA_VERSION,
        command_id: uuid::Uuid::new_v4().to_string(),
        issued_at_ms: 1,
        host_id: None,
        command,
    }
}
