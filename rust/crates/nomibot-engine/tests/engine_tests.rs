use nomibot_core::*;
use nomibot_engine::{EngineConfig, EngineGatewayAdapter, NomiBotEngine};
use nomibot_host_gateway::{build_gateway_router, build_local_automation_router, GatewayState};
use nomibot_llm::FakeLlmProvider;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

fn test_engine() -> Arc<NomiBotEngine> {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = EngineConfig {
        host_id: "host-test".into(),
        host_name: "Test Mac".into(),
        data_dir: PathBuf::from(tmp.path()),
        listen_addr: "127.0.0.1:0".into(),
    };
    let provider = Arc::new(FakeLlmProvider::from_texts(["Hello from Atlas via NomiBot engine!"]));
    NomiBotEngine::open_in_memory_with_provider(cfg, provider).unwrap()
}

fn cmd(id: &str, command: Command) -> CommandEnvelope {
    CommandEnvelope { schema_version: 1, command_id: id.into(), issued_at_ms: 1_000, host_id: None, command }
}

#[tokio::test]
async fn engine_seeds_starter_crew_and_executes_command_driven_chat() {
    let engine = test_engine();
    let ov = engine.query_snapshot(SnapshotQuery::WorkspaceOverview).unwrap();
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
                target: ConversationTarget::Agent { agent_id: "atlas".into(), thread_id: None },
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
            if c.messages.iter().any(|m| m.role == MessageRole::Assistant && m.text.contains("Hello from Atlas")) {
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
        .dispatch_command(cmd("p1", Command::GeneratePairingToken { label: Some("iPhone".into()) }))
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
        axum::serve(listener, build_gateway_router(state)).await.unwrap();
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
        axum::serve(listener2, build_local_automation_router(auto_state, "local-tok".into()))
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
