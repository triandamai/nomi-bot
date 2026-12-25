//! Pluggability substrate for NomiBot:
//! - Unified 4-tier `ToolPlugin` registry (HTTP, sandboxed WASM, Script, Built-in)
//! - MCP client (Streamable HTTP + `stdio`) and scoped incoming MCP server
//! - Agent Skills (`SKILL.md` parser, 4-root discovery, local library)
//! - Pluggable `ContextProvider` pipeline
//! - Pluggable `MemoryBackend` trait (SQLite hybrid FTS5+vector & Markdown vault)
//! - Plugin bundle installer

pub mod builtin_tools;
pub mod context_registry;
pub mod http_tool;
pub mod marketplace;
pub mod mcp_client;
pub mod mcp_server;
pub mod memory_registry;
pub mod crew_signing;
pub mod production;
pub mod script_tool;
pub mod secret_store;
pub mod skill_engine;
pub mod tool_plugin;
pub mod wasm_tool;

pub use builtin_tools::{register_builtin_tools, resolve_safe_path};
pub use context_registry::{register_default_context_providers, ContextBlock, ContextProvider, ContextRegistry, ContextRequest};
pub use http_tool::HttpToolPlugin;
pub use marketplace::{install_plugin_bundle, register_custom_tool, uninstall_plugin_bundle};
pub use mcp_client::{sync_mcp_server_tools, McpClient, McpToolAdapter, McpToolDescriptor};
pub use mcp_server::IncomingMcpServer;
pub use memory_registry::{build_memory_backend, LocalSqliteMemory, MarkdownVaultMemory, MemoryBackend};
pub use crew_signing::{
    ensure_publisher_id, package_digest, publisher_id, sign_crew, verify_crew,
};
pub use production::{
    AudioApiAdapter, DocumentAdapter, FfmpegVideoAdapter, ImageApiAdapter, MediaApiConfig,
    PresentationAdapter, ProductionAdapter, ProductionInput, ProductionOutput, ProductionRegistry,
    ProductionRequest,
};
pub use script_tool::ScriptToolPlugin;
pub use secret_store::{
    build_plugin_http_client, interpolate_json_template, interpolate_secrets, InMemorySecretStore,
    KeyringSecretStore, SecretStore,
};
pub use skill_engine::{parse_skill_frontmatter, SkillEngine, SkillFrontmatter};
pub use tool_plugin::{
    CapabilityId, CapabilityStatus, ToolContext, ToolOutcome, ToolPlugin, ToolRegistry, ToolSpec,
};
pub use wasm_tool::WasmToolPlugin;
