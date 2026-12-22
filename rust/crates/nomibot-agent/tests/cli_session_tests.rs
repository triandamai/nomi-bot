use nomibot_agent::{
    build_cli_turn_invocation, parse_cli_session_id, parse_cli_stream_line, CliProtocol,
    CliTurnOptions,
};
use nomibot_core::{AcpFlavor, PermissionLevel};

fn turn_args(flavor: AcpFlavor, prompt: &str, permission: PermissionLevel, resume: Option<&str>) -> Vec<String> {
    build_cli_turn_invocation(
        flavor,
        None,
        prompt,
        "/tmp",
        "default",
        CliTurnOptions { permission, resume_session_id: resume },
    )
    .args
}

fn has_pair(args: &[String], flag: &str, value: &str) -> bool {
    args.windows(2).any(|w| w[0] == flag && w[1] == value)
}

#[test]
fn permission_level_reaches_each_supported_cli() {
    use AcpFlavor::*;
    use PermissionLevel::*;

    for (flavor, level, flag, value) in [
        (ClaudeCode, Ask, "--permission-mode", "plan"),
        (ClaudeCode, Confined, "--permission-mode", "acceptEdits"),
        (ClaudeCode, FullAccess, "--permission-mode", "bypassPermissions"),
        (Codex, Ask, "--sandbox", "read-only"),
        (Codex, Confined, "--sandbox", "workspace-write"),
        (Codex, FullAccess, "--sandbox", "danger-full-access"),
        (Antigravity, Ask, "--mode", "plan"),
        (Antigravity, Confined, "--mode", "accept-edits"),
        (OpenCode, Ask, "--agent", "plan"),
    ] {
        let args = turn_args(flavor, "hi", level, None);
        assert!(has_pair(&args, flag, value), "{flavor:?} {level:?}: {args:?}");
    }
    assert!(turn_args(Antigravity, "hi", FullAccess, None).contains(&"--dangerously-skip-permissions".to_owned()));
    assert!(turn_args(OpenCode, "hi", FullAccess, None).contains(&"--auto".to_owned()));
}

#[test]
fn only_clis_with_mapped_levels_claim_to_follow_them() {
    for spec in nomibot_agent::subscription_specs() {
        let ask = turn_args(spec.flavor, "hi", PermissionLevel::Ask, None);
        let full = turn_args(spec.flavor, "hi", PermissionLevel::FullAccess, None);
        assert_eq!(
            nomibot_agent::cli_follows_permission_level(spec.flavor),
            ask != full,
            "{}",
            spec.label
        );
    }
}

#[test]
fn only_full_access_removes_cli_safeguards() {
    for flavor in [AcpFlavor::ClaudeCode, AcpFlavor::Codex, AcpFlavor::Antigravity, AcpFlavor::OpenCode] {
        for level in [PermissionLevel::Ask, PermissionLevel::Confined] {
            let joined = turn_args(flavor, "hi", level, None).join(" ");
            for unsafe_flag in ["bypassPermissions", "danger", "--auto"] {
                assert!(!joined.contains(unsafe_flag), "{flavor:?} {level:?}: {joined}");
            }
        }
    }
}

#[test]
fn saved_session_is_resumed_with_the_prompt_last() {
    for (flavor, flag) in [
        (AcpFlavor::ClaudeCode, "--resume"),
        (AcpFlavor::Codex, "resume"),
        (AcpFlavor::Antigravity, "--conversation"),
        (AcpFlavor::OpenCode, "--session"),
    ] {
        let args = turn_args(flavor, "next step", PermissionLevel::Confined, Some("sess-1"));
        assert!(has_pair(&args, flag, "sess-1"), "{flavor:?}: {args:?}");
        assert!(args.last().unwrap().ends_with("next step"), "{flavor:?}: {args:?}");
        let fresh = turn_args(flavor, "next step", PermissionLevel::Confined, None);
        assert!(!fresh.contains(&flag.to_owned()), "{flavor:?}: {fresh:?}");
    }
}

#[test]
fn codex_sets_sandbox_before_the_resume_subcommand() {
    let args = turn_args(AcpFlavor::Codex, "go", PermissionLevel::Confined, Some("t-1"));
    let position = |needle: &str| args.iter().position(|a| a == needle).unwrap();
    assert!(position("--sandbox") < position("resume"));
    assert!(position("--json") < position("resume"));
}

#[test]
fn codex_runs_in_folders_without_git() {
    let args = turn_args(AcpFlavor::Codex, "go", PermissionLevel::Confined, None);
    assert!(args.contains(&"--skip-git-repo-check".to_owned()));
}

#[test]
fn message_starting_with_a_dash_is_never_read_as_a_flag() {
    for flavor in [AcpFlavor::ClaudeCode, AcpFlavor::Codex, AcpFlavor::OpenCode, AcpFlavor::Pi] {
        let args = turn_args(flavor, "--dangerously-skip-permissions", PermissionLevel::Ask, None);
        let prompt = args.last().unwrap();
        assert!(prompt.contains("--dangerously-skip-permissions"));
        assert!(!prompt.starts_with('-'), "{flavor:?}: {prompt}");
    }
}

#[test]
fn session_id_is_read_from_each_cli_stream() {
    for (protocol, line, expected) in [
        (CliProtocol::ClaudeStreamJson, r#"{"type":"system","subtype":"init","session_id":"c-1"}"#, "c-1"),
        (CliProtocol::CodexJsonl, r#"{"type":"thread.started","thread_id":"x-1"}"#, "x-1"),
        (CliProtocol::AntigravityStreamJson, r#"{"event":"init","conversation_id":"a-1","init":{}}"#, "a-1"),
        (CliProtocol::OpenCodeJson, r#"{"type":"step_start","sessionID":"ses_1","part":{}}"#, "ses_1"),
    ] {
        assert_eq!(parse_cli_session_id(protocol, line).as_deref(), Some(expected));
    }
    assert_eq!(parse_cli_session_id(CliProtocol::ClaudeStreamJson, "not json"), None);
    assert_eq!(parse_cli_session_id(CliProtocol::CodexJsonl, r#"{"type":"turn.started"}"#), None);
}

#[test]
fn codex_reconnect_notice_does_not_end_the_turn() {
    let line = r#"{"type":"error","message":"Reconnecting... 2/5 (stream closed)"}"#;
    assert_eq!(parse_cli_stream_line(CliProtocol::CodexJsonl, line), None);
}

#[cfg(unix)]
mod with_fake_claude {
    use nomibot_agent::{AcpCliRuntime, CliTurn, TurnInput, TurnOutcome};
    use nomibot_core::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, OnceLock};
    use tokio::sync::broadcast;

    const FAKE_CLAUDE: &str = r#"#!/bin/sh
resume=""
prev=""
for a in "$@"; do
  [ "$prev" = "--resume" ] && resume="$a"
  prev="$a"
done
echo "resume=$resume prompt=$prev" >> calls.log
if [ -n "$resume" ] && [ -f session_gone ]; then
  echo "No conversation found with session ID: $resume" >&2
  echo '{"type":"result","is_error":true,"session_id":"'"$resume"'"}'
  exit 1
fi
sid="${resume:-fresh-session}"
echo '{"type":"system","subtype":"init","session_id":"'"$sid"'"}'
echo '{"type":"assistant","session_id":"'"$sid"'","message":{"content":[{"type":"text","text":"done"}]}}'
echo '{"type":"result","is_error":false,"session_id":"'"$sid"'"}'
sleep 0.3
touch session_saved
"#;

    fn install_fake_claude() {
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
    }

    async fn run(folder: &Path, text: &str, resume: Option<&str>) -> CliTurn {
        install_fake_claude();
        let agent = AgentProfile {
            id: "a1".into(),
            name: "Koda".into(),
            title: "Engineer".into(),
            avatar_seed: "koda".into(),
            accent_color: "#4F46E5".into(),
            system_soul: "You are Koda.".into(),
            base_soul_id: None,
            workspace_dir: folder.to_string_lossy().into_owned(),
            runtime_kind: AgentRuntimeKind::AcpCli,
            acp_flavor: Some(AcpFlavor::ClaudeCode),
            acp_command: None,
            provider_id: "cli".into(),
            model_id: "default".into(),
            permission_level: PermissionLevel::Confined,
            pinned: false,
            hidden: false,
            uses_memory: true,
            max_tool_turns: 6,
            enabled_tools: vec![],
            enabled_mcp_servers: vec![],
            created_at_ms: 1,
            updated_at_ms: 1,
        };
        let (live_tx, _) = broadcast::channel(32);
        AcpCliRuntime::new(live_tx)
            .run_session_turn(
                TurnInput {
                    agent,
                    conversation_id: "a1".into(),
                    thread_id: "t1".into(),
                    user_text: text.into(),
                    skill_tags: vec![],
                    context_refs: vec![],
                    cancel_flag: Arc::new(AtomicBool::new(false)),
                },
                resume,
            )
            .await
    }

    fn calls(folder: &Path) -> String {
        std::fs::read_to_string(folder.join("calls.log")).unwrap()
    }

    #[tokio::test]
    async fn first_turn_returns_the_session_to_resume() {
        let folder = tempfile::tempdir().unwrap();
        let turn = run(folder.path(), "hello", None).await;
        assert!(matches!(turn.outcome, Ok(TurnOutcome::Reply { ref text, .. }) if text == "done"));
        assert_eq!(turn.session_id.as_deref(), Some("fresh-session"));
        assert!(calls(folder.path()).contains("[Crew Persona: Koda"));
    }

    #[tokio::test]
    async fn resumed_turn_sends_only_the_new_message() {
        let folder = tempfile::tempdir().unwrap();
        let turn = run(folder.path(), "now fix the test", Some("s-9")).await;
        assert!(turn.outcome.is_ok());
        assert_eq!(turn.session_id.as_deref(), Some("s-9"));
        assert_eq!(calls(folder.path()), "resume=s-9 prompt=now fix the test\n");
    }

    #[tokio::test]
    async fn missing_session_starts_a_fresh_one() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("session_gone"), "").unwrap();
        let turn = run(folder.path(), "hello", Some("s-old")).await;
        assert!(matches!(turn.outcome, Ok(TurnOutcome::Reply { .. })), "{:?}", turn.outcome);
        assert_eq!(turn.session_id.as_deref(), Some("fresh-session"));
        assert!(calls(folder.path()).contains("[Crew Persona: Koda"));
    }

    #[tokio::test]
    async fn cli_can_save_its_session_before_the_turn_ends() {
        let folder = tempfile::tempdir().unwrap();
        let _ = run(folder.path(), "hello", None).await;
        assert!(folder.path().join("session_saved").exists());
    }
}
