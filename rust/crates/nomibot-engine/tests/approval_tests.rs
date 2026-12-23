use nomibot_core::*;
use nomibot_engine::{EngineConfig, NomiBotEngine};
use nomibot_llm::{FakeLlmProvider, LlmContentBlock, LlmResponse, StopReason};
use nomibot_plugins::{InMemorySecretStore, SecretStore};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

fn config(data_dir: &Path) -> EngineConfig {
    EngineConfig {
        host_id: "host-test".into(),
        host_name: "Test Mac".into(),
        data_dir: data_dir.to_path_buf(),
        listen_addr: "127.0.0.1:0".into(),
    }
}

fn calls(calls: &[(&str, Value)]) -> LlmResponse {
    LlmResponse {
        content: calls
            .iter()
            .enumerate()
            .map(|(i, (name, input))| LlmContentBlock::ToolUse {
                id: format!("call-{i}"),
                name: (*name).to_owned(),
                input: input.clone(),
            })
            .collect(),
        stop_reason: StopReason::ToolUse,
        input_tokens: 1,
        output_tokens: 1,
    }
}

fn run(command: &str) -> LlmResponse {
    calls(&[("run_command", json!({ "command": command }))])
}

fn reply(text: &str) -> LlmResponse {
    LlmResponse {
        content: vec![LlmContentBlock::Text(text.into())],
        stop_reason: StopReason::EndTurn,
        input_tokens: 1,
        output_tokens: 1,
    }
}

struct Chat {
    engine: Arc<NomiBotEngine>,
    provider: FakeLlmProvider,
    _data: tempfile::TempDir,
}

impl Chat {
    fn new(responses: Vec<LlmResponse>) -> Self {
        let data = tempfile::tempdir().unwrap();
        let provider = FakeLlmProvider::new(responses);
        let engine =
            NomiBotEngine::open_in_memory_with_provider(config(data.path()), Arc::new(provider.clone())).unwrap();
        Self { engine, provider, _data: data }
    }

    async fn send(&self, text: &str) {
        dispatch(
            &self.engine,
            Command::SendMessage {
                target: ConversationTarget::Agent { agent_id: "atlas".into(), thread_id: None },
                text: text.into(),
                attachments: vec![],
                skill_tags: vec![],
                context_refs: vec![],
            },
        )
        .await
        .unwrap();
    }

    async fn resolve(&self, request_id: &str, decision: ApprovalDecision) -> Result<CommandOutcome, CoreError> {
        dispatch(&self.engine, Command::ResolveApproval { request_id: request_id.into(), decision }).await
    }

    fn approvals(&self) -> Vec<(String, String, ApprovalStatus)> {
        messages(&self.engine)
            .into_iter()
            .flat_map(|m| m.blocks)
            .filter_map(|b| match b {
                ContentBlock::Approval { request_id, summary, status, .. } => Some((request_id, summary, status)),
                _ => None,
            })
            .collect()
    }

    async fn next_approval(&self) -> (String, String) {
        for _ in 0..200 {
            if let Some((id, summary, _)) =
                self.approvals().into_iter().find(|(_, _, s)| *s == ApprovalStatus::Pending)
            {
                return (id, summary);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("no approval was requested");
    }

    fn folder(&self) -> PathBuf {
        PathBuf::from(self.engine.storage.get_agent("atlas").unwrap().unwrap().workspace_dir)
    }

    fn tool_results(&self) -> Vec<(String, bool)> {
        let requests = self.provider.requests();
        let last = requests.last().unwrap().messages.last().unwrap().clone();
        last.content
            .into_iter()
            .filter_map(|b| match b {
                LlmContentBlock::ToolResult { content, is_error, .. } => Some((content, is_error)),
                _ => None,
            })
            .collect()
    }
}

async fn dispatch(engine: &Arc<NomiBotEngine>, command: Command) -> Result<CommandOutcome, CoreError> {
    engine
        .dispatch_command(CommandEnvelope { command_id: "c".into(), issued_at_ms: 1, host_id: None, command })
        .await
}

fn messages(engine: &NomiBotEngine) -> Vec<MessageView> {
    let query = SnapshotQuery::Conversation { conversation_id: "atlas".into(), thread_id: None, limit: Some(50) };
    match engine.query_snapshot(query).unwrap().data {
        SnapshotData::Conversation(c) => c.messages,
        other => panic!("unexpected: {other:?}"),
    }
}

async fn wait_for_text(engine: &NomiBotEngine, text: &str) {
    for _ in 0..200 {
        if messages(engine).iter().any(|m| m.role == MessageRole::Assistant && m.text.contains(text)) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never said {text:?}: {:?}", messages(engine).iter().map(|m| &m.text).collect::<Vec<_>>());
}

#[tokio::test]
async fn approved_command_runs_and_the_crew_member_finishes_the_reply() {
    let chat = Chat::new(vec![run("echo mangga | tee fruit.txt"), reply("The fruit is saved.")]);
    chat.send("Save a fruit").await;
    let (id, _) = chat.next_approval().await;
    assert!(!chat.folder().join("fruit.txt").exists());

    chat.resolve(&id, ApprovalDecision::Accept).await.unwrap();
    wait_for_text(&chat.engine, "The fruit is saved.").await;

    assert_eq!(std::fs::read_to_string(chat.folder().join("fruit.txt")).unwrap(), "mangga\n");
    assert_eq!(chat.tool_results(), [("mangga\n".to_owned(), false)]);
    assert_eq!(chat.approvals()[0].2, ApprovalStatus::Accepted);
}

#[tokio::test]
async fn declined_command_never_runs_and_the_crew_member_is_told() {
    let chat = Chat::new(vec![run("touch nope.txt"), reply("Okay, I left it alone.")]);
    chat.send("Make a file").await;
    let (id, _) = chat.next_approval().await;
    chat.resolve(&id, ApprovalDecision::Decline).await.unwrap();
    wait_for_text(&chat.engine, "Okay, I left it alone.").await;

    assert!(!chat.folder().join("nope.txt").exists());
    let results = chat.tool_results();
    assert!(results[0].0.contains("declined") && results[0].1, "{results:?}");
    assert_eq!(chat.approvals()[0].2, ApprovalStatus::Declined);
}

#[tokio::test]
async fn approving_twice_runs_the_command_once() {
    let chat = Chat::new(vec![run("echo x >> runs.txt"), reply("Done.")]);
    chat.send("Go").await;
    let (id, _) = chat.next_approval().await;
    chat.resolve(&id, ApprovalDecision::Accept).await.unwrap();
    assert!(chat.resolve(&id, ApprovalDecision::Accept).await.is_err());
    wait_for_text(&chat.engine, "Done.").await;
    assert_eq!(std::fs::read_to_string(chat.folder().join("runs.txt")).unwrap(), "x\n");
}

#[tokio::test]
async fn one_approval_covers_one_command_and_the_other_steps_continue() {
    let chat = Chat::new(vec![
        calls(&[
            ("run_command", json!({ "command": "touch first.txt" })),
            ("write_file", json!({ "path": "between.txt", "content": "ok" })),
            ("run_command", json!({ "command": "touch second.txt" })),
        ]),
        reply("All three are done."),
    ]);
    chat.send("Go").await;
    let (first, _) = chat.next_approval().await;
    chat.resolve(&first, ApprovalDecision::AlwaysAllowForAgent).await.unwrap();

    let (second, summary) = chat.next_approval().await;
    assert!(summary.contains("second.txt"), "{summary}");
    assert!(chat.folder().join("first.txt").exists());
    assert!(chat.folder().join("between.txt").exists());
    assert!(!chat.folder().join("second.txt").exists());

    chat.resolve(&second, ApprovalDecision::Accept).await.unwrap();
    wait_for_text(&chat.engine, "All three are done.").await;
    assert!(chat.folder().join("second.txt").exists());
    assert_eq!(chat.tool_results().len(), 3);
}

#[tokio::test]
async fn approval_shows_the_whole_command() {
    let command = format!("echo {} && rm -rf build", "a".repeat(400));
    let chat = Chat::new(vec![run(&command)]);
    chat.send("Go").await;
    let (_, summary) = chat.next_approval().await;
    assert!(summary.contains(&command), "{summary}");
}

#[tokio::test]
async fn approved_command_runs_in_the_folder_it_was_asked_for() {
    let chat = Chat::new(vec![run("touch here.txt"), reply("Done.")]);
    chat.send("Go").await;
    let (id, _) = chat.next_approval().await;
    let original = chat.folder();
    let elsewhere = tempfile::tempdir().unwrap();
    let mut agent = chat.engine.storage.get_agent("atlas").unwrap().unwrap();
    agent.workspace_dir = elsewhere.path().to_string_lossy().into_owned();
    chat.engine.storage.upsert_agent(&agent).unwrap();

    chat.resolve(&id, ApprovalDecision::Accept).await.unwrap();
    wait_for_text(&chat.engine, "Done.").await;
    assert!(original.join("here.txt").exists());
    assert!(!elsewhere.path().join("here.txt").exists());
}

#[tokio::test]
async fn approval_that_cannot_continue_says_so_and_can_still_be_declined() {
    let chat = Chat::new(vec![]);
    chat.engine
        .storage
        .insert_approval("old", "atlas", "atlas", "main-atlas", "run_command", "Run ls", None)
        .unwrap();
    let err = chat.resolve("old", ApprovalDecision::Accept).await.unwrap_err();
    assert!(err.user_message().contains("Send your message again"), "{}", err.user_message());
    assert_eq!(chat.engine.storage.count_pending_approvals(Some("atlas")).unwrap(), 1);
    chat.resolve("old", ApprovalDecision::Decline).await.unwrap();
    assert_eq!(chat.engine.storage.count_pending_approvals(Some("atlas")).unwrap(), 0);
}

fn anthropic(key: Option<&str>) -> ProviderConfig {
    ProviderConfig {
        id: "anthropic".into(),
        label: "Anthropic".into(),
        kind: ProviderKind::Anthropic,
        base_url: String::new(),
        default_model: "claude".into(),
        api_key_secret: Some("ANTHROPIC_API_KEY".into()),
        api_key_inline: key.map(str::to_owned),
        enabled: true,
    }
}

#[tokio::test]
async fn missing_api_key_is_explained_in_the_chat() {
    let data = tempfile::tempdir().unwrap();
    let engine = NomiBotEngine::open(config(data.path()), InMemorySecretStore::new()).unwrap();
    let mut agent = engine.storage.get_agent("atlas").unwrap().unwrap();
    agent.provider_id = "anthropic".into();
    engine.storage.upsert_agent(&agent).unwrap();
    let turn = engine.execute_agent_turn("atlas", "atlas", "main-atlas", "hi", vec![], vec![], None).await;
    assert!(turn.is_err());
    wait_for_text(&engine, "missing API key").await;
}

#[tokio::test]
async fn deleting_a_provider_deletes_its_key_unless_another_provider_uses_it() {
    let data = tempfile::tempdir().unwrap();
    let engine = NomiBotEngine::open(config(data.path()), InMemorySecretStore::new()).unwrap();
    let work = ProviderConfig { id: "anthropic-work".into(), ..anthropic(None) };
    dispatch(&engine, Command::UpsertProvider { provider: anthropic(Some("sk-test")) }).await.unwrap();
    dispatch(&engine, Command::UpsertProvider { provider: work }).await.unwrap();

    dispatch(&engine, Command::DeleteProvider { provider_id: "anthropic".into() }).await.unwrap();
    assert_eq!(engine.secrets.read("ANTHROPIC_API_KEY").as_deref(), Some("sk-test"));
    dispatch(&engine, Command::DeleteProvider { provider_id: "anthropic-work".into() }).await.unwrap();
    assert_eq!(engine.secrets.read("ANTHROPIC_API_KEY"), None);
}

struct LockedStore;

impl SecretStore for LockedStore {
    fn read(&self, _key: &str) -> Option<String> {
        None
    }
    fn write(&self, _key: &str, _value: &str) -> Result<(), CoreError> {
        Err(CoreError::runtime("The Keychain is locked.", true))
    }
    fn delete(&self, _key: &str) -> Result<(), CoreError> {
        Ok(())
    }
}

#[tokio::test]
async fn key_that_could_not_be_saved_is_reported() {
    let data = tempfile::tempdir().unwrap();
    let engine = NomiBotEngine::open(config(data.path()), Arc::new(LockedStore)).unwrap();
    let err = dispatch(&engine, Command::UpsertProvider { provider: anthropic(Some("sk-test")) }).await.unwrap_err();
    assert_eq!(err.user_message(), "The Keychain is locked.");
}
