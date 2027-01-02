use nomibot_core::*;
use serde_json::json;
use std::collections::HashMap;

fn make_follow_up(
    id: &str,
    agent_id: &str,
    topic: FollowUpTopic,
    pinned: bool,
    due_at_ms: Option<u64>,
    snoozed_until_ms: Option<u64>,
    updated_at_ms: u64,
) -> FollowUpItem {
    FollowUpItem {
        id: id.into(),
        agent_id: agent_id.into(),
        thread_id: None,
        source_message_id: None,
        topic,
        title: format!("Item {id}"),
        detail: "Detail".into(),
        draft_reply: None,
        status: FollowUpStatus::Open,
        pinned,
        due_at_ms,
        snoozed_until_ms,
        created_at_ms: 1,
        updated_at_ms,
    }
}

#[test]
fn command_envelope_requires_id_and_valid_payload() {
    let empty_id = CommandEnvelope {
        schema_version: 1,
        command_id: "  ".into(),
        issued_at_ms: 1,
        host_id: None,
        command: Command::GeneratePairingToken { label: None },
    };
    assert!(empty_id.validate().is_err());

    let empty_msg = CommandEnvelope {
        schema_version: 1,
        command_id: "c1".into(),
        issued_at_ms: 1,
        host_id: None,
        command: Command::SendMessage {
            target: ConversationTarget::Agent {
                agent_id: "a1".into(),
                thread_id: None,
            },
            text: "   ".into(),
            attachments: vec![],
            skill_tags: vec![],
            context_refs: vec![],
        },
    };
    assert!(empty_msg.validate().is_err());

    let valid_bundle_without_ack = Command::InstallPluginBundle {
        bundle: PluginBundleManifest {
            slug: "my-plugin".into(),
            name: "My Plugin".into(),
            version: "1.0.0".into(),
            description: "desc".into(),
            tools: vec![],
            mcp_servers: vec![],
            skills: vec![],
            routines: vec![],
        },
        grant_preview_ack: false,
    };
    assert!(matches!(
        valid_bundle_without_ack.validate(),
        Err(CoreError::PermissionDenied { .. })
    ));
}

#[test]
fn command_json_roundtrip_preserves_shape() {
    let env = CommandEnvelope {
        schema_version: 1,
        command_id: "cmd-42".into(),
        issued_at_ms: 1_700_000_000_000,
        host_id: Some("host-1".into()),
        command: Command::CreateAgent {
            draft: AgentDraft {
                name: "Atlas".into(),
                title: "Launch coordinator".into(),
                avatar_seed: "atlas".into(),
                accent_color: "#4F46E5".into(),
                system_soul: "Be concise and thorough.".into(),
                base_soul_id: None,
                workspace_dir: None,
                runtime_kind: AgentRuntimeKind::Native,
                acp_flavor: None,
                acp_command: None,
                provider_id: Some("anthropic".into()),
                model_id: Some("claude-sonnet-4".into()),
                permission_level: PermissionLevel::Confined,
                uses_memory: true,
                enabled_tools: vec![],
                enabled_mcp_servers: vec![],
            },
        },
    };
    let raw = serde_json::to_string(&env).unwrap();
    let decoded: CommandEnvelope = serde_json::from_str(&raw).unwrap();
    assert_eq!(env, decoded);
    assert!(decoded.validate().is_ok());
}

#[test]
fn organization_commands_validate_and_legacy_envelopes_default_to_schema_v1() {
    let legacy = serde_json::json!({
        "command_id": "org-1",
        "issued_at_ms": 1,
        "host_id": null,
        "command": { "type": "delete_agent", "agent_id": "atlas" }
    });
    let parsed: CommandEnvelope = serde_json::from_value(legacy).unwrap();
    assert_eq!(parsed.schema_version, 1);
    parsed.validate().unwrap();

    let encoded = serde_json::to_value(&parsed).unwrap();
    assert_eq!(encoded["schema_version"], 1);

    assert_eq!(CURRENT_COMMAND_SCHEMA_VERSION, 5);
    let create_organization = CommandEnvelope {
        schema_version: CURRENT_COMMAND_SCHEMA_VERSION,
        command: Command::CreateOrganization {
            name: "Nomi".into(),
        },
        ..parsed.clone()
    };
    create_organization.validate().unwrap();

    let unversioned_organization_command = CommandEnvelope {
        command: Command::CreateOrganization {
            name: "Nomi".into(),
        },
        ..parsed.clone()
    };
    assert!(unversioned_organization_command.validate().is_err());

    let unsupported = CommandEnvelope {
        schema_version: 99,
        ..parsed.clone()
    };
    assert!(unsupported.validate().is_err());

    let empty_name = CommandEnvelope {
        command: Command::CreateOrganization { name: "  ".into() },
        ..parsed
    };
    assert!(empty_name.validate().is_err());

    let oversized_description = Command::CreateProject {
        organization_id: "org-1".into(),
        department_id: None,
        name: "Build Nomi".into(),
        description: "d".repeat(2_001),
    };
    assert!(oversized_description.validate().is_err());
}

#[test]
fn legacy_domain_events_default_to_schema_v1() {
    let legacy = serde_json::json!({
        "seq": 7,
        "timestamp_ms": 42,
        "event": { "type": "agent_created", "agent_id": "atlas", "name": "Atlas" }
    });
    let parsed: DomainEventEnvelope = serde_json::from_value(legacy).unwrap();
    assert_eq!(parsed.schema_version, 1);
    assert!(parsed.event_id.is_none());
    assert!(parsed.correlation_id.is_none());
    assert!(parsed.causation_id.is_none());
}

#[test]
fn schema_v4_task_created_event_defaults_to_root_parent() {
    let legacy = serde_json::json!({
        "schema_version": 4,
        "seq": 8,
        "timestamp_ms": 43,
        "event": {
            "type": "task_created",
            "task_id": "task-1",
            "project_id": "project-1"
        }
    });
    let parsed: DomainEventEnvelope = serde_json::from_value(legacy).unwrap();
    assert_eq!(parsed.schema_version, 4);
    assert!(matches!(
        parsed.event,
        DomainEvent::TaskCreated {
            parent_task_id: None,
            ..
        }
    ));
}

#[test]
fn current_event_schema_includes_execution_and_artifact_approval_events() {
    assert_eq!(CURRENT_EVENT_SCHEMA_VERSION, 7);
}

#[test]
fn model_descriptor_keeps_provider_model_identity_separate_from_runtime() {
    let model = Model {
        id: "claude-sonnet".into(),
        provider_id: ProviderKind::Anthropic,
        display_name: "Claude Sonnet".into(),
        context_window: Some(200_000),
    };
    let encoded = serde_json::to_value(&model).unwrap();
    let decoded: Model = serde_json::from_value(encoded).unwrap();

    assert_eq!(decoded, model);
    assert_eq!(decoded.provider_id, ProviderKind::Anthropic);
}

#[test]
fn command_minimum_schema_versions_gate_task_subtask_and_artifact_commands() {
    let organization_command = CommandEnvelope {
        schema_version: 2,
        command_id: "project-create".into(),
        issued_at_ms: 1,
        host_id: None,
        command: Command::CreateProject {
            organization_id: "org-1".into(),
            department_id: None,
            name: "Build Nomi".into(),
            description: String::new(),
        },
    };
    organization_command.validate().unwrap();

    let task_command = CommandEnvelope {
        schema_version: 2,
        command_id: "task-create".into(),
        issued_at_ms: 1,
        host_id: None,
        command: Command::CreateTask {
            project_id: "project-1".into(),
            title: "Implement tasks".into(),
            description: String::new(),
            priority: TaskPriority::Normal,
            assignee: None,
        },
    };
    assert!(task_command.validate().is_err());
    let task_command = CommandEnvelope {
        schema_version: 3,
        ..task_command
    };
    task_command.validate().unwrap();

    let artifact_command = CommandEnvelope {
        schema_version: 3,
        command_id: "artifact-create".into(),
        issued_at_ms: 1,
        host_id: None,
        command: Command::CreateArtifact {
            project_id: "project-1".into(),
            participant_id: "member-1".into(),
            participant_kind: ParticipantKind::OrganizationMember,
            title: "Brief".into(),
            kind: ArtifactKind::Document,
            media_type: "text/plain".into(),
            content: b"brief".to_vec(),
            provenance: ArtifactProvenance {
                execution_id: None,
                agent_id: None,
                capability: CapabilityId::DocumentCreate,
            },
            input_artifacts: vec![],
        },
    };
    assert!(artifact_command.validate().is_err());
    let artifact_command = CommandEnvelope {
        schema_version: 4,
        ..artifact_command
    };
    artifact_command.validate().unwrap();

    let subtask = CommandEnvelope {
        schema_version: 3,
        command_id: "subtask-create".into(),
        issued_at_ms: 1,
        host_id: None,
        command: Command::CreateSubtask {
            parent_task_id: "parent-1".into(),
            title: "Child work".into(),
            description: String::new(),
            priority: TaskPriority::Normal,
            assignee: None,
        },
    };
    assert!(subtask.validate().is_err());
    let subtask = CommandEnvelope {
        schema_version: CURRENT_COMMAND_SCHEMA_VERSION,
        ..subtask
    };
    subtask.validate().unwrap();

    let dispatch = CommandEnvelope {
        schema_version: 3,
        command_id: "subtask-dispatch".into(),
        issued_at_ms: 1,
        host_id: None,
        command: Command::DispatchReadySubtasks {
            parent_task_id: "parent-1".into(),
        },
    };
    assert!(dispatch.validate().is_err());
    let dispatch = CommandEnvelope {
        schema_version: CURRENT_COMMAND_SCHEMA_VERSION,
        ..dispatch
    };
    dispatch.validate().unwrap();
}

#[test]
fn project_context_commands_require_a_revision_and_non_empty_project_ids() {
    let valid = Command::SetProjectContext {
        project_id: "project-1".into(),
        expected_revision: 0,
        content: "Build the Nomi platform".into(),
    };
    valid.validate().unwrap();

    let invalid = Command::SetProjectContext {
        project_id: "".into(),
        expected_revision: 0,
        content: "context".into(),
    };
    assert!(invalid.validate().is_err());
}

#[test]
fn permission_matrix_respects_level_and_annotations() {
    assert_eq!(
        evaluate_tool_permission(PermissionLevel::FullAccess, false, true, false),
        ToolPermissionOutcome::Allow
    );
    assert_eq!(
        evaluate_tool_permission(PermissionLevel::Confined, false, false, false),
        ToolPermissionOutcome::Allow
    );
    assert_eq!(
        evaluate_tool_permission(PermissionLevel::Confined, false, true, false),
        ToolPermissionOutcome::AskUser
    );
    assert_eq!(
        evaluate_tool_permission(PermissionLevel::Ask, true, false, false),
        ToolPermissionOutcome::Allow
    );
    assert_eq!(
        evaluate_tool_permission(PermissionLevel::Ask, false, false, false),
        ToolPermissionOutcome::AskUser
    );
    assert_eq!(
        evaluate_tool_permission(PermissionLevel::Ask, false, false, true),
        ToolPermissionOutcome::Allow
    );
    assert_eq!(
        evaluate_tool_permission(PermissionLevel::Ask, false, true, true),
        ToolPermissionOutcome::AskUser
    );
}

#[test]
fn scout_today_ranking_orders_pinned_imminent_overdue_and_diversifies() {
    let now = 1_000_000_000;
    let items = vec![
        make_follow_up("idea", "a1", FollowUpTopic::Ideas, false, None, None, 900),
        make_follow_up(
            "overdue",
            "a1",
            FollowUpTopic::Deadlines,
            false,
            Some(now - 5_000),
            None,
            500,
        ),
        make_follow_up(
            "imminent1",
            "a1",
            FollowUpTopic::Deadlines,
            false,
            Some(now + 10_000),
            None,
            600,
        ),
        make_follow_up(
            "imminent2",
            "a1",
            FollowUpTopic::Deadlines,
            false,
            Some(now + 20_000),
            None,
            650,
        ),
        make_follow_up(
            "reply_a2",
            "a2",
            FollowUpTopic::Replies,
            false,
            None,
            None,
            700,
        ),
        make_follow_up(
            "pinned",
            "a3",
            FollowUpTopic::NextSteps,
            true,
            None,
            None,
            100,
        ),
        make_follow_up(
            "snoozed",
            "a4",
            FollowUpTopic::Deadlines,
            true,
            Some(now + 1_000),
            Some(now + 99_999),
            999,
        ),
    ];

    let today = rank_scout_today(&items, now, 3);
    let ids: Vec<&str> = today.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, vec!["pinned", "imminent1", "reply_a2"]);
}

#[test]
fn compaction_preserves_kept_tools_and_is_idempotent() {
    let mut messages = vec![
        CompactionMessage {
            role: CompactionRole::Assistant,
            content: vec![CompactionBlock::ToolUse {
                id: "skill-1".into(),
                name: "read_skill".into(),
                input: json!({}),
            }],
        },
        CompactionMessage {
            role: CompactionRole::User,
            content: vec![CompactionBlock::ToolResult {
                tool_use_id: "skill-1".into(),
                content: "rule ".repeat(1_000),
                is_error: false,
            }],
        },
        CompactionMessage {
            role: CompactionRole::Assistant,
            content: vec![CompactionBlock::ToolUse {
                id: "file-1".into(),
                name: "write_file".into(),
                input: json!({ "path": "a.rs", "content": "let x = 1;\n".repeat(200) }),
            }],
        },
        CompactionMessage {
            role: CompactionRole::User,
            content: vec![CompactionBlock::ToolResult {
                tool_use_id: "file-1".into(),
                content: "x".repeat(4_000),
                is_error: false,
            }],
        },
    ];
    for i in 0..4 {
        messages.push(CompactionMessage {
            role: CompactionRole::Assistant,
            content: vec![CompactionBlock::ToolUse {
                id: format!("r-{i}"),
                name: "read_file".into(),
                input: json!({}),
            }],
        });
        messages.push(CompactionMessage {
            role: CompactionRole::User,
            content: vec![CompactionBlock::ToolResult {
                tool_use_id: format!("r-{i}"),
                content: "ok".into(),
                is_error: false,
            }],
        });
    }

    let trimmed = compact_tool_results(&mut messages, 1_000, 4);
    assert!(trimmed >= 2);
    // read_skill kept whole
    if let CompactionBlock::ToolResult { content, .. } = &messages[1].content[0] {
        assert_eq!(content.len(), 5_000);
    } else {
        panic!("expected tool result");
    }
    // Idempotent second pass keeps prompt cache prefix stable
    let snapshot = messages.clone();
    assert_eq!(compact_tool_results(&mut messages, 1_000, 4), 0);
    assert_eq!(snapshot, messages);
}

#[test]
fn context_budget_stops_after_ineffective_compactions() {
    let mut budget = ContextBudgetState::new(10_000);
    budget.used_tokens = 8_500;
    assert!(budget.should_compact());
    budget.record_compaction_result(8_500, 8_200, 100);
    assert_eq!(budget.ineffective_compactions, 1);
    assert!(budget.should_compact());
    budget.record_compaction_result(8_200, 8_000, 200);
    assert_eq!(budget.ineffective_compactions, 2);
    assert!(!budget.should_compact());
}

#[test]
fn workflow_graph_validation_enforces_condition_branches() {
    let bad = WorkflowGraph {
        id: "wf-1".into(),
        name: "Deploy".into(),
        description: "".into(),
        revision: 1,
        nodes: vec![
            WorkflowNode {
                id: "n1".into(),
                label: "Start".into(),
                kind: WorkflowNodeKind::Trigger,
                agent_id: None,
                prompt: None,
                condition_expr: None,
                config: json!({}),
                x: 0.0,
                y: 0.0,
            },
            WorkflowNode {
                id: "n2".into(),
                label: "Run".into(),
                kind: WorkflowNodeKind::Agent,
                agent_id: Some("a1".into()),
                prompt: Some("go".into()),
                condition_expr: None,
                config: json!({}),
                x: 100.0,
                y: 0.0,
            },
        ],
        edges: vec![WorkflowEdge {
            id: "e1".into(),
            from_node: "n1".into(),
            to_node: "n2".into(),
            branch: Some("yes".into()),
        }],
        max_loop_iterations: 3,
        schedule: None,
    };
    assert!(validate_workflow_graph(&bad).is_err());

    let mut good = bad;
    good.edges[0].branch = None;
    assert!(validate_workflow_graph(&good).is_ok());
}

#[test]
fn secret_detection_masking_and_deep_links() {
    let leaked = "token is sk-ant-api03-1234567890abcdefghijklmnop";
    assert!(contains_probable_secret(leaked));
    assert!(!mask_secrets_in_text(leaked).contains("1234567890"));
    assert!(mask_secrets_in_text(leaked).contains("[REDACTED]"));

    assert_eq!(
        parse_deep_link("nomibot://plugins/github-tools?ref=home"),
        Some(DeepLink::Plugin {
            slug: "github-tools".into()
        })
    );
    assert_eq!(
        parse_deep_link("nomibot://join/ABCD-1234"),
        Some(DeepLink::PairHost {
            token: "ABCD-1234".into()
        })
    );
    assert_eq!(parse_deep_link("https://example.com"), None);
}

#[test]
fn reducer_helpers_work_deterministically() {
    assert_eq!(
        extract_skill_tags("Use $code-review and $docs_writer! $code-review"),
        vec!["code-review", "docs_writer"]
    );
    assert!(!should_retrieve_memories("ok"));
    assert!(should_retrieve_memories("why?"));
    assert!(is_within_alert_window(10, 9, 19));
    assert!(!is_within_alert_window(22, 9, 19));
    assert!(is_within_alert_window(23, 22, 6));
    assert!(promises_work("I'll check the logs right now."));
    assert!(!promises_work("Done, here is the summary."));
    assert!(is_read_only_sql("SELECT * FROM notes LIMIT 10;"));
    assert!(!is_read_only_sql("DELETE FROM notes"));
    assert!(!is_read_only_sql("SELECT 1; DROP TABLE notes"));

    let tool = CustomToolManifest {
        id: "t1".into(),
        name: "fetch_weather".into(),
        description: "Fetch weather JSON".into(),
        kind: CustomToolKind::Http,
        input_schema: json!({"type": "object"}),
        read_only: true,
        destructive: false,
        method: Some("GET".into()),
        url_template: Some("https://api.example.com/weather?q={city}".into()),
        headers: HashMap::new(),
        body_template: None,
        output_pointer: None,
        wasm_path: None,
        wasm_export: None,
        command: None,
        args: vec![],
        enabled: true,
    };
    assert!(validate_custom_tool(&tool).is_ok());
}

#[test]
fn only_plain_https_and_ssh_repositories_are_accepted() {
    let command = |url: &str| Command::StartProject {
        draft: ProjectDraft {
            organization_id: "o".into(),
            department_id: None,
            name: "Game".into(),
            description: String::new(),
            kind: None,
            folder: ProjectFolder::Repository {
                url: url.into(),
                parent: None,
            },
        },
    };
    for good in [
        "https://github.com/sari/game.git",
        "https://git.example.com:8443/team/game",
        "git@github.com:sari/game.git",
        "ssh://git@example.com:22/sari/game.git",
    ] {
        assert!(command(good).validate().is_ok(), "{good}");
        assert!(command(good).names_host_folder());
    }
    for bad in [
        "",
        "http://example.com/game",
        "file:///etc",
        "/Users/sari/game",
        "ext::sh -c whoami",
        "--upload-pack=whoami",
        "git@-oProxyCommand=whoami:x",
        "ssh://-oProxyCommand=whoami/x",
        "https://sari:token@github.com/sari/game",
        "https://token@github.com/sari/game",
        "ssh://git:password@example.com/game",
        "https://github.com/sari/game?token=1",
        "https://github.com",
        "https:///game",
        "https://github.com/a b",
        "https://github.com/a\n",
    ] {
        assert!(command(bad).validate().is_err(), "{bad:?}");
    }
}

#[test]
fn a_request_says_what_kind_of_project_it_is() {
    use nomibot_core::{project_kind_for, ProjectKind};
    for (request, kind) in [
        ("Build a video game with a cup", Some(ProjectKind::Game)),
        ("Buatkan gim menangkap kopi", Some(ProjectKind::Game)),
        ("A landing page for my cafe", Some(ProjectKind::Website)),
        ("Design a website that shows a video", Some(ProjectKind::Website)),
        ("Aplikasi kasir untuk warung", Some(ProjectKind::App)),
        ("A Python script that renames photos", Some(ProjectKind::Software)),
        ("Slides about our new app", Some(ProjectKind::Presentation)),
        ("Buat presentasi video kopi", Some(ProjectKind::Presentation)),
        ("A short trailer", Some(ProjectKind::Video)),
        ("A logo for our video channel", Some(ProjectKind::Design)),
        ("Laporan penjualan bulan ini", Some(ProjectKind::Document)),
        // Whole words only, and unclear requests are not guessed here.
        ("Happy gameplan imagery", None),
        ("Help me convince investors", None),
    ] {
        assert_eq!(project_kind_for(request), kind, "{request}");
    }
}

#[test]
fn a_project_is_named_after_its_request() {
    use nomibot_core::project_title;
    for (request, title) in [
        ("Build a small game where a cup catches beans", "Small game"),
        ("Please make me a presentation about our coffee.", "Presentation about our coffee"),
        ("Buatkan aplikasi kasir untuk warung kopi saya di Bandung", "Aplikasi kasir untuk warung kopi saya"),
        ("I want a website", "Website"),
        ("Café menu\nwith many prices", "Café menu"),
        ("make", "Make"),
        ("???", "New project"),
    ] {
        assert_eq!(project_title(request), title, "{request}");
    }
    assert!(project_title(&"é".repeat(400)).chars().count() <= 60);
}

#[test]
fn a_workflow_schedule_must_be_a_real_time() {
    let mut graph: WorkflowGraph = serde_json::from_value(json!({
        "id": "w", "name": "Email", "description": "", "revision": 1, "edges": [],
        "nodes": [{"id": "s", "label": "Start", "kind": "trigger", "config": {}, "x": 0, "y": 0}],
    }))
    .unwrap();
    // Workflows saved by older versions have no schedule.
    assert_eq!(graph.schedule, None);
    let mut check = |every, minute| {
        graph.schedule = Some(WorkflowSchedule { every, minute, enabled: true });
        let saved: WorkflowGraph =
            serde_json::from_str(&serde_json::to_string(&graph).unwrap()).unwrap();
        assert_eq!(saved, graph);
        validate_workflow_graph(&graph).is_ok()
    };
    assert!(check(WorkflowEvery::Week { weekday: 6 }, 1439));
    assert!(!check(WorkflowEvery::Week { weekday: 7 }, 0));
    assert!(!check(WorkflowEvery::Day, 1440));
}
