use async_trait::async_trait;
use nomibot_core::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::broadcast;

#[derive(Debug, Clone)]
pub struct TurnInput {
    pub agent: AgentProfile,
    pub conversation_id: String,
    pub thread_id: String,
    pub user_text: String,
    pub skill_tags: Vec<String>,
    pub context_refs: Vec<ContextRef>,
    pub execution_context: Option<TaskExecutionContext>,
    pub cancel_flag: Arc<AtomicBool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskExecutionContext {
    pub task_id: String,
    pub attempt_id: String,
}

#[derive(Debug, Clone)]
pub enum TurnOutcome {
    Reply {
        text: String,
        blocks: Vec<ContentBlock>,
        input_tokens: u32,
        output_tokens: u32,
    },
    AwaitingApproval {
        request_id: String,
        tool_name: String,
        summary: String,
        target_path: Option<String>,
        blocks: Vec<ContentBlock>,
    },
    AwaitingAnswer {
        request_id: String,
        questions: Vec<AskQuestionItem>,
        blocks: Vec<ContentBlock>,
    },
    HandOff {
        target_agent_id: String,
        task: String,
    },
    Cancelled,
}

#[async_trait]
pub trait AgentRuntime: Send + Sync {
    async fn run_turn(&self, input: TurnInput) -> Result<TurnOutcome, CoreError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliProtocol {
    ClaudeStreamJson,
    CodexJsonl,
    GeminiStreamJson,
    OpenCodeJson,
    AntigravityStreamJson,
    PiJson,
    AcpJsonRpc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliInvocation {
    pub protocol: CliProtocol,
    pub bin: String,
    pub args: Vec<String>,
    pub stdin_payload: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliStreamEvent {
    TextDelta(String),
    ThinkingDelta(String),
    FallbackText(String),
    SubagentUpdate {
        id: String,
        title: String,
        step: Option<String>,
    },
    Done,
    Error(String),
}

#[derive(Debug, Clone, Copy)]
pub struct CliSubscriptionSpec {
    pub flavor: AcpFlavor,
    pub label: &'static str,
    pub plan_hint: &'static str,
    pub binary: &'static str,
    pub install_hint: &'static str,
    pub login_cmd: &'static str,
    pub default_model: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliAuthStatus {
    AuthMaterialDetected,
    NotDetected,
    ManagedByCli,
}

#[derive(Debug, Clone)]
pub struct CliSubscriptionStatus {
    pub spec: &'static CliSubscriptionSpec,
    pub binary_path: Option<PathBuf>,
    pub version: Option<String>,
    /// Local auth-material signal, not a live provider-side validation.
    pub auth_status: CliAuthStatus,
}

const SUBSCRIPTION_SPECS: &[CliSubscriptionSpec] = &[
    CliSubscriptionSpec {
        flavor: AcpFlavor::Codex,
        label: "Codex",
        plan_hint: "OpenAI Codex CLI using your ChatGPT Plus / Pro account",
        binary: "codex",
        install_hint: "npm install -g @openai/codex",
        login_cmd: "codex login",
        default_model: "gpt-5",
    },
    CliSubscriptionSpec {
        flavor: AcpFlavor::Grok,
        label: "Grok Build",
        plan_hint: "xAI Grok Build CLI for fast autonomous coding",
        binary: "grok",
        install_hint: "npm install -g @xai/grok-cli",
        login_cmd: "grok login",
        default_model: "grok-code-fast-1",
    },
    CliSubscriptionSpec {
        flavor: AcpFlavor::Antigravity,
        label: "Antigravity",
        plan_hint: "Google Antigravity CLI & agentic coding runtime",
        binary: "agy",
        install_hint: "Install from https://antigravity.google/download/",
        login_cmd: "agy",
        default_model: "default",
    },
    CliSubscriptionSpec {
        flavor: AcpFlavor::ClaudeCode,
        label: "Claude",
        plan_hint: "Official Claude Code CLI using your Claude Pro / Max subscription",
        binary: "claude",
        install_hint: "npm install -g @anthropic-ai/claude-code",
        login_cmd: "claude",
        default_model: "sonnet",
    },
    CliSubscriptionSpec {
        flavor: AcpFlavor::Muse,
        label: "Muse",
        plan_hint: "Muse coding agent CLI with ACP streaming",
        binary: "muse",
        install_hint: "npm install -g @muse/cli",
        login_cmd: "muse login",
        default_model: "default",
    },
    CliSubscriptionSpec {
        flavor: AcpFlavor::OpenCode,
        label: "OpenCode",
        plan_hint: "OpenCode CLI with connected subscription or provider accounts",
        binary: "opencode",
        install_hint: "npm install -g opencode-ai",
        login_cmd: "opencode auth login",
        default_model: "default",
    },
    CliSubscriptionSpec {
        flavor: AcpFlavor::Pi,
        label: "Pi",
        plan_hint: "Pi coding agent CLI with JSONL streaming mode",
        binary: "pi",
        install_hint: "npm install -g @mariozechner/pi-coding-agent",
        login_cmd: "pi login",
        default_model: "default",
    },
    CliSubscriptionSpec {
        flavor: AcpFlavor::GeminiCli,
        label: "Gemini CLI",
        plan_hint: "Official Gemini CLI signed in with your Google account",
        binary: "gemini",
        install_hint: "npm install -g @google/gemini-cli",
        login_cmd: "gemini",
        default_model: "gemini-2.5-pro",
    },
];

pub fn subscription_specs() -> &'static [CliSubscriptionSpec] {
    SUBSCRIPTION_SPECS
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn is_executable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Where programs are looked for. An app opened from the desktop gets a short `PATH`.
pub fn program_dirs() -> Vec<PathBuf> {
    let mut search_dirs: Vec<PathBuf> = Vec::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        search_dirs.extend(std::env::split_paths(&path_var));
    }
    for extra in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        search_dirs.push(PathBuf::from(extra));
    }
    if let Some(home) = home_dir() {
        search_dirs.push(home.join(".npm-global/bin"));
        search_dirs.push(home.join(".local/bin"));
        search_dirs.push(home.join(".cargo/bin"));
    }
    search_dirs
}

pub fn resolve_binary_path(bin: &str) -> Option<PathBuf> {
    let direct = PathBuf::from(bin);
    if direct.components().count() > 1 && is_executable(&direct) {
        return Some(direct);
    }

    for dir in program_dirs() {
        let candidate = dir.join(bin);
        if is_executable(&candidate) {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            for ext in ["cmd", "exe", "bat"] {
                let win_candidate = dir.join(format!("{bin}.{ext}"));
                if is_executable(&win_candidate) {
                    return Some(win_candidate);
                }
            }
        }
    }
    None
}

fn has_non_empty_env(name: &str) -> bool {
    std::env::var(name)
        .ok()
        .is_some_and(|v| !v.trim().is_empty())
}

fn json_file_has_key(path: &Path, key: &str) -> bool {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return false;
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    val.get(key).is_some_and(|v| !v.is_null())
}

fn claude_code_auth_material_detected(home: Option<&Path>, api_key_present: bool) -> bool {
    api_key_present
        || home.is_some_and(|home| {
            home.join(".claude/.credentials.json").is_file()
                || json_file_has_key(&home.join(".claude.json"), "oauthAccount")
        })
}

fn codex_auth_material_detected(home: Option<&Path>, api_key_present: bool) -> bool {
    api_key_present || home.is_some_and(|home| home.join(".codex/auth.json").is_file())
}

fn detect_auth_material(flavor: AcpFlavor) -> bool {
    let home = home_dir();
    match flavor {
        AcpFlavor::ClaudeCode => claude_code_auth_material_detected(
            home.as_deref(),
            has_non_empty_env("ANTHROPIC_API_KEY"),
        ),
        AcpFlavor::Codex => {
            codex_auth_material_detected(home.as_deref(), has_non_empty_env("OPENAI_API_KEY"))
        }
        AcpFlavor::GeminiCli => {
            has_non_empty_env("GEMINI_API_KEY")
                || home.as_ref().is_some_and(|h| {
                    h.join(".gemini/oauth_creds.json").is_file()
                        || h.join(".gemini/google_accounts.json").is_file()
                })
        }
        AcpFlavor::OpenCode => home
            .as_ref()
            .is_some_and(|h| h.join(".local/share/opencode/auth.json").is_file()),
        AcpFlavor::Grok => {
            has_non_empty_env("XAI_API_KEY")
                || home.as_ref().is_some_and(|h| {
                    h.join(".grok/auth.json").is_file()
                        || h.join(".config/grok/auth.json").is_file()
                })
        }
        AcpFlavor::Antigravity => false,
        AcpFlavor::Muse => {
            has_non_empty_env("MUSE_API_KEY")
                || home.as_ref().is_some_and(|h| {
                    h.join(".muse/auth.json").is_file()
                        || h.join(".config/muse/auth.json").is_file()
                })
        }
        AcpFlavor::Pi => {
            has_non_empty_env("PI_API_KEY")
                || home.as_ref().is_some_and(|h| {
                    h.join(".pi/agent/auth.json").is_file()
                        || h.join(".config/pi/auth.json").is_file()
                })
        }
        _ => false,
    }
}

fn detect_cli_auth_status(flavor: AcpFlavor) -> CliAuthStatus {
    if flavor == AcpFlavor::Antigravity {
        return CliAuthStatus::ManagedByCli;
    }
    if detect_auth_material(flavor) {
        CliAuthStatus::AuthMaterialDetected
    } else {
        CliAuthStatus::NotDetected
    }
}

fn probe_cli_version(path: &Path) -> Option<String> {
    let output = std::process::Command::new(path)
        .arg("--version")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().next()?.trim();
    if line.is_empty() {
        None
    } else {
        Some(line.to_owned())
    }
}

pub fn detect_cli_subscriptions() -> Vec<CliSubscriptionStatus> {
    SUBSCRIPTION_SPECS
        .iter()
        .map(|spec| {
            let binary_path = resolve_binary_path(spec.binary);
            let version = binary_path.as_deref().and_then(probe_cli_version);
            let auth_status = detect_cli_auth_status(spec.flavor);
            CliSubscriptionStatus {
                spec,
                binary_path,
                version,
                auth_status,
            }
        })
        .collect()
}

pub fn build_cli_invocation(
    flavor: AcpFlavor,
    custom_command: Option<&str>,
    prompt: &str,
    cwd: &str,
    model: &str,
) -> CliInvocation {
    if let Some(custom) = custom_command.filter(|s| !s.trim().is_empty()) {
        let parts: Vec<&str> = custom.split_whitespace().collect();
        let req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "session/prompt",
            "params": {
                "cwd": cwd,
                "prompt": prompt,
                "model": model,
            }
        });
        return CliInvocation {
            protocol: CliProtocol::AcpJsonRpc,
            bin: parts[0].to_owned(),
            args: parts[1..].iter().map(|s| (*s).to_owned()).collect(),
            stdin_payload: Some(format!("{req}\n")),
        };
    }

    match flavor {
        AcpFlavor::ClaudeCode => {
            let mut args = vec![
                "-p".to_owned(),
                "--verbose".to_owned(),
                "--output-format".to_owned(),
                "stream-json".to_owned(),
                "--include-partial-messages".to_owned(),
            ];
            if !model.trim().is_empty() && model != "default" {
                args.push("--model".to_owned());
                args.push(model.to_owned());
            }
            args.push(prompt.to_owned());
            CliInvocation {
                protocol: CliProtocol::ClaudeStreamJson,
                bin: "claude".to_owned(),
                args,
                stdin_payload: None,
            }
        }
        AcpFlavor::Codex => {
            let mut args = vec!["exec".to_owned(), "--json".to_owned()];
            if !model.trim().is_empty() && model != "default" {
                args.push("--model".to_owned());
                args.push(model.to_owned());
            }
            args.push(prompt.to_owned());
            CliInvocation {
                protocol: CliProtocol::CodexJsonl,
                bin: "codex".to_owned(),
                args,
                stdin_payload: None,
            }
        }
        AcpFlavor::GeminiCli => {
            let mut args = vec![
                "-p".to_owned(),
                prompt.to_owned(),
                "--output-format".to_owned(),
                "stream-json".to_owned(),
            ];
            if !model.trim().is_empty() && model != "default" {
                args.push("-m".to_owned());
                args.push(model.to_owned());
            }
            CliInvocation {
                protocol: CliProtocol::GeminiStreamJson,
                bin: "gemini".to_owned(),
                args,
                stdin_payload: None,
            }
        }
        AcpFlavor::OpenCode => CliInvocation {
            protocol: CliProtocol::OpenCodeJson,
            bin: "opencode".to_owned(),
            args: vec![
                "run".to_owned(),
                "--format".to_owned(),
                "json".to_owned(),
                prompt.to_owned(),
            ],
            stdin_payload: None,
        },
        AcpFlavor::Antigravity => {
            let mut args = vec!["--output-format".to_owned(), "stream-json".to_owned()];
            if !model.trim().is_empty() && model != "default" {
                args.push("--model".to_owned());
                args.push(model.to_owned());
            }
            args.push("-p".to_owned());
            args.push(prompt.to_owned());
            CliInvocation {
                protocol: CliProtocol::AntigravityStreamJson,
                bin: "agy".to_owned(),
                args,
                stdin_payload: None,
            }
        }
        AcpFlavor::Pi => {
            let mut args = vec!["--mode".to_owned(), "json".to_owned()];
            if !model.trim().is_empty() && model != "default" {
                args.push("--model".to_owned());
                args.push(model.to_owned());
            }
            args.push("-p".to_owned());
            args.push(prompt.to_owned());
            CliInvocation {
                protocol: CliProtocol::PiJson,
                bin: "pi".to_owned(),
                args,
                stdin_payload: None,
            }
        }
        other => {
            let (bin, args) = AcpCliRuntime::default_command_for(other);
            let req = json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "session/prompt",
                "params": {
                    "cwd": cwd,
                    "prompt": prompt,
                    "model": model,
                }
            });
            CliInvocation {
                protocol: CliProtocol::AcpJsonRpc,
                bin: bin.to_owned(),
                args: args.iter().map(|s| (*s).to_owned()).collect(),
                stdin_payload: Some(format!("{req}\n")),
            }
        }
    }
}

/// Like `build_cli_invocation`, for work in a project. Nobody can answer a question there, so the
/// agent may save files in its folder, unless the person wants to be asked first. These are the
/// tools' own limits: none of them turns every check off.
pub fn build_project_invocation(
    flavor: AcpFlavor,
    custom_command: Option<&str>,
    prompt: &str,
    cwd: &str,
    model: &str,
    level: PermissionLevel,
) -> CliInvocation {
    let mut invocation = build_cli_invocation(flavor, custom_command, prompt, cwd, model);
    let custom = custom_command.is_some_and(|command| !command.trim().is_empty());
    if custom || level == PermissionLevel::Ask {
        return invocation;
    }
    let (at, flags): (usize, &[&str]) = match flavor {
        AcpFlavor::ClaudeCode => (0, &["--permission-mode", "acceptEdits"]),
        // After "exec". New project folders are not Git repositories yet.
        AcpFlavor::Codex => (1, &["--sandbox", "workspace-write", "--skip-git-repo-check"]),
        AcpFlavor::GeminiCli => (0, &["--approval-mode", "auto_edit"]),
        _ => return invocation,
    };
    invocation
        .args
        .splice(at..at, flags.iter().map(|flag| (*flag).to_owned()));
    invocation
}

pub fn parse_cli_stream_line(protocol: CliProtocol, raw: &str) -> Option<CliStreamEvent> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
        return match protocol {
            CliProtocol::AcpJsonRpc => Some(CliStreamEvent::TextDelta(format!("{raw}\n"))),
            _ => None,
        };
    };

    match protocol {
        CliProtocol::ClaudeStreamJson => {
            let kind = msg.get("type").and_then(Value::as_str)?;
            match kind {
                "stream_event" => {
                    let event = msg.get("event")?;
                    if event.get("type").and_then(Value::as_str) == Some("content_block_delta") {
                        let delta = event.get("delta")?;
                        match delta.get("type").and_then(Value::as_str) {
                            Some("text_delta") => delta
                                .get("text")
                                .and_then(Value::as_str)
                                .map(|s| CliStreamEvent::TextDelta(s.to_owned())),
                            Some("thinking_delta") => delta
                                .get("thinking")
                                .and_then(Value::as_str)
                                .map(|s| CliStreamEvent::ThinkingDelta(s.to_owned())),
                            _ => None,
                        }
                    } else {
                        None
                    }
                }
                "assistant" => {
                    let blocks = msg.get("message")?.get("content")?.as_array()?;
                    let mut text = String::new();
                    for b in blocks {
                        if b.get("type").and_then(Value::as_str) == Some("text") {
                            if let Some(t) = b.get("text").and_then(Value::as_str) {
                                text.push_str(t);
                            }
                        }
                    }
                    if text.is_empty() {
                        None
                    } else {
                        Some(CliStreamEvent::FallbackText(text))
                    }
                }
                "result" => {
                    let is_err = msg
                        .get("is_error")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    if is_err {
                        let err_msg = msg
                            .get("result")
                            .and_then(Value::as_str)
                            .unwrap_or("Claude Code returned an error.");
                        Some(CliStreamEvent::Error(err_msg.to_owned()))
                    } else {
                        Some(CliStreamEvent::Done)
                    }
                }
                _ => None,
            }
        }
        CliProtocol::CodexJsonl => {
            let kind = msg.get("type").and_then(Value::as_str)?;
            match kind {
                "item.updated" => {
                    let item = msg.get("item")?;
                    if item.get("type").and_then(Value::as_str) == Some("agent_message") {
                        item.get("delta")
                            .and_then(Value::as_str)
                            .map(|s| CliStreamEvent::TextDelta(s.to_owned()))
                    } else {
                        None
                    }
                }
                "item.completed" => {
                    let item = msg.get("item")?;
                    if item.get("type").and_then(Value::as_str) == Some("agent_message") {
                        item.get("text")
                            .and_then(Value::as_str)
                            .map(|s| CliStreamEvent::FallbackText(s.to_owned()))
                    } else {
                        None
                    }
                }
                "error" | "turn.failed" => {
                    let message = msg
                        .get("message")
                        .or_else(|| msg.get("error").and_then(|e| e.get("message")))
                        .and_then(Value::as_str)
                        .unwrap_or("Codex CLI failed to complete the turn.");
                    Some(CliStreamEvent::Error(message.to_owned()))
                }
                _ => None,
            }
        }
        CliProtocol::GeminiStreamJson => {
            let kind = msg.get("type").and_then(Value::as_str)?;
            match kind {
                "message" => {
                    let role = msg
                        .get("role")
                        .and_then(Value::as_str)
                        .unwrap_or("assistant");
                    if role != "assistant" && role != "model" {
                        return None;
                    }
                    let content = msg.get("content").and_then(Value::as_str)?;
                    if msg.get("delta").and_then(Value::as_bool).unwrap_or(false) {
                        Some(CliStreamEvent::TextDelta(content.to_owned()))
                    } else {
                        Some(CliStreamEvent::FallbackText(content.to_owned()))
                    }
                }
                "result" => {
                    if msg.get("status").and_then(Value::as_str) == Some("error") {
                        let err = msg
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or("Gemini CLI returned an error.");
                        Some(CliStreamEvent::Error(err.to_owned()))
                    } else {
                        Some(CliStreamEvent::Done)
                    }
                }
                "error" => {
                    let err = msg
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("Gemini CLI error.");
                    Some(CliStreamEvent::Error(err.to_owned()))
                }
                _ => None,
            }
        }
        CliProtocol::OpenCodeJson => {
            let kind = msg.get("type").and_then(Value::as_str)?;
            match kind {
                "text" => msg
                    .get("part")
                    .and_then(|p| p.get("text"))
                    .or_else(|| msg.get("text"))
                    .and_then(Value::as_str)
                    .map(|s| CliStreamEvent::TextDelta(s.to_owned())),
                "error" => {
                    let err = msg
                        .get("error")
                        .and_then(|e| e.get("message").or(Some(e)))
                        .and_then(Value::as_str)
                        .unwrap_or("OpenCode CLI error.");
                    Some(CliStreamEvent::Error(err.to_owned()))
                }
                _ => None,
            }
        }
        CliProtocol::AntigravityStreamJson => {
            if let Some(ev_name) = msg.get("event").and_then(Value::as_str) {
                return match ev_name {
                    "init" => {
                        let model = msg
                            .get("init")
                            .and_then(|i| i.get("model"))
                            .and_then(Value::as_str)
                            .unwrap_or("Antigravity");
                        Some(CliStreamEvent::ThinkingDelta(format!(
                            "Starting Antigravity ({model})…\n"
                        )))
                    }
                    "step_update" => {
                        let step = msg.get("step_update")?;
                        if let Some(td) = step
                            .get("text_delta")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                        {
                            return Some(CliStreamEvent::TextDelta(td.to_owned()));
                        }
                        if let Some(th) = step
                            .get("thinking_delta")
                            .or_else(|| step.get("thought_delta"))
                            .or_else(|| step.get("reasoning_delta"))
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                        {
                            return Some(CliStreamEvent::ThinkingDelta(th.to_owned()));
                        }
                        let state = step.get("state").and_then(Value::as_str).unwrap_or("");
                        let step_type = step.get("step_type").and_then(Value::as_str).unwrap_or("");
                        if state == "ACTIVE"
                            && !step_type.is_empty()
                            && step_type != "user_input"
                            && step_type != "agent_response"
                        {
                            return Some(CliStreamEvent::ThinkingDelta(format!(
                                "Step: {}…\n",
                                step_type.replace('_', " ")
                            )));
                        }
                        None
                    }
                    "result" => {
                        let res = msg.get("result")?;
                        let status = res.get("status").and_then(Value::as_str).unwrap_or("");
                        if status.eq_ignore_ascii_case("error")
                            || status.eq_ignore_ascii_case("failed")
                        {
                            let err = res
                                .get("error")
                                .or_else(|| res.get("message"))
                                .and_then(Value::as_str)
                                .unwrap_or("Antigravity CLI returned an error.");
                            Some(CliStreamEvent::Error(err.to_owned()))
                        } else if let Some(resp) = res
                            .get("response")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                        {
                            Some(CliStreamEvent::FallbackText(resp.to_owned()))
                        } else {
                            Some(CliStreamEvent::Done)
                        }
                    }
                    "error" => {
                        let err = msg
                            .get("error")
                            .and_then(|e| e.get("message").or(Some(e)))
                            .or_else(|| msg.get("message"))
                            .and_then(Value::as_str)
                            .unwrap_or("Antigravity CLI error.");
                        Some(CliStreamEvent::Error(err.to_owned()))
                    }
                    _ => None,
                };
            }

            let kind = msg.get("type").and_then(Value::as_str)?;
            match kind {
                "stream_event" => {
                    let event = msg.get("event")?;
                    if event.get("type").and_then(Value::as_str) == Some("content_block_delta") {
                        let delta = event.get("delta")?;
                        match delta.get("type").and_then(Value::as_str) {
                            Some("text_delta") => delta
                                .get("text")
                                .and_then(Value::as_str)
                                .map(|s| CliStreamEvent::TextDelta(s.to_owned())),
                            Some("thinking_delta") => delta
                                .get("thinking")
                                .and_then(Value::as_str)
                                .map(|s| CliStreamEvent::ThinkingDelta(s.to_owned())),
                            _ => None,
                        }
                    } else {
                        None
                    }
                }
                "message" => {
                    let role = msg
                        .get("role")
                        .and_then(Value::as_str)
                        .unwrap_or("assistant");
                    if role != "assistant" && role != "model" {
                        return None;
                    }
                    let content = msg.get("content").and_then(Value::as_str)?;
                    if msg.get("delta").and_then(Value::as_bool).unwrap_or(false) {
                        Some(CliStreamEvent::TextDelta(content.to_owned()))
                    } else {
                        Some(CliStreamEvent::FallbackText(content.to_owned()))
                    }
                }
                "assistant" => {
                    let blocks = msg.get("message")?.get("content")?.as_array()?;
                    let mut text = String::new();
                    for b in blocks {
                        if b.get("type").and_then(Value::as_str) == Some("text") {
                            if let Some(t) = b.get("text").and_then(Value::as_str) {
                                text.push_str(t);
                            }
                        }
                    }
                    if text.is_empty() {
                        None
                    } else {
                        Some(CliStreamEvent::FallbackText(text))
                    }
                }
                "text" => msg
                    .get("text")
                    .or_else(|| msg.get("delta"))
                    .or_else(|| msg.get("content"))
                    .and_then(Value::as_str)
                    .map(|s| CliStreamEvent::TextDelta(s.to_owned())),
                "thinking" => msg
                    .get("thinking")
                    .or_else(|| msg.get("text"))
                    .and_then(Value::as_str)
                    .map(|s| CliStreamEvent::ThinkingDelta(s.to_owned())),
                "result" => {
                    let is_err = msg
                        .get("is_error")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                        || msg.get("status").and_then(Value::as_str) == Some("error");
                    if is_err {
                        let err_msg = msg
                            .get("error")
                            .or_else(|| msg.get("result"))
                            .and_then(Value::as_str)
                            .unwrap_or("Antigravity CLI returned an error.");
                        Some(CliStreamEvent::Error(err_msg.to_owned()))
                    } else {
                        Some(CliStreamEvent::Done)
                    }
                }
                "error" => {
                    let err_msg = msg
                        .get("message")
                        .or_else(|| msg.get("error"))
                        .and_then(Value::as_str)
                        .unwrap_or("Antigravity CLI error.");
                    Some(CliStreamEvent::Error(err_msg.to_owned()))
                }
                _ => None,
            }
        }
        CliProtocol::PiJson => {
            let kind = msg.get("type").and_then(Value::as_str)?;
            match kind {
                "message_update" => {
                    let ev = msg.get("assistantMessageEvent")?;
                    match ev.get("type").and_then(Value::as_str) {
                        Some("text_delta") => ev
                            .get("delta")
                            .and_then(Value::as_str)
                            .map(|s| CliStreamEvent::TextDelta(s.to_owned())),
                        Some("thinking_delta") => ev
                            .get("delta")
                            .and_then(Value::as_str)
                            .map(|s| CliStreamEvent::ThinkingDelta(s.to_owned())),
                        _ => None,
                    }
                }
                "text" => msg
                    .get("text")
                    .and_then(Value::as_str)
                    .map(|s| CliStreamEvent::TextDelta(s.to_owned())),
                "agent_end" | "turn_end" => Some(CliStreamEvent::Done),
                "error" => {
                    let err = msg
                        .get("message")
                        .or_else(|| msg.get("error"))
                        .and_then(Value::as_str)
                        .unwrap_or("Pi CLI error.");
                    Some(CliStreamEvent::Error(err.to_owned()))
                }
                _ => None,
            }
        }
        CliProtocol::AcpJsonRpc => {
            if let Some(method) = msg.get("method").and_then(Value::as_str) {
                let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
                match method {
                    "session/update" => params
                        .get("text")
                        .and_then(Value::as_str)
                        .map(|s| CliStreamEvent::TextDelta(s.to_owned())),
                    "opencode/session/child_update" | "turn/subagents/updated" => {
                        Some(CliStreamEvent::SubagentUpdate {
                            id: params
                                .get("id")
                                .and_then(Value::as_str)
                                .unwrap_or("sub")
                                .to_owned(),
                            title: params
                                .get("title")
                                .and_then(Value::as_str)
                                .unwrap_or("Sub-agent")
                                .to_owned(),
                            step: params
                                .get("step")
                                .and_then(Value::as_str)
                                .map(str::to_owned),
                        })
                    }
                    _ => None,
                }
            } else if msg.get("id").is_some() {
                if let Some(err) = msg.get("error") {
                    Some(CliStreamEvent::Error(format!("ACP agent error: {err}")))
                } else {
                    if let Some(txt) = msg
                        .get("result")
                        .and_then(|r| r.get("text"))
                        .and_then(Value::as_str)
                    {
                        return Some(CliStreamEvent::FallbackText(txt.to_owned()));
                    }
                    Some(CliStreamEvent::Done)
                }
            } else {
                None
            }
        }
    }
}

fn friendly_cli_error(flavor: AcpFlavor, raw_err: &str) -> String {
    let lower = raw_err.to_lowercase();
    let login_cmd = SUBSCRIPTION_SPECS
        .iter()
        .find(|s| s.flavor == flavor)
        .map(|s| s.login_cmd)
        .unwrap_or("the CLI login command");
    if lower.contains("not logged in")
        || lower.contains("login")
        || lower.contains("unauthorized")
        || lower.contains("authentication")
        || lower.contains("api key")
        || lower.contains("credentials")
    {
        return format!("Sign in required. Run `{login_cmd}` in your terminal or click Sign in under Plugins → Providers.");
    }
    raw_err.trim().to_owned()
}

pub struct AcpCliRuntime {
    live_tx: broadcast::Sender<LiveNotification>,
}

impl AcpCliRuntime {
    pub fn new(live_tx: broadcast::Sender<LiveNotification>) -> Self {
        Self { live_tx }
    }

    pub fn default_command_for(flavor: AcpFlavor) -> (&'static str, &'static [&'static str]) {
        match flavor {
            AcpFlavor::ClaudeCode => ("claude", &["-p", "--output-format", "stream-json"]),
            AcpFlavor::Codex => ("codex", &["exec", "--json"]),
            AcpFlavor::GeminiCli => ("gemini", &["--output-format", "stream-json"]),
            AcpFlavor::OpenCode => ("opencode", &["run", "--format", "json"]),
            AcpFlavor::Cursor => ("cursor-agent", &["acp"]),
            AcpFlavor::Cline => ("cline", &["--acp"]),
            AcpFlavor::Grok => ("grok", &["--acp"]),
            AcpFlavor::Antigravity => ("agy", &["--output-format", "stream-json"]),
            AcpFlavor::Muse => ("muse", &["--acp"]),
            AcpFlavor::Pi => ("pi", &["--mode", "json"]),
            AcpFlavor::Generic => ("sh", &[]),
        }
    }
}

fn format_crew_cli_prompt(
    agent: &AgentProfile,
    user_text: &str,
    context_refs: &[ContextRef],
) -> String {
    let soul = agent.system_soul.trim();
    if soul.is_empty() && context_refs.is_empty() {
        return user_text.to_owned();
    }
    let mut prompt = String::new();
    if !soul.is_empty() {
        prompt.push_str(&format!(
            "[Crew Persona: {} — {}]\n{}\n\n",
            agent.name, agent.title, soul
        ));
    }
    if !context_refs.is_empty() {
        prompt.push_str("[Attached Context]\n");
        for ctx in context_refs {
            prompt.push_str(&format!("- {}: {}\n", ctx.label, ctx.uri));
        }
        prompt.push('\n');
    }
    prompt.push_str(user_text);
    prompt
}

#[async_trait]
impl AgentRuntime for AcpCliRuntime {
    async fn run_turn(&self, input: TurnInput) -> Result<TurnOutcome, CoreError> {
        let flavor = input.agent.acp_flavor.unwrap_or(AcpFlavor::Generic);
        let crew_prompt =
            format_crew_cli_prompt(&input.agent, &input.user_text, &input.context_refs);
        let command = input.agent.acp_command.as_deref();
        let folder = &input.agent.workspace_dir;
        let model = &input.agent.model_id;
        let invocation = if input.execution_context.is_some() {
            let level = input.agent.permission_level;
            build_project_invocation(flavor, command, &crew_prompt, folder, model, level)
        } else {
            build_cli_invocation(flavor, command, &crew_prompt, folder, model)
        };

        let resolved_bin =
            resolve_binary_path(&invocation.bin).unwrap_or_else(|| PathBuf::from(&invocation.bin));

        let _ = std::fs::create_dir_all(&input.agent.workspace_dir);
        let _ = self.live_tx.send(LiveNotification::AgentPhaseChanged {
            agent_id: input.agent.id.clone(),
            conversation_id: input.conversation_id.clone(),
            thread_id: input.thread_id.clone(),
            phase: AgentPhase::Thinking,
            detail: Some(format!("CLI ({})", invocation.bin)),
        });

        let mut cmd = Command::new(&resolved_bin);
        cmd.args(&invocation.args)
            .current_dir(&input.agent.workspace_dir)
            .stdin(if invocation.stdin_payload.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Whoever stops waiting for this turn also ends the process.
            .kill_on_drop(true);

        let mut child = cmd.spawn().map_err(|e| {
            let install = SUBSCRIPTION_SPECS
                .iter()
                .find(|s| s.flavor == flavor)
                .map(|s| format!(" Install with: {}", s.install_hint))
                .unwrap_or_default();
            CoreError::runtime(
                format!("Could not start '{}'.{install} ({e})", invocation.bin),
                false,
            )
        })?;

        if let Some(payload) = invocation.stdin_payload.as_deref() {
            let mut stdin = child
                .stdin
                .take()
                .ok_or_else(|| CoreError::runtime("Missing CLI stdin", false))?;
            stdin
                .write_all(payload.as_bytes())
                .await
                .map_err(|e| CoreError::runtime(format!("Failed writing to CLI: {e}"), false))?;
            stdin.flush().await.ok();
            drop(stdin);
        }

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| CoreError::runtime("Missing CLI stdout", false))?;
        let stderr = child.stderr.take();
        let mut reader = BufReader::new(stdout).lines();

        let started = std::time::Instant::now();
        let mut collected_text = String::new();
        let mut collected_thinking = String::new();
        let mut fallback_text = String::new();
        let mut blocks = Vec::new();
        let mut stream_err: Option<String> = None;

        while let Ok(Some(raw)) = reader.next_line().await {
            if input.cancel_flag.load(Ordering::Relaxed) {
                let _ = child.kill().await;
                let _ = self.live_tx.send(LiveNotification::AgentPhaseChanged {
                    agent_id: input.agent.id.clone(),
                    conversation_id: input.conversation_id.clone(),
                    thread_id: input.thread_id.clone(),
                    phase: AgentPhase::Stopped,
                    detail: None,
                });
                return Ok(TurnOutcome::Cancelled);
            }

            if let Some(event) = parse_cli_stream_line(invocation.protocol, &raw) {
                match event {
                    CliStreamEvent::TextDelta(delta) => {
                        collected_text.push_str(&delta);
                        let _ = self.live_tx.send(LiveNotification::TextDelta {
                            agent_id: input.agent.id.clone(),
                            conversation_id: input.conversation_id.clone(),
                            thread_id: input.thread_id.clone(),
                            delta,
                        });
                    }
                    CliStreamEvent::ThinkingDelta(delta) => {
                        collected_thinking.push_str(&delta);
                        let _ = self.live_tx.send(LiveNotification::ThinkingDelta {
                            agent_id: input.agent.id.clone(),
                            conversation_id: input.conversation_id.clone(),
                            thread_id: input.thread_id.clone(),
                            delta,
                        });
                    }
                    CliStreamEvent::FallbackText(txt) => {
                        fallback_text = txt;
                    }
                    CliStreamEvent::SubagentUpdate { id, title, step } => {
                        let step_obj = step.map(|t| SubagentStep {
                            id: uuid::Uuid::new_v4().to_string(),
                            kind: SubagentStepKind::Tool,
                            text: t,
                        });
                        let _ = self.live_tx.send(LiveNotification::SubagentUpdated {
                            conversation_id: input.conversation_id.clone(),
                            thread_id: input.thread_id.clone(),
                            subagent_id: id.clone(),
                            title: title.clone(),
                            status: "running".into(),
                            step: step_obj.clone(),
                            summary: None,
                        });
                        blocks.push(ContentBlock::SubagentCard {
                            subagent_id: id,
                            title,
                            role: None,
                            status: SubagentStatus::Completed,
                            steps: step_obj.into_iter().collect(),
                            summary: None,
                        });
                    }
                    CliStreamEvent::Done => break,
                    CliStreamEvent::Error(err) => {
                        stream_err = Some(err);
                        break;
                    }
                }
            }
        }

        let _ = child.kill().await;
        let mut stderr_text = String::new();
        if let Some(mut se) = stderr {
            let _ = se.read_to_string(&mut stderr_text).await;
        }

        let _ = self.live_tx.send(LiveNotification::AgentPhaseChanged {
            agent_id: input.agent.id.clone(),
            conversation_id: input.conversation_id.clone(),
            thread_id: input.thread_id.clone(),
            phase: AgentPhase::Idle,
            detail: None,
        });

        if let Some(err) = stream_err {
            return Err(CoreError::runtime(friendly_cli_error(flavor, &err), false));
        }

        let final_text = if !collected_text.trim().is_empty() {
            collected_text.trim().to_owned()
        } else {
            fallback_text.trim().to_owned()
        };

        if !collected_thinking.trim().is_empty() {
            let secs = started.elapsed().as_secs_f32();
            blocks.insert(
                0,
                ContentBlock::Reasoning {
                    text: format!("Thought for {secs:.1}s\n{}", collected_thinking.trim()),
                },
            );
        }

        if final_text.is_empty() && !stderr_text.trim().is_empty() {
            return Err(CoreError::runtime(
                friendly_cli_error(flavor, &stderr_text),
                false,
            ));
        }

        Ok(TurnOutcome::Reply {
            text: final_text,
            blocks,
            input_tokens: 0,
            output_tokens: 0,
        })
    }
}

#[cfg(test)]
mod subscription_auth_tests {
    use super::*;

    #[test]
    fn claude_code_oauth_session_is_detected_without_an_api_key() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".claude")).unwrap();
        std::fs::write(
            home.path().join(".claude/.credentials.json"),
            r#"{"claudeAiOauth":{"accessToken":"fixture-token"}}"#,
        )
        .unwrap();

        assert!(claude_code_auth_material_detected(Some(home.path()), false));
        assert!(claude_code_auth_material_detected(None, true));
        assert!(!claude_code_auth_material_detected(None, false));
    }

    #[test]
    fn codex_cli_session_is_detected_without_an_api_key() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".codex")).unwrap();
        std::fs::write(
            home.path().join(".codex/auth.json"),
            r#"{"tokens":{"access_token":"fixture-token"}}"#,
        )
        .unwrap();

        assert!(codex_auth_material_detected(Some(home.path()), false));
        assert!(codex_auth_material_detected(None, true));
        assert!(!codex_auth_material_detected(None, false));
    }

    #[test]
    fn antigravity_auth_state_is_deferred_to_its_official_keyring_managed_cli() {
        assert_eq!(
            detect_cli_auth_status(AcpFlavor::Antigravity),
            CliAuthStatus::ManagedByCli
        );
    }
}
