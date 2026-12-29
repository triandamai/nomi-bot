use nomibot_core::*;
use nomibot_engine::{EngineConfig, EngineGatewayAdapter, NomiBotEngine};
use nomibot_host_gateway::{build_gateway_router, build_local_automation_router, GatewayState};
use nomibot_llm::FakeLlmProvider;
use nomibot_plugins::{InMemorySecretStore, SecretStore};
use nomibot_storage::Storage;
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

struct UnreadablePersistentSecretStore;

impl SecretStore for UnreadablePersistentSecretStore {
    fn read(&self, _key: &str) -> Option<String> {
        None
    }

    fn write(&self, _key: &str, _value: &str) {}

    fn delete(&self, _key: &str) {}

    fn supports_secure_persistence(&self) -> bool {
        true
    }
}

#[derive(Default)]
struct WritablePersistentSecretStore(Mutex<HashMap<String, String>>);

impl SecretStore for WritablePersistentSecretStore {
    fn read(&self, key: &str) -> Option<String> {
        self.0.lock().ok()?.get(key).cloned()
    }

    fn write(&self, key: &str, value: &str) {
        if let Ok(mut values) = self.0.lock() {
            values.insert(key.to_owned(), value.to_owned());
        }
    }

    fn delete(&self, key: &str) {
        if let Ok(mut values) = self.0.lock() {
            values.remove(key);
        }
    }

    fn supports_secure_persistence(&self) -> bool {
        true
    }
}

fn test_engine() -> Arc<NomiBotEngine> {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = EngineConfig {
        host_id: "host-test".into(),
        host_name: "Test Mac".into(),
        data_dir: PathBuf::from(tmp.path()),
        listen_addr: "127.0.0.1:0".into(),
    };
    let provider = Arc::new(FakeLlmProvider::from_texts([
        "Hello from Atlas via NomiBot engine!",
    ]));
    NomiBotEngine::open_in_memory_with_provider(cfg, provider).unwrap()
}

fn cmd(id: &str, command: Command) -> CommandEnvelope {
    CommandEnvelope {
        schema_version: 1,
        command_id: id.into(),
        issued_at_ms: 1_000,
        host_id: None,
        command,
    }
}

#[tokio::test]
async fn provider_upsert_moves_inline_key_to_secret_store_and_redacts_snapshot() {
    let engine = test_engine();
    engine
        .dispatch_command(CommandEnvelope {
            schema_version: CURRENT_COMMAND_SCHEMA_VERSION,
            command_id: "provider-save".into(),
            issued_at_ms: 1_000,
            host_id: None,
            command: Command::UpsertProvider {
                provider: ProviderConfig {
                    id: "custom".into(),
                    label: "Custom".into(),
                    kind: ProviderKind::OpenAiCompatible,
                    base_url: "https://example.test/v1".into(),
                    default_model: "model-a".into(),
                    api_key_secret: None,
                    api_key_inline: Some("sensitive-provider-key".into()),
                    enabled: true,
                },
            },
        })
        .await
        .unwrap();

    assert_eq!(
        engine.secrets.read("provider:custom").as_deref(),
        Some("sensitive-provider-key")
    );
    let providers = engine.storage.list_providers().unwrap();
    let provider = providers
        .iter()
        .find(|provider| provider.id == "custom")
        .unwrap();
    assert_eq!(provider.api_key_inline, None);
    assert_eq!(provider.api_key_secret.as_deref(), Some("provider:custom"));
    let account = engine
        .storage
        .get_provider_account("custom")
        .unwrap()
        .unwrap();
    assert_eq!(account.provider_id, ProviderKind::OpenAiCompatible);
    assert_eq!(account.auth_method, ProviderAuthMethod::CredentialReference);
    assert_eq!(account.credential_ref.as_deref(), Some("provider:custom"));
    let legacy_inline: Option<String> = engine
        .storage
        .with_conn(|conn| {
            Ok(conn
                .query_row(
                    "SELECT legacy_inline_credential FROM provider_accounts WHERE id = 'custom'",
                    [],
                    |row| row.get(0),
                )
                .unwrap())
        })
        .unwrap();
    assert_eq!(legacy_inline, None);
    let plugins = engine.query_snapshot(SnapshotQuery::PluginsStudio).unwrap();
    let SnapshotData::PluginsStudio(plugins) = plugins.data else {
        panic!("expected provider studio snapshot");
    };
    let provider = plugins
        .providers
        .iter()
        .find(|provider| provider.id == "custom")
        .unwrap();
    assert_eq!(provider.api_key_inline, None);
}

#[test]
fn engine_startup_loads_legacy_provider_keys_without_erasing_before_secure_storage_exists() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open_at(temp.path()).unwrap();
    storage
        .with_conn_mut(|conn| {
            conn.execute(
                "INSERT INTO provider_accounts
                 (id, provider_id, label, base_url, default_model_id, auth_method,
                  credential_ref, legacy_inline_credential, enabled)
                 VALUES ('legacy', 'open_ai_compatible', 'Legacy', '', 'model-a',
                         'credential_reference', 'provider:legacy', 'old-key', 1)",
                [],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
    drop(storage);

    let secret_store = InMemorySecretStore::new();
    let config = EngineConfig {
        host_id: "legacy-host".into(),
        host_name: "Legacy host".into(),
        data_dir: PathBuf::from(temp.path()),
        listen_addr: "127.0.0.1:0".into(),
    };
    let engine = NomiBotEngine::open(config, secret_store.clone()).unwrap();
    assert_eq!(
        secret_store.read("provider:legacy").as_deref(),
        Some("old-key")
    );
    let providers = engine.storage.list_providers().unwrap();
    let provider = providers
        .iter()
        .find(|provider| provider.id == "legacy")
        .unwrap();
    assert_eq!(provider.api_key_secret.as_deref(), Some("provider:legacy"));
    assert_eq!(provider.api_key_inline, None);
    let persisted_inline: Option<String> = engine
        .storage
        .with_conn(|conn| {
            Ok(conn
                .query_row(
                    "SELECT legacy_inline_credential FROM provider_accounts WHERE id = 'legacy'",
                    [],
                    |row| row.get(0),
                )
                .unwrap())
        })
        .unwrap();
    assert_eq!(persisted_inline.as_deref(), Some("old-key"));
    let plugins = engine.query_snapshot(SnapshotQuery::PluginsStudio).unwrap();
    let SnapshotData::PluginsStudio(plugins) = plugins.data else {
        panic!("expected provider studio snapshot");
    };
    let provider = plugins
        .providers
        .iter()
        .find(|provider| provider.id == "legacy")
        .unwrap();
    assert_eq!(provider.api_key_secret.as_deref(), Some("provider:legacy"));
    assert_eq!(provider.api_key_inline, None);
}

#[test]
fn engine_keeps_legacy_database_key_when_secure_store_cannot_read_back_write() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open_at(temp.path()).unwrap();
    storage
        .with_conn_mut(|conn| {
            conn.execute(
                "INSERT INTO provider_accounts
                 (id, provider_id, label, base_url, default_model_id, auth_method,
                  credential_ref, legacy_inline_credential, enabled)
                 VALUES ('legacy', 'open_ai_compatible', 'Legacy', '', 'model-a',
                         'credential_reference', 'provider:legacy', 'old-key', 1)",
                [],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
    drop(storage);

    let config = EngineConfig {
        host_id: "legacy-host".into(),
        host_name: "Legacy host".into(),
        data_dir: PathBuf::from(temp.path()),
        listen_addr: "127.0.0.1:0".into(),
    };
    let engine = NomiBotEngine::open(config, Arc::new(UnreadablePersistentSecretStore)).unwrap();
    let persisted_inline: Option<String> = engine
        .storage
        .with_conn(|conn| {
            Ok(conn
                .query_row(
                    "SELECT legacy_inline_credential FROM provider_accounts WHERE id = 'legacy'",
                    [],
                    |row| row.get(0),
                )
                .unwrap())
        })
        .unwrap();
    assert_eq!(persisted_inline.as_deref(), Some("old-key"));
}

#[test]
fn engine_clears_legacy_database_key_after_verified_secure_migration() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::open_at(temp.path()).unwrap();
    storage
        .with_conn_mut(|conn| {
            conn.execute(
                "INSERT INTO provider_accounts
                 (id, provider_id, label, base_url, default_model_id, auth_method,
                  credential_ref, legacy_inline_credential, enabled)
                 VALUES ('legacy', 'open_ai_compatible', 'Legacy', '', 'model-a',
                         'credential_reference', 'provider:legacy', 'old-key', 1)",
                [],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
    drop(storage);

    let secrets = Arc::new(WritablePersistentSecretStore::default());
    let config = EngineConfig {
        host_id: "legacy-host".into(),
        host_name: "Legacy host".into(),
        data_dir: PathBuf::from(temp.path()),
        listen_addr: "127.0.0.1:0".into(),
    };
    let engine = NomiBotEngine::open(config, secrets.clone()).unwrap();

    assert_eq!(secrets.read("provider:legacy").as_deref(), Some("old-key"));
    let persisted_inline: Option<String> = engine
        .storage
        .with_conn(|conn| {
            Ok(conn
                .query_row(
                    "SELECT legacy_inline_credential FROM provider_accounts WHERE id = 'legacy'",
                    [],
                    |row| row.get(0),
                )
                .unwrap())
        })
        .unwrap();
    assert_eq!(persisted_inline, None);
}

#[tokio::test]
async fn provider_upsert_rejects_secret_store_that_does_not_retain_key() {
    let temp = tempfile::tempdir().unwrap();
    let config = EngineConfig {
        host_id: "unreadable-host".into(),
        host_name: "Unreadable host".into(),
        data_dir: PathBuf::from(temp.path()),
        listen_addr: "127.0.0.1:0".into(),
    };
    let engine = NomiBotEngine::open(config, Arc::new(UnreadablePersistentSecretStore)).unwrap();
    let result = engine
        .dispatch_command(CommandEnvelope {
            schema_version: CURRENT_COMMAND_SCHEMA_VERSION,
            command_id: "provider-save-failed".into(),
            issued_at_ms: 1_000,
            host_id: None,
            command: Command::UpsertProvider {
                provider: ProviderConfig {
                    id: "custom".into(),
                    label: "Custom".into(),
                    kind: ProviderKind::OpenAiCompatible,
                    base_url: "https://example.test/v1".into(),
                    default_model: "model-a".into(),
                    api_key_secret: None,
                    api_key_inline: Some("sensitive-provider-key".into()),
                    enabled: true,
                },
            },
        })
        .await;

    let error = result.unwrap_err().to_string();
    assert!(error.contains("secret store"));
    assert!(!error.contains("sensitive-provider-key"));
    assert!(engine
        .storage
        .list_providers()
        .unwrap()
        .iter()
        .all(|provider| provider.id != "custom"));
}

#[tokio::test]
async fn engine_seeds_starter_crew_and_executes_command_driven_chat() {
    let engine = test_engine();
    let ov = engine
        .query_snapshot(SnapshotQuery::WorkspaceOverview)
        .unwrap();
    match ov.data {
        SnapshotData::WorkspaceOverview(s) => {
            assert_eq!(s.agents.len(), 3);
            assert_eq!(s.channels.len(), 1);
            assert!(s.skills_count >= 1);
        }
        other => panic!("unexpected: {other:?}"),
    }

    let sent = engine
        .dispatch_command(cmd(
            "m1",
            Command::SendMessage {
                target: ConversationTarget::Agent {
                    agent_id: "atlas".into(),
                    thread_id: None,
                },
                text: "Say hi".into(),
                attachments: vec![],
                skill_tags: vec![],
                context_refs: vec![],
            },
        ))
        .await
        .unwrap();
    assert!(matches!(sent.result, CommandResult::MessageQueued { .. }));

    // Wait briefly for the spawned turn to finish
    let mut got_reply = false;
    for _ in 0..50 {
        let conv = engine
            .query_snapshot(SnapshotQuery::Conversation {
                conversation_id: "atlas".into(),
                thread_id: None,
                limit: Some(20),
            })
            .unwrap();
        if let SnapshotData::Conversation(c) = conv.data {
            if c.messages
                .iter()
                .any(|m| m.role == MessageRole::Assistant && m.text.contains("Hello from Atlas"))
            {
                got_reply = true;
                break;
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(got_reply, "expected Atlas assistant reply to be saved");
}

#[tokio::test]
async fn host_gateway_pairing_remote_command_mcp_and_anti_dns_rebinding() {
    let engine = test_engine();
    let pair_out = engine
        .dispatch_command(cmd(
            "p1",
            Command::GeneratePairingToken {
                label: Some("iPhone".into()),
            },
        ))
        .await
        .unwrap();
    let CommandResult::PairingCode { code, .. } = pair_out.result else {
        panic!("expected pairing code");
    };

    let grant_out = engine
        .dispatch_command(cmd(
            "g1",
            Command::UpsertMcpServerGrant {
                grant: IncomingMcpGrant {
                    id: "grant-1".into(),
                    client_name: "Cursor".into(),
                    token_hash: None,
                    preset: McpGrantPreset::ReadOnly,
                    allowed_agent_ids: vec!["atlas".into()],
                    allowed_workflow_ids: vec![],
                    daily_call_limit: 10,
                    calls_used_today: 0,
                    revoked: false,
                    created_at_ms: 1,
                },
            },
        ))
        .await
        .unwrap();
    let CommandResult::ExportedJson { payload } = grant_out.result else {
        panic!("expected grant token");
    };
    let mcp_tok = payload["token"].as_str().unwrap().to_owned();

    let state = GatewayState {
        storage: engine.storage.clone(),
        engine: Arc::new(EngineGatewayAdapter(engine.clone())),
        mcp_server: engine.mcp_server.clone(),
    };

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, build_gateway_router(state))
            .await
            .unwrap();
    });

    let client = nomibot_plugins::build_plugin_http_client(10);
    let base = format!("http://{addr}");

    // 1. Unauthorized command refused
    let unauth = client
        .post(format!("{base}/v1/query"))
        .json(&SnapshotQuery::AgentList)
        .send()
        .await
        .unwrap();
    assert_eq!(unauth.status(), 401);

    // 2. Pair device
    let pair_resp: serde_json::Value = client
        .post(format!("{base}/v1/pair"))
        .json(&json!({"pairing_code": code, "device_name": "iPhone 17", "platform": "ios"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let tok = pair_resp["token"].as_str().unwrap();

    // 3. Authenticated remote query succeeds
    let snap: SnapshotResponse = client
        .post(format!("{base}/v1/query"))
        .bearer_auth(tok)
        .json(&SnapshotQuery::AgentList)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(matches!(snap.data, SnapshotData::AgentList(ref l) if l.agents.len() == 3));

    // 4. Scoped incoming MCP call succeeds & returns only atlas
    let mcp_resp: serde_json::Value = client
        .post(format!("{base}/mcp"))
        .bearer_auth(&mcp_tok)
        .json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_agents","arguments":{}}}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let text = mcp_resp["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("Atlas") && !text.contains("Forge"));

    server.abort();

    // 5. Anti-DNS-rebinding loopback server rejects Origin header with 403
    let auto_state = GatewayState {
        storage: engine.storage.clone(),
        engine: Arc::new(EngineGatewayAdapter(engine.clone())),
        mcp_server: engine.mcp_server.clone(),
    };
    let listener2 = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr2 = listener2.local_addr().unwrap();
    let server2 = tokio::spawn(async move {
        axum::serve(
            listener2,
            build_local_automation_router(auto_state, "local-tok".into()),
        )
        .await
        .unwrap();
    });
    let rebind = client
        .post(format!("http://{addr2}/v1/command"))
        .header("origin", "https://evil.example")
        .bearer_auth("local-tok")
        .json(&cmd("x", Command::GeneratePairingToken { label: None }))
        .send()
        .await
        .unwrap();
    assert_eq!(rebind.status(), 403);
    server2.abort();
}
