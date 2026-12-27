//! NomiBot Agent Engine:
//! - `NativeEngineRuntime` (embedded Nomi-style streaming tool loop)
//! - `AcpCliRuntime` (external ACP/CLI agents: Claude Code, Codex, Gemini CLI, OpenCode, Cursor, Cline, Grok)
//! - Inline ephemeral sub-agents, named crew handoffs, approvals, plans, and todos.

pub mod models;
pub mod native_engine;
pub mod runtime;

pub use models::{
    fetch_api_models, fetch_cli_models, parse_anthropic_models_json, parse_cli_models_output,
    parse_gemini_models_json, parse_ollama_tags_json, parse_openai_models_json, DiscoveredModel,
};
pub use native_engine::{make_assistant_message, NativeEngineRuntime};
pub use runtime::program_dirs;
pub use runtime::{
    build_cli_invocation, build_project_invocation, detect_cli_subscriptions, parse_cli_stream_line, resolve_binary_path,
    subscription_specs, AcpCliRuntime, AgentRuntime, CliInvocation, CliProtocol, CliStreamEvent,
    CliAuthStatus, CliSubscriptionSpec, CliSubscriptionStatus, TaskExecutionContext, TurnInput,
    TurnOutcome,
};
