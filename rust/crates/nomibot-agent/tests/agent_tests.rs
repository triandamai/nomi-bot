use nomibot_agent::*;
use nomibot_core::*;
use nomibot_llm::{FakeLlmProvider, LlmContentBlock, LlmResponse, LocalHashEmbedding, StopReason};
use nomibot_plugins::{
    register_builtin_tools, register_default_context_providers, ContextRegistry, SkillEngine,
    ToolRegistry,
};
use nomibot_storage::Storage;
use serde_json::json;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::sync::broadcast;

fn test_agent(ws: &str, perm: PermissionLevel) -> AgentProfile {
    AgentProfile {
        id: "a1".into(),
        name: "Atlas".into(),
        title: "Coordinator".into(),
        avatar_seed: "atlas".into(),
        accent_color: "#4F46E5".into(),
        system_soul: "You are Atlas.".into(),
        base_soul_id: None,
        workspace_dir: ws.to_owned(),
        runtime_kind: AgentRuntimeKind::Native,
        acp_flavor: None,
        acp_command: None,
        provider_id: "fake".into(),
        model_id: "fake-1".into(),
        permission_level: perm,
        pinned: false,
        hidden: false,
        uses_memory: true,
        max_tool_turns: 6,
        enabled_tools: vec![],
        enabled_mcp_servers: vec![],
        created_at_ms: 1,
        updated_at_ms: 1,
    }
}

fn setup_runtime(
    responses: Vec<LlmResponse>,
) -> (
    NativeEngineRuntime,
    Storage,
    broadcast::Receiver<LiveNotification>,
    tempfile::TempDir,
) {
    let tmp = tempfile::tempdir().unwrap();
    let storage = Storage::open_in_memory().unwrap();
    let tools = ToolRegistry::new();
    let skills = Arc::new(SkillEngine::new(storage.clone(), vec![]));
    register_builtin_tools(&tools, storage.clone(), skills.clone());
    let context = ContextRegistry::new();
    register_default_context_providers(&context, storage.clone());
    let (live_tx, live_rx) = broadcast::channel(64);
    let provider = Arc::new(FakeLlmProvider::new(responses));
    let embeddings = Arc::new(LocalHashEmbedding::default());
    let rt = NativeEngineRuntime::new(
        storage.clone(),
        provider,
        embeddings,
        tools,
        skills,
        context,
        live_tx,
    );
    (rt, storage, live_rx, tmp)
}

#[tokio::test]
async fn native_engine_nudges_promises_work_and_runs_tool() {
    let responses = vec![
        // First response only promises work without calling a tool -> triggers nudge!
        LlmResponse {
            content: vec![LlmContentBlock::Text(
                "I'll list the files right now.".into(),
            )],
            stop_reason: StopReason::EndTurn,
            input_tokens: 10,
            output_tokens: 5,
        },
        // Second response actually calls list_files
        LlmResponse {
            content: vec![LlmContentBlock::ToolUse {
                id: "c1".into(),
                name: "list_files".into(),
                input: json!({}),
            }],
            stop_reason: StopReason::ToolUse,
            input_tokens: 20,
            output_tokens: 8,
        },
        // Final response summarizes
        LlmResponse {
            content: vec![LlmContentBlock::Text("Directory is empty.".into())],
            stop_reason: StopReason::EndTurn,
            input_tokens: 30,
            output_tokens: 6,
        },
    ];
    let (rt, _, _, tmp) = setup_runtime(responses);
    let out = rt
        .run_turn(TurnInput {
            agent: test_agent(tmp.path().to_str().unwrap(), PermissionLevel::Confined),
            conversation_id: "a1".into(),
            thread_id: "t1".into(),
            user_text: "What files are here?".into(),
            skill_tags: vec![],
            context_refs: vec![],
            execution_context: None,
            cancel_flag: Arc::new(AtomicBool::new(false)),
        })
        .await
        .unwrap();

    match out {
        TurnOutcome::Reply { text, blocks, .. } => {
            assert_eq!(text, "Directory is empty.");
            assert!(blocks
                .iter()
                .any(|b| matches!(b, ContentBlock::ToolCall { name, .. } if name == "list_files")));
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
}

#[tokio::test]
async fn native_engine_pauses_on_destructive_tool_for_approval() {
    let responses = vec![LlmResponse {
        content: vec![LlmContentBlock::ToolUse {
            id: "c1".into(),
            name: "run_command".into(),
            input: json!({"command": "echo hi"}),
        }],
        stop_reason: StopReason::ToolUse,
        input_tokens: 10,
        output_tokens: 5,
    }];
    let (rt, storage, _, tmp) = setup_runtime(responses);
    let out = rt
        .run_turn(TurnInput {
            agent: test_agent(tmp.path().to_str().unwrap(), PermissionLevel::Confined),
            conversation_id: "a1".into(),
            thread_id: "t1".into(),
            user_text: "Run echo".into(),
            skill_tags: vec![],
            context_refs: vec![],
            execution_context: None,
            cancel_flag: Arc::new(AtomicBool::new(false)),
        })
        .await
        .unwrap();

    assert!(
        matches!(out, TurnOutcome::AwaitingApproval { ref tool_name, .. } if tool_name == "run_command")
    );
    assert_eq!(storage.count_pending_approvals(Some("a1")).unwrap(), 1);
}

#[tokio::test]
async fn task_approval_resumes_only_the_matching_tool_arguments_once() {
    let tool_use = || LlmResponse {
        content: vec![LlmContentBlock::ToolUse {
            id: "c1".into(),
            name: "run_command".into(),
            input: json!({"command": "echo approval-resumed"}),
        }],
        stop_reason: StopReason::ToolUse,
        input_tokens: 10,
        output_tokens: 5,
    };
    let responses = vec![
        tool_use(),
        tool_use(),
        LlmResponse {
            content: vec![LlmContentBlock::Text(
                "The approved command completed.".into(),
            )],
            stop_reason: StopReason::EndTurn,
            input_tokens: 12,
            output_tokens: 6,
        },
    ];
    let (runtime, storage, _, tmp) = setup_runtime(responses);
    let agent = test_agent(tmp.path().to_str().unwrap(), PermissionLevel::Confined);
    storage.upsert_agent(&agent).unwrap();
    let (organization, _, _) = storage.create_organization("Task approval", 10).unwrap();
    let (project, _) = storage
        .create_project(&organization.id, None, "Approval project", "", 20)
        .unwrap();
    let task = storage
        .apply_task_command(
            "approval-task-create",
            &Command::CreateTask {
                project_id: project.id,
                title: "Run an approved command".into(),
                description: String::new(),
                priority: TaskPriority::Normal,
                assignee: None,
            },
            30,
        )
        .unwrap();
    let CommandResult::Created { id: task_id } = task.result else {
        panic!("expected task id");
    };
    storage
        .apply_task_command(
            "approval-task-start",
            &Command::SetTaskStatus {
                task_id: task_id.clone(),
                status: TaskStatus::InProgress,
            },
            40,
        )
        .unwrap();
    let attempt = storage
        .enqueue_execution_attempt("approval-attempt-create", &task_id, 50)
        .unwrap()
        .value;
    let conversation_id = format!("task-{task_id}");
    let thread_id = format!("task-thread-{task_id}");
    let make_input = || TurnInput {
        agent: agent.clone(),
        conversation_id: conversation_id.clone(),
        thread_id: thread_id.clone(),
        user_text: "Run the approved command.".into(),
        skill_tags: Vec::new(),
        context_refs: Vec::new(),
        execution_context: Some(TaskExecutionContext {
            task_id: task_id.clone(),
            attempt_id: attempt.id.clone(),
        }),
        cancel_flag: Arc::new(AtomicBool::new(false)),
    };

    let waiting = runtime.run_turn(make_input()).await.unwrap();
    let TurnOutcome::AwaitingApproval { request_id, .. } = waiting else {
        panic!("expected an approval request");
    };
    storage
        .resolve_approval(&request_id, ApprovalDecision::Accept)
        .unwrap()
        .expect("pending task approval");
    assert!(!storage
        .consume_execution_approval(
            &task_id,
            &attempt.id,
            "a1",
            "run_command",
            &json!({"command": "echo different"}),
        )
        .unwrap());
    let resumed = runtime.run_turn(make_input()).await.unwrap();
    assert!(
        matches!(resumed, TurnOutcome::Reply { ref text, .. } if text.contains("approved command completed"))
    );
    assert_eq!(storage.count_pending_approvals(Some("a1")).unwrap(), 0);
    assert!(!storage
        .consume_execution_approval(
            &task_id,
            &attempt.id,
            "a1",
            "run_command",
            &json!({"command": "echo approval-resumed"}),
        )
        .unwrap());
}

#[tokio::test]
async fn native_engine_spawns_inline_subagent_and_streams_card() {
    let responses = vec![
        LlmResponse {
            content: vec![LlmContentBlock::ToolUse {
                id: "s1".into(),
                name: "spawn_subagent".into(),
                input: json!({"title": "Audit deps", "role": "Security", "prompt": "Check deps"}),
            }],
            stop_reason: StopReason::ToolUse,
            input_tokens: 10,
            output_tokens: 5,
        },
        // Sub-agent LLM reply
        LlmResponse {
            content: vec![LlmContentBlock::Text("All deps look clean.".into())],
            stop_reason: StopReason::EndTurn,
            input_tokens: 8,
            output_tokens: 4,
        },
        // Parent LLM final reply
        LlmResponse {
            content: vec![LlmContentBlock::Text(
                "Sub-agent reports: all deps look clean.".into(),
            )],
            stop_reason: StopReason::EndTurn,
            input_tokens: 15,
            output_tokens: 7,
        },
    ];
    let (rt, _, mut live_rx, tmp) = setup_runtime(responses);
    let out = rt
        .run_turn(TurnInput {
            agent: test_agent(tmp.path().to_str().unwrap(), PermissionLevel::Confined),
            conversation_id: "a1".into(),
            thread_id: "t1".into(),
            user_text: "Audit dependencies".into(),
            skill_tags: vec![],
            context_refs: vec![],
            execution_context: None,
            cancel_flag: Arc::new(AtomicBool::new(false)),
        })
        .await
        .unwrap();

    match out {
        TurnOutcome::Reply { blocks, .. } => {
            assert!(blocks.iter().any(|b| matches!(b, ContentBlock::SubagentCard { title, summary: Some(s), .. } if title == "Audit deps" && s.contains("clean"))));
        }
        other => panic!("unexpected: {other:?}"),
    }

    let mut saw_sub_update = false;
    while let Ok(ev) = live_rx.try_recv() {
        if matches!(ev, LiveNotification::SubagentUpdated { .. }) {
            saw_sub_update = true;
        }
    }
    assert!(saw_sub_update);
}

#[tokio::test]
async fn native_engine_handles_ask_user_card() {
    let responses = vec![LlmResponse {
        content: vec![LlmContentBlock::ToolUse {
            id: "q1".into(),
            name: "ask_user".into(),
            input: json!({"questions": [{"id": "env", "question": "Which target?", "options": ["staging", "prod"]}]}),
        }],
        stop_reason: StopReason::ToolUse,
        input_tokens: 10,
        output_tokens: 5,
    }];
    let (rt, _, _, tmp) = setup_runtime(responses);
    let out = rt
        .run_turn(TurnInput {
            agent: test_agent(tmp.path().to_str().unwrap(), PermissionLevel::Confined),
            conversation_id: "a1".into(),
            thread_id: "t1".into(),
            user_text: "Deploy now".into(),
            skill_tags: vec![],
            context_refs: vec![],
            execution_context: None,
            cancel_flag: Arc::new(AtomicBool::new(false)),
        })
        .await
        .unwrap();
    assert!(
        matches!(out, TurnOutcome::AwaitingAnswer { ref questions, .. } if questions.len() == 1)
    );
}

#[tokio::test]
async fn acp_cli_runtime_streams_json_rpc_and_subagent_updates() {
    let tmp = tempfile::tempdir().unwrap();
    let script = tmp.path().join("mock_acp.sh");
    std::fs::write(
        &script,
        r#"#!/bin/sh
read -r line
echo '{"jsonrpc":"2.0","method":"session/update","params":{"text":"Hello from "}}'
echo '{"jsonrpc":"2.0","method":"opencode/session/child_update","params":{"id":"sub-1","title":"Search repo","step":"grep Cargo.toml"}}'
echo '{"jsonrpc":"2.0","method":"session/update","params":{"text":"ACP!"}}'
echo '{"jsonrpc":"2.0","id":1,"result":{"text":"done"}}'
"#,
    )
    .unwrap();

    let (live_tx, _) = broadcast::channel(32);
    let rt = AcpCliRuntime::new(live_tx);
    let mut agent = test_agent(tmp.path().to_str().unwrap(), PermissionLevel::FullAccess);
    agent.runtime_kind = AgentRuntimeKind::AcpCli;
    agent.acp_command = Some(format!("sh {}", script.display()));

    let out = rt
        .run_turn(TurnInput {
            agent,
            conversation_id: "a1".into(),
            thread_id: "t1".into(),
            user_text: "hi".into(),
            skill_tags: vec![],
            context_refs: vec![],
            execution_context: None,
            cancel_flag: Arc::new(AtomicBool::new(false)),
        })
        .await
        .unwrap();

    match out {
        TurnOutcome::Reply { text, blocks, .. } => {
            assert_eq!(text, "Hello from ACP!");
            assert!(blocks.iter().any(
                |b| matches!(b, ContentBlock::SubagentCard { title, .. } if title == "Search repo")
            ));
        }
        other => panic!("unexpected: {other:?}"),
    }
}

#[test]
fn subscription_specs_include_claude_codex_gemini_and_opencode() {
    let specs = nomibot_agent::subscription_specs();
    let flavors: Vec<AcpFlavor> = specs.iter().map(|s| s.flavor).collect();
    assert!(flavors.contains(&AcpFlavor::ClaudeCode));
    assert!(flavors.contains(&AcpFlavor::Codex));
    assert!(flavors.contains(&AcpFlavor::GeminiCli));
    assert!(flavors.contains(&AcpFlavor::OpenCode));
    assert!(flavors.contains(&AcpFlavor::Grok));
    assert!(flavors.contains(&AcpFlavor::Antigravity));
    assert!(flavors.contains(&AcpFlavor::Muse));
    assert!(flavors.contains(&AcpFlavor::Pi));
    for s in specs {
        assert!(!s.binary.is_empty());
        assert!(!s.install_hint.is_empty());
        assert!(!s.login_cmd.is_empty());
        assert!(!s.label.is_empty());
    }
}

#[test]
fn build_cli_invocation_covers_grok_antigravity_muse_and_pi() {
    use nomibot_agent::{build_cli_invocation, parse_cli_stream_line, CliProtocol, CliStreamEvent};

    let grok = build_cli_invocation(
        AcpFlavor::Grok,
        None,
        "build api",
        "/tmp",
        "grok-code-fast-1",
    );
    assert_eq!(grok.protocol, CliProtocol::AcpJsonRpc);
    assert_eq!(grok.bin, "grok");
    assert!(grok.stdin_payload.is_some());

    let agy = build_cli_invocation(
        AcpFlavor::Antigravity,
        None,
        "refactor crate",
        "/tmp",
        "gemini-4-neon-high",
    );
    assert_eq!(agy.protocol, CliProtocol::AntigravityStreamJson);
    assert_eq!(agy.bin, "agy");
    assert!(agy.stdin_payload.is_none());
    assert_eq!(
        agy.args,
        vec![
            "--output-format".to_owned(),
            "stream-json".to_owned(),
            "--model".to_owned(),
            "gemini-4-neon-high".to_owned(),
            "-p".to_owned(),
            "refactor crate".to_owned(),
        ]
    );

    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::AntigravityStreamJson,
            r#"{"event":"step_update","step_update":{"step_index":1,"state":"ACTIVE","step_type":"agent_response","text_delta":"Hi there"}}"#,
        ),
        Some(CliStreamEvent::TextDelta("Hi there".into()))
    );
    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::AntigravityStreamJson,
            r#"{"event":"result","result":{"status":"SUCCESS","response":"Hi there, friend!\n"}}"#,
        ),
        Some(CliStreamEvent::FallbackText("Hi there, friend!\n".into()))
    );
    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::AntigravityStreamJson,
            r#"{"type":"message","role":"assistant","content":"Hello from agy","delta":true}"#,
        ),
        Some(CliStreamEvent::TextDelta("Hello from agy".into()))
    );
    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::AntigravityStreamJson,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Chunk"}}}"#,
        ),
        Some(CliStreamEvent::TextDelta("Chunk".into()))
    );
    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::AntigravityStreamJson,
            r#"{"type":"result","result":"Done"}"#,
        ),
        Some(CliStreamEvent::Done)
    );

    let muse = build_cli_invocation(AcpFlavor::Muse, None, "write tests", "/tmp", "default");
    assert_eq!(muse.protocol, CliProtocol::AcpJsonRpc);
    assert_eq!(muse.bin, "muse");
    assert!(muse.stdin_payload.is_some());

    let pi = build_cli_invocation(AcpFlavor::Pi, None, "fix bug", "/tmp", "default");
    assert_eq!(pi.protocol, CliProtocol::PiJson);
    assert_eq!(pi.bin, "pi");
    assert!(pi.stdin_payload.is_none());
    assert!(pi.args.contains(&"--mode".to_owned()));
    assert!(pi.args.contains(&"json".to_owned()));

    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::PiJson,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta","delta":"Pi says hi"}}"#,
        ),
        Some(CliStreamEvent::TextDelta("Pi says hi".into()))
    );
}

#[test]
fn real_model_parsers_handle_agy_openai_anthropic_gemini_and_ollama() {
    use nomibot_agent::{
        parse_anthropic_models_json, parse_cli_models_output, parse_gemini_models_json,
        parse_ollama_tags_json, parse_openai_models_json,
    };

    let agy_raw = "\r⠋ Fetching available models...\r⠙ Fetching available models...\rgemini-4-neon-high            Gemini Neon (High)\nclaude-opus-5-5-high          Claude Opus 5.5 (High)\n";
    let agy_models = parse_cli_models_output(agy_raw);
    assert_eq!(agy_models.len(), 2);
    assert_eq!(agy_models[0].id, "gemini-4-neon-high");
    assert_eq!(agy_models[0].label, "Gemini Neon (High)");
    assert_eq!(agy_models[1].id, "claude-opus-5-5-high");

    let openai = parse_openai_models_json(r#"{"data":[{"id":"gpt-5"},{"id":"o3"}]}"#).unwrap();
    assert_eq!(openai.len(), 2);
    assert_eq!(openai[0].id, "gpt-5");

    let anthropic = parse_anthropic_models_json(
        r#"{"data":[{"id":"claude-sonnet-4-20250514","display_name":"Claude Sonnet 4"}]}"#,
    )
    .unwrap();
    assert_eq!(anthropic[0].id, "claude-sonnet-4-20250514");
    assert_eq!(anthropic[0].label, "Claude Sonnet 4");

    let gemini = parse_gemini_models_json(
        r#"{"models":[{"name":"models/gemini-2.5-pro","displayName":"Gemini 2.5 Pro"}]}"#,
    )
    .unwrap();
    assert_eq!(gemini[0].id, "gemini-2.5-pro");
    assert_eq!(gemini[0].label, "Gemini 2.5 Pro");

    let ollama = parse_ollama_tags_json(
        r#"{"models":[{"name":"llama3.2:latest"},{"name":"qwen2.5-coder:14b"}]}"#,
    )
    .unwrap();
    assert_eq!(ollama.len(), 2);
    assert_eq!(ollama[0].id, "llama3.2:latest");
}

#[tokio::test]
async fn api_model_discovery_uses_the_connected_account_and_redacts_auth_failures() {
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/models"))
        .and(header("authorization", "Bearer fixture-secret"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [
                {"id": "zeta-model"},
                {"id": "alpha-model"}
            ]
        })))
        .mount(&server)
        .await;

    let models = fetch_api_models(
        ProviderKind::OpenAiCompatible,
        &server.uri(),
        Some("fixture-secret"),
    )
    .await
    .unwrap();
    assert_eq!(
        models.iter().map(|model| model.id.as_str()).collect::<Vec<_>>(),
        vec!["alpha-model", "zeta-model"]
    );

    let gemini_server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1beta/models"))
        .and(header("x-goog-api-key", "fixture-gemini-secret"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "models": [
                {"name": "models/gemini-4-flash", "displayName": "Gemini 4 Flash"}
            ]
        })))
        .mount(&gemini_server)
        .await;
    let gemini_base = format!("{}/v1beta", gemini_server.uri());
    let gemini_models = fetch_api_models(
        ProviderKind::Gemini,
        &gemini_base,
        Some("fixture-gemini-secret"),
    )
    .await
    .unwrap();
    assert_eq!(gemini_models[0].id, "gemini-4-flash");
    assert_eq!(gemini_models[0].label, "Gemini 4 Flash");

    let unauthorized = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/models"))
        .respond_with(ResponseTemplate::new(401).set_body_string("fixture-secret rejected"))
        .mount(&unauthorized)
        .await;
    let error = fetch_api_models(
        ProviderKind::OpenAiCompatible,
        &unauthorized.uri(),
        Some("fixture-secret"),
    )
    .await
    .unwrap_err();
    assert!(error.contains("401"));
    assert!(!error.contains("fixture-secret"));
}

#[test]
fn build_cli_invocation_selects_native_streaming_protocol_and_custom_override() {
    use nomibot_agent::{build_cli_invocation, CliProtocol};

    let claude = build_cli_invocation(AcpFlavor::ClaudeCode, None, "hello world", "/tmp", "sonnet");
    assert_eq!(claude.protocol, CliProtocol::ClaudeStreamJson);
    assert_eq!(claude.bin, "claude");
    assert!(claude.stdin_payload.is_none());
    assert!(claude.args.contains(&"--output-format".to_owned()));
    assert!(claude.args.contains(&"stream-json".to_owned()));

    let codex = build_cli_invocation(AcpFlavor::Codex, None, "check diff", "/tmp", "gpt-5");
    assert_eq!(codex.protocol, CliProtocol::CodexJsonl);
    assert_eq!(codex.bin, "codex");
    assert!(codex.stdin_payload.is_none());
    assert!(codex.args.contains(&"exec".to_owned()));
    assert!(codex.args.contains(&"--json".to_owned()));

    let gemini = build_cli_invocation(
        AcpFlavor::GeminiCli,
        None,
        "summarize",
        "/tmp",
        "gemini-2.5-pro",
    );
    assert_eq!(gemini.protocol, CliProtocol::GeminiStreamJson);
    assert_eq!(gemini.bin, "gemini");
    assert!(gemini.stdin_payload.is_none());
    assert!(gemini.args.contains(&"stream-json".to_owned()));

    let opencode = build_cli_invocation(AcpFlavor::OpenCode, None, "hi", "/tmp", "default");
    assert_eq!(opencode.protocol, CliProtocol::OpenCodeJson);
    assert_eq!(opencode.bin, "opencode");
    assert!(opencode.stdin_payload.is_none());

    let custom = build_cli_invocation(
        AcpFlavor::ClaudeCode,
        Some("sh /tmp/fake.sh"),
        "hi",
        "/tmp",
        "sonnet",
    );
    assert_eq!(custom.protocol, CliProtocol::AcpJsonRpc);
    assert_eq!(custom.bin, "sh");
    assert!(custom.stdin_payload.is_some());
}

#[test]
fn parse_cli_stream_line_handles_claude_codex_gemini_opencode_and_acp() {
    use nomibot_agent::{parse_cli_stream_line, CliProtocol, CliStreamEvent};

    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::ClaudeStreamJson,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hi "}}}"#,
        ),
        Some(CliStreamEvent::TextDelta("Hi ".into()))
    );
    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::ClaudeStreamJson,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"plan"}}}"#,
        ),
        Some(CliStreamEvent::ThinkingDelta("plan".into()))
    );
    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::ClaudeStreamJson,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Full reply"}]}}"#,
        ),
        Some(CliStreamEvent::FallbackText("Full reply".into()))
    );
    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::ClaudeStreamJson,
            r#"{"type":"result","is_error":true,"result":"Please run claude login"}"#,
        ),
        Some(CliStreamEvent::Error("Please run claude login".into()))
    );

    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::CodexJsonl,
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"Codex reply"}}"#,
        ),
        Some(CliStreamEvent::FallbackText("Codex reply".into()))
    );
    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::CodexJsonl,
            r#"{"type":"item.updated","item":{"type":"agent_message","delta":"part"}}"#,
        ),
        Some(CliStreamEvent::TextDelta("part".into()))
    );

    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::GeminiStreamJson,
            r#"{"type":"message","role":"assistant","content":"Gem ","delta":true}"#,
        ),
        Some(CliStreamEvent::TextDelta("Gem ".into()))
    );
    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::GeminiStreamJson,
            r#"{"type":"message","role":"assistant","content":"Full gem","delta":false}"#,
        ),
        Some(CliStreamEvent::FallbackText("Full gem".into()))
    );

    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::OpenCodeJson,
            r#"{"type":"text","part":{"text":"OpenCode ok"}}"#,
        ),
        Some(CliStreamEvent::TextDelta("OpenCode ok".into()))
    );

    assert_eq!(
        parse_cli_stream_line(
            CliProtocol::AcpJsonRpc,
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"text":"acp!"}}"#,
        ),
        Some(CliStreamEvent::TextDelta("acp!".into()))
    );
}

#[test]
fn project_work_may_save_files_in_its_folder_but_never_skips_all_checks() {
    use nomibot_agent::{build_cli_invocation, build_project_invocation};
    let build = |flavor, level| {
        build_project_invocation(flavor, None, "build it", "/tmp", "default", level).args
    };
    let has = |args: &[String], pair: [&str; 2]| args.windows(2).any(|w| w == pair);

    for level in [PermissionLevel::Confined, PermissionLevel::FullAccess] {
        let claude = build(AcpFlavor::ClaudeCode, level);
        assert!(has(&claude, ["--permission-mode", "acceptEdits"]));
        let codex = build(AcpFlavor::Codex, level);
        assert_eq!(codex[0], "exec");
        assert!(has(&codex, ["--sandbox", "workspace-write"]));
        assert!(codex.contains(&"--skip-git-repo-check".to_owned()));
        let gemini = build(AcpFlavor::GeminiCli, level);
        assert!(has(&gemini, ["--approval-mode", "auto_edit"]));
        for args in [&claude, &codex] {
            assert_eq!(args.last().unwrap(), "build it");
        }
        for args in [claude, codex, gemini] {
            let all = args.join(" ").to_lowercase();
            assert!(!all.contains("bypass") && !all.contains("yolo") && !all.contains("danger"));
        }
    }
    // Someone who wants to be asked first is not overruled, and neither is their own command.
    let plain = build_cli_invocation(AcpFlavor::ClaudeCode, None, "build it", "/tmp", "default");
    assert_eq!(build(AcpFlavor::ClaudeCode, PermissionLevel::Ask), plain.args);
    let own = build_project_invocation(
        AcpFlavor::ClaudeCode,
        Some("sh fake.sh"),
        "x",
        "/tmp",
        "default",
        PermissionLevel::Confined,
    );
    assert_eq!(own.args, ["fake.sh"]);
}
