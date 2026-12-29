use nomibot_core::*;
use nomibot_plugins::*;
use nomibot_storage::{hash_token, Storage};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn test_ctx(ws: std::path::PathBuf, confined: bool) -> ToolContext {
    ToolContext {
        agent_id: "agent-1".into(),
        agent_name: "Atlas".into(),
        conversation_id: "conv-1".into(),
        thread_id: "t-1".into(),
        workspace_dir: ws,
        confined,
    }
}

#[test]
fn capability_registry_reports_registered_tools_and_unavailable_capabilities() {
    let storage = Storage::open_in_memory().unwrap();
    let skills = Arc::new(SkillEngine::new(storage.clone(), vec![]));
    let tools = ToolRegistry::new();
    register_builtin_tools(&tools, storage, skills);

    let capabilities = tools.list_capabilities();
    assert_eq!(capabilities.len(), CapabilityId::ALL.len());
    assert!(!tools.bind_capability(CapabilityId::PresentationCreate, "missing_tool"));
    let code_execute = capabilities
        .iter()
        .find(|capability| capability.id == CapabilityId::CodeExecute)
        .unwrap();
    assert!(code_execute.available);
    assert_eq!(code_execute.tool_names, vec!["run_command"]);

    let code_repository = capabilities
        .iter()
        .find(|capability| capability.id == CapabilityId::CodeRepository)
        .unwrap();
    assert!(code_repository.available);
    assert_eq!(
        code_repository.tool_names,
        vec!["edit_file", "list_files", "read_file", "write_file"]
    );

    let presentations = capabilities
        .iter()
        .find(|capability| capability.id == CapabilityId::PresentationCreate)
        .unwrap();
    assert!(!presentations.available);
    assert!(presentations.tool_names.is_empty());

    assert_eq!(
        serde_json::to_string(&CapabilityId::CodeExecute).unwrap(),
        "\"code.execute\""
    );
    tools.unregister("run_command");
    let code_execute = tools
        .list_capabilities()
        .into_iter()
        .find(|capability| capability.id == CapabilityId::CodeExecute)
        .unwrap();
    assert!(!code_execute.available);
}

#[tokio::test]
async fn http_tool_interpolates_secrets_and_json_pointer() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/weather/Bali"))
        .and(header("authorization", "Bearer super-secret"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "current": { "temp_c": 29 }
        })))
        .mount(&server)
        .await;

    let secrets = InMemorySecretStore::new();
    secrets.write("WEATHER_KEY", "super-secret");
    let mut headers = HashMap::new();
    headers.insert("Authorization".into(), "Bearer ${secret:WEATHER_KEY}".into());

    let manifest = CustomToolManifest {
        id: "w1".into(),
        name: "weather".into(),
        description: "Get temp".into(),
        kind: CustomToolKind::Http,
        input_schema: json!({"type":"object"}),
        read_only: true,
        destructive: false,
        method: Some("GET".into()),
        url_template: Some(format!("{}/weather/{{city}}", server.uri())),
        headers,
        body_template: None,
        output_pointer: Some("/current/temp_c".into()),
        wasm_path: None,
        wasm_export: None,
        command: None,
        args: vec![],
        enabled: true,
    };

    let plugin = HttpToolPlugin::new(manifest, build_plugin_http_client(10), secrets);
    let tmp = tempfile::tempdir().unwrap();
    let out = plugin.execute(&test_ctx(tmp.path().to_path_buf(), true), json!({"city": "Bali"})).await;
    assert!(!out.is_error, "{}", out.text);
    assert_eq!(out.text, "29");
}

#[tokio::test]
async fn wasm_tool_executes_sandboxed_module_with_wasmi() {
    // Minimal valid WASM binary exporting `(func (export "run") (param i32 i32) (result i32) local.get 0 local.get 1 i32.add)`.
    let wasm_add: Vec<u8> = vec![
        0x00, 0x61, 0x73, 0x6d, // magic \0asm
        0x01, 0x00, 0x00, 0x00, // version 1
        // Type section: 1 type (i32, i32) -> i32
        0x01, 0x07, 0x01, 0x60, 0x02, 0x7f, 0x7f, 0x01, 0x7f,
        // Function section: 1 func of type 0
        0x03, 0x02, 0x01, 0x00,
        // Export section: export "run" as func 0
        0x07, 0x07, 0x01, 0x03, b'r', b'u', b'n', 0x00, 0x00,
        // Code section: body = local.get 0, local.get 1, i32.add, end
        0x0a, 0x09, 0x01, 0x07, 0x00, 0x20, 0x00, 0x20, 0x01, 0x6a, 0x0b,
    ];

    let manifest = CustomToolManifest {
        id: "wasm-add".into(),
        name: "wasm_add".into(),
        description: "Adds two ints in sandbox".into(),
        kind: CustomToolKind::Wasm,
        input_schema: json!({"type":"object"}),
        read_only: true,
        destructive: false,
        method: None,
        url_template: None,
        headers: HashMap::new(),
        body_template: None,
        output_pointer: None,
        wasm_path: Some("inline.wasm".into()),
        wasm_export: Some("run".into()),
        command: None,
        args: vec![],
        enabled: true,
    };

    let plugin = WasmToolPlugin::from_bytes(manifest, wasm_add);
    let tmp = tempfile::tempdir().unwrap();
    let out = plugin.execute(&test_ctx(tmp.path().to_path_buf(), true), json!({"a": 19, "b": 23})).await;
    assert!(!out.is_error, "{}", out.text);
    assert_eq!(out.text, "42");
}

#[tokio::test]
async fn script_tool_and_confined_path_guard() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(resolve_safe_path(tmp.path(), "../etc/passwd", true).is_err());
    assert!(resolve_safe_path(tmp.path(), "notes/a.md", true).is_ok());

    let manifest = CustomToolManifest {
        id: "echo".into(),
        name: "echo_tool".into(),
        description: "Echoes stdin".into(),
        kind: CustomToolKind::Script,
        input_schema: json!({"type":"object"}),
        read_only: true,
        destructive: false,
        method: None,
        url_template: None,
        headers: HashMap::new(),
        body_template: None,
        output_pointer: None,
        wasm_path: None,
        wasm_export: None,
        command: Some("cat".into()),
        args: vec![],
        enabled: true,
    };
    let plugin = ScriptToolPlugin::new(manifest);
    let out = plugin.execute(&test_ctx(tmp.path().to_path_buf(), true), json!({"hi": "nomibot"})).await;
    assert!(!out.is_error);
    assert!(out.text.contains("nomibot"));
}

#[tokio::test]
async fn mcp_http_client_discovers_and_registers_tools() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .respond_with(|req: &wiremock::Request| {
            let body: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_default();
            match body["method"].as_str().unwrap_or("") {
                "initialize" => ResponseTemplate::new(200)
                    .insert_header("mcp-session-id", "sess-1")
                    .set_body_json(json!({"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18"}})),
                "tools/list" => ResponseTemplate::new(200).set_body_json(json!({
                    "jsonrpc":"2.0","id":2,
                    "result":{"tools":[{"name":"ping","description":"Ping server","inputSchema":{"type":"object"},"annotations":{"readOnlyHint":true}}]}
                })),
                "tools/call" => ResponseTemplate::new(200).set_body_json(json!({
                    "jsonrpc":"2.0","id":2,
                    "result":{"content":[{"type":"text","text":"pong"}]}
                })),
                _ => ResponseTemplate::new(200).set_body_json(json!({})),
            }
        })
        .mount(&server)
        .await;

    let registry = ToolRegistry::new();
    let cfg = McpServerConfig {
        id: "srv1".into(),
        name: "Demo".into(),
        transport: McpTransport::Http,
        url: Some(format!("{}/mcp", server.uri())),
        command: None,
        args: vec![],
        cwd: None,
        env_keys: vec![],
        headers: HashMap::new(),
        bearer_secret_key: None,
        enabled: true,
        discovered_tools: 0,
    };
    let count = sync_mcp_server_tools(&registry, cfg, build_plugin_http_client(10), InMemorySecretStore::new())
        .await
        .unwrap();
    assert_eq!(count, 1);

    let tmp = tempfile::tempdir().unwrap();
    let out = registry.execute("mcp_demo_ping", &test_ctx(tmp.path().to_path_buf(), true), json!({})).await;
    assert!(!out.is_error);
    assert_eq!(out.text, "pong");
}

#[test]
fn incoming_mcp_server_enforces_grants_and_revocation() {
    let s = Storage::open_in_memory().unwrap();
    s.upsert_agent(&AgentProfile {
        id: "a1".into(),
        name: "Atlas".into(),
        title: "Planner".into(),
        avatar_seed: "atlas".into(),
        accent_color: "#4F46E5".into(),
        system_soul: "".into(),
        base_soul_id: None,
        workspace_dir: "/tmp".into(),
        runtime_kind: AgentRuntimeKind::Native,
        acp_flavor: None,
        acp_command: None,
        provider_id: "p1".into(),
        model_id: "m1".into(),
        permission_level: PermissionLevel::Confined,
        pinned: false,
        hidden: false,
        uses_memory: true,
        max_tool_turns: 10,
        enabled_tools: vec![],
        enabled_mcp_servers: vec![],
        created_at_ms: 1,
        updated_at_ms: 1,
    })
    .unwrap();

    s.upsert_mcp_grant(&IncomingMcpGrant {
        id: "g1".into(),
        client_name: "Obsidian".into(),
        token_hash: Some(hash_token("tok-obsidian")),
        preset: McpGrantPreset::ReadOnly,
        allowed_agent_ids: vec!["a1".into()],
        allowed_workflow_ids: vec![],
        daily_call_limit: 5,
        calls_used_today: 0,
        revoked: false,
        created_at_ms: 1,
    })
    .unwrap();

    let server = IncomingMcpServer::new(s.clone());
    let grant = server.authenticate_grant("tok-obsidian").unwrap();
    let list = server.handle_json_rpc(&grant, &json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}));
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 1); // ReadOnly only gets list_agents

    let denied = server.handle_json_rpc(
        &grant,
        &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"send_agent_message","arguments":{"agent_id":"a1","text":"hi"}}}),
    );
    assert_eq!(denied["result"]["isError"], true);

    s.revoke_mcp_grant("g1").unwrap();
    assert!(server.authenticate_grant("tok-obsidian").is_none());
}

#[test]
fn skill_engine_discovers_workspace_and_blocks_secrets() {
    let s = Storage::open_in_memory().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let ws_skill = tmp.path().join(".agents/skills/rust-style");
    std::fs::create_dir_all(&ws_skill).unwrap();
    std::fs::write(
        ws_skill.join("SKILL.md"),
        "---\nname: Rust Style\ndescription: Clean Rust patterns for this repo.\n---\nUse Result everywhere.\n",
    )
    .unwrap();

    let engine = SkillEngine::new(s, vec![]);
    assert!(engine
        .install_local_skill("leaked", "key=sk-ant-api03-1234567890abcdefghijklmnop", &[], None)
        .is_err());

    let listed = engine.list_skills(None, Some(tmp.path()));
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].slug, "rust-style");
    assert!(engine.build_index_block(None, Some(tmp.path())).unwrap().contains("rust-style"));
}

#[tokio::test]
async fn markdown_vault_memory_backend_roundtrips() {
    let tmp = tempfile::tempdir().unwrap();
    let vault = MarkdownVaultMemory::new(tmp.path().to_path_buf());
    vault
        .save(
            &MemoryItem {
                id: "note-1".into(),
                content: "User prefers concise Rust code.".into(),
                kind: MemoryKind::Preference,
                scope: MemoryScopeKind::GlobalUser,
                scope_id: None,
                weight: 1.0,
                pinned: false,
                archived: false,
                created_at_ms: 1,
                last_used_at_ms: None,
            },
            None,
        )
        .await
        .unwrap();
    let hits = vault.retrieve("concise", None, None, 5).await;
    assert_eq!(hits.len(), 1);
    assert!(vault.remove("note-1").await.unwrap());
}

#[cfg(unix)]
#[test]
fn confined_paths_cannot_leave_through_links_or_dots() {
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret"), "s").unwrap();
    let ws = tempfile::tempdir().unwrap();
    let link = |to: &std::path::Path, name: &str| {
        std::os::unix::fs::symlink(to, ws.path().join(name)).unwrap()
    };
    link(outside.path(), "dir");
    link(&outside.path().join("secret"), "file");
    link(&outside.path().join("not-yet"), "dangling");
    std::fs::create_dir(ws.path().join("src")).unwrap();
    link(&ws.path().join("src"), "inside");

    let dots = format!("{}/../elsewhere", ws.path().display());
    for bad in ["dir/secret", "dir/new/file", "file", "dangling", &dots] {
        assert!(resolve_safe_path(ws.path(), bad, true).is_err(), "{bad}");
    }
    for good in [".", "src/new/file.js", "inside/file.js"] {
        assert!(resolve_safe_path(ws.path(), good, true).is_ok(), "{good}");
    }
    assert!(resolve_safe_path(ws.path(), "dir/secret", false).is_ok());
}

#[tokio::test]
async fn long_text_in_any_language_is_cut_without_crashing() {
    let storage = Storage::open_in_memory().unwrap();
    let tools = ToolRegistry::new();
    let skills = Arc::new(SkillEngine::new(storage.clone(), vec![]));
    register_builtin_tools(&tools, storage.clone(), skills);
    let ws = tempfile::tempdir().unwrap();
    let text = format!("a{}", "é".repeat(20_000));
    for name in ["long.txt", "AGENTS.md"] {
        std::fs::write(ws.path().join(name), &text).unwrap();
    }
    let ctx = test_ctx(ws.path().to_path_buf(), true);
    let read = tools
        .execute("read_file", &ctx, json!({"path": "long.txt"}))
        .await;
    assert!(read.text.ends_with("…(truncated)"));
    let ran = tools
        .execute("run_command", &ctx, json!({"command": "cat long.txt"}))
        .await;
    assert!(ran.text.ends_with("…(truncated)"));

    let request = ContextRequest {
        agent_id: "a".into(),
        conversation_id: "c".into(),
        thread_id: "t".into(),
        workspace_dir: ws.path().to_path_buf(),
    };
    let rules = |blocks: Vec<ContextBlock>| {
        blocks
            .into_iter()
            .find(|b| b.provider_id == "workspace_rules")
    };
    let registry = ContextRegistry::new();
    register_default_context_providers(&registry, storage.clone());
    assert!(rules(registry.assemble(&storage, &request).await).is_some());

    #[cfg(unix)]
    {
        // A rules file that links elsewhere must not be put into the prompt.
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret"), "s").unwrap();
        std::fs::remove_file(ws.path().join("AGENTS.md")).unwrap();
        std::os::unix::fs::symlink(outside.path().join("secret"), ws.path().join("AGENTS.md"))
            .unwrap();
        assert!(rules(registry.assemble(&storage, &request).await).is_none());
    }
}
