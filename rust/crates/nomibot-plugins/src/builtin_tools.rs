use crate::skill_engine::SkillEngine;
use crate::tool_plugin::{
    CapabilityId, ToolContext, ToolOutcome, ToolPlugin, ToolRegistry, ToolSpec,
};
use async_trait::async_trait;
use nomibot_core::{ContentBlock, MemoryItem, MemoryKind, MemoryScopeKind};
use nomibot_storage::{now_ms, AgentTableSandbox, Storage};
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use tokio::process::Command;

/// Safely resolves a path relative to `workspace_dir` and rejects path traversal when `confined` is true.
pub fn resolve_safe_path(workspace_dir: &Path, raw: &str, confined: bool) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Path is required.".into());
    }
    let candidate = Path::new(trimmed);
    if confined && candidate.is_absolute() && !candidate.starts_with(workspace_dir) {
        return Err(OUTSIDE.into());
    }
    if confined && candidate.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("Parent directory traversal ('..') is blocked in confined mode.".into());
    }
    // Joining an absolute path gives that path.
    let path = workspace_dir.join(candidate);
    if confined && leaves_through_link(workspace_dir, &path) {
        return Err(OUTSIDE.into());
    }
    Ok(path)
}

const OUTSIDE: &str = "Path is outside this agent's workspace.";

/// Follows links in the part of `path` that already exists. A link to nothing also
/// counts as leaving, because writing to it would create the file it points at.
fn leaves_through_link(workspace_dir: &Path, path: &Path) -> bool {
    let Ok(root) = workspace_dir.canonicalize() else {
        // Nothing is there yet, so there are no links to follow.
        return false;
    };
    path.ancestors()
        .find(|p| p.symlink_metadata().is_ok())
        .is_none_or(|p| !p.canonicalize().is_ok_and(|real| real.starts_with(&root)))
}

/// The start of `text`, at most `max` bytes, without splitting a character.
pub(crate) fn cut(text: &str, max: usize) -> &str {
    let mut end = max.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

pub fn register_builtin_tools(registry: &ToolRegistry, storage: Storage, skills: Arc<SkillEngine>) {
    registry.register(Arc::new(ReadFileTool));
    registry.register(Arc::new(WriteFileTool { storage: storage.clone() }));
    registry.register(Arc::new(EditFileTool { storage: storage.clone() }));
    registry.register(Arc::new(ListFilesTool));
    registry.register(Arc::new(RunCommandTool));
    registry.register(Arc::new(ListTablesTool { storage: storage.clone() }));
    registry.register(Arc::new(QueryDataTool { storage: storage.clone() }));
    registry.register(Arc::new(SaveMemoryTool { storage: storage.clone() }));
    registry.register(Arc::new(SearchMemoryTool { storage: storage.clone() }));
    registry.register(Arc::new(ReadSkillTool { skills: skills.clone() }));
    registry.register(Arc::new(CreateSkillTool { skills }));
    registry.register(Arc::new(FindToolsTool { registry: registry.clone() }));

    let _ = registry.bind_capability(CapabilityId::CodeExecute, "run_command");
    for tool_name in ["edit_file", "list_files", "read_file", "write_file"] {
        let _ = registry.bind_capability(CapabilityId::CodeRepository, tool_name);
    }
}

struct ReadFileTool;
#[async_trait]
impl ToolPlugin for ReadFileTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "read_file".into(),
            description: "Read a UTF-8 text file from the workspace.".into(),
            input_schema: json!({"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}),
            read_only: true,
            destructive: false,
            source: "builtin".into(),
        }
    }
    async fn execute(&self, ctx: &ToolContext, input: Value) -> ToolOutcome {
        let path = match resolve_safe_path(&ctx.workspace_dir, input["path"].as_str().unwrap_or(""), ctx.confined) {
            Ok(p) => p,
            Err(e) => return ToolOutcome::err(e),
        };
        match tokio::fs::read_to_string(&path).await {
            Ok(text) => {
                let capped = if text.len() > 32_000 { format!("{}\n…(truncated)", cut(&text, 32_000)) } else { text };
                ToolOutcome::ok(capped)
            }
            Err(e) => ToolOutcome::err(format!("Could not read file: {e}")),
        }
    }
}

struct WriteFileTool {
    storage: Storage,
}
#[async_trait]
impl ToolPlugin for WriteFileTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "write_file".into(),
            description: "Create or overwrite a UTF-8 file in the workspace.".into(),
            input_schema: json!({"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"}},"required":["path","content"]}),
            read_only: false,
            destructive: false,
            source: "builtin".into(),
        }
    }
    async fn execute(&self, ctx: &ToolContext, input: Value) -> ToolOutcome {
        let rel = input["path"].as_str().unwrap_or("");
        let content = input["content"].as_str().unwrap_or("");
        let path = match resolve_safe_path(&ctx.workspace_dir, rel, ctx.confined) {
            Ok(p) => p,
            Err(e) => return ToolOutcome::err(e),
        };
        if let Some(parent) = path.parent() {
            let _ = tokio::fs::create_dir_all(parent).await;
        }
        match tokio::fs::write(&path, content).await {
            Ok(()) => {
                let _ = self.storage.record_file_ledger(&ctx.conversation_id, rel, "wrote", &format!("{} bytes", content.len()));
                ToolOutcome::ok_with_block(
                    format!("Wrote {rel} ({} bytes).", content.len()),
                    ContentBlock::FileArtifact { path: rel.to_owned(), label: rel.to_owned(), mime_type: None },
                )
            }
            Err(e) => ToolOutcome::err(format!("Could not write file: {e}")),
        }
    }
}

struct EditFileTool {
    storage: Storage,
}
#[async_trait]
impl ToolPlugin for EditFileTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "edit_file".into(),
            description: "Replace an exact text target in a workspace file.".into(),
            input_schema: json!({"type":"object","properties":{"path":{"type":"string"},"target":{"type":"string"},"replacement":{"type":"string"}},"required":["path","target","replacement"]}),
            read_only: false,
            destructive: false,
            source: "builtin".into(),
        }
    }
    async fn execute(&self, ctx: &ToolContext, input: Value) -> ToolOutcome {
        let rel = input["path"].as_str().unwrap_or("");
        let target = input["target"].as_str().unwrap_or("");
        let replacement = input["replacement"].as_str().unwrap_or("");
        let path = match resolve_safe_path(&ctx.workspace_dir, rel, ctx.confined) {
            Ok(p) => p,
            Err(e) => return ToolOutcome::err(e),
        };
        let Ok(raw) = tokio::fs::read_to_string(&path).await else {
            return ToolOutcome::err(format!("Could not read '{rel}'."));
        };
        if !raw.contains(target) {
            return ToolOutcome::err("Target text not found in file.");
        }
        let updated = raw.replacen(target, replacement, 1);
        match tokio::fs::write(&path, updated).await {
            Ok(()) => {
                let _ = self.storage.record_file_ledger(&ctx.conversation_id, rel, "edited", "replaced target block");
                ToolOutcome::ok(format!("Edited {rel}."))
            }
            Err(e) => ToolOutcome::err(format!("Could not write file: {e}")),
        }
    }
}

struct ListFilesTool;
#[async_trait]
impl ToolPlugin for ListFilesTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "list_files".into(),
            description: "List files in a workspace directory.".into(),
            input_schema: json!({"type":"object","properties":{"path":{"type":"string"}}}),
            read_only: true,
            destructive: false,
            source: "builtin".into(),
        }
    }
    async fn execute(&self, ctx: &ToolContext, input: Value) -> ToolOutcome {
        let raw = input["path"].as_str().unwrap_or(".");
        let path = match resolve_safe_path(&ctx.workspace_dir, raw, ctx.confined) {
            Ok(p) => p,
            Err(e) => return ToolOutcome::err(e),
        };
        let _ = tokio::fs::create_dir_all(&ctx.workspace_dir).await;
        let mut entries = match tokio::fs::read_dir(&path).await {
            Ok(d) => d,
            Err(e) => return ToolOutcome::err(format!("Could not read directory: {e}")),
        };
        let mut names = Vec::new();
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name().to_string_lossy().to_string();
            let is_dir = entry.file_type().await.map(|t| t.is_dir()).unwrap_or(false);
            names.push(if is_dir { format!("{name}/") } else { name });
        }
        names.sort();
        ToolOutcome::ok(if names.is_empty() { "(empty directory)".into() } else { names.join("\n") })
    }
}

struct RunCommandTool;
#[async_trait]
impl ToolPlugin for RunCommandTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "run_command".into(),
            description: "Run a shell command in the agent's workspace.".into(),
            input_schema: json!({"type":"object","properties":{"command":{"type":"string"}},"required":["command"]}),
            read_only: false,
            destructive: true,
            source: "builtin".into(),
        }
    }
    async fn execute(&self, ctx: &ToolContext, input: Value) -> ToolOutcome {
        let cmd = input["command"].as_str().unwrap_or("").trim();
        if cmd.is_empty() {
            return ToolOutcome::err("command is required.");
        }
        let _ = std::fs::create_dir_all(&ctx.workspace_dir);
        let child = match Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .current_dir(&ctx.workspace_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => return ToolOutcome::err(format!("Could not run command: {e}")),
        };
        match tokio::time::timeout(std::time::Duration::from_secs(60), child.wait_with_output()).await {
            Ok(Ok(out)) => {
                let stdout = String::from_utf8_lossy(&out.stdout);
                let stderr = String::from_utf8_lossy(&out.stderr);
                let combined = format!("{stdout}{}", if stderr.is_empty() { String::new() } else { format!("\n{stderr}") });
                let capped = if combined.len() > 20_000 { format!("{}\n…(truncated)", cut(&combined, 20_000)) } else { combined };
                if out.status.success() {
                    ToolOutcome::ok(if capped.trim().is_empty() { "(ok, no output)".into() } else { capped })
                } else {
                    ToolOutcome::err(format!("Exit {}: {capped}", out.status))
                }
            }
            Ok(Err(e)) => ToolOutcome::err(format!("Command failed: {e}")),
            Err(_) => ToolOutcome::err("Command timed out after 60 seconds."),
        }
    }
}

struct ListTablesTool {
    storage: Storage,
}
#[async_trait]
impl ToolPlugin for ListTablesTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "list_tables".into(),
            description: "List tables in this agent's private SQLite database.".into(),
            input_schema: json!({"type":"object","properties":{}}),
            read_only: true,
            destructive: false,
            source: "builtin".into(),
        }
    }
    async fn execute(&self, ctx: &ToolContext, _input: Value) -> ToolOutcome {
        match AgentTableSandbox::list_tables(self.storage.data_dir(), &ctx.agent_id) {
            Ok(tables) if tables.is_empty() => ToolOutcome::ok("No tables yet."),
            Ok(tables) => ToolOutcome::ok(
                tables.into_iter().map(|(n, c)| format!("- {n} ({c} rows)")).collect::<Vec<_>>().join("\n"),
            ),
            Err(e) => ToolOutcome::err(e.user_message()),
        }
    }
}

struct QueryDataTool {
    storage: Storage,
}
#[async_trait]
impl ToolPlugin for QueryDataTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "query_data".into(),
            description: "Run a read-only SQL query against this agent's private SQLite tables.".into(),
            input_schema: json!({"type":"object","properties":{"sql":{"type":"string"}},"required":["sql"]}),
            read_only: true,
            destructive: false,
            source: "builtin".into(),
        }
    }
    async fn execute(&self, ctx: &ToolContext, input: Value) -> ToolOutcome {
        let sql = input["sql"].as_str().unwrap_or("");
        match AgentTableSandbox::query_read_only(self.storage.data_dir(), &ctx.agent_id, sql) {
            Ok((columns, rows, truncated)) => {
                let text = format!("{} row(s){}.", rows.len(), if truncated { " (truncated)" } else { "" });
                ToolOutcome::ok_with_block(text, ContentBlock::Table { title: Some("Query result".into()), columns, rows, truncated })
            }
            Err(e) => ToolOutcome::err(e.user_message()),
        }
    }
}

struct SaveMemoryTool {
    storage: Storage,
}
#[async_trait]
impl ToolPlugin for SaveMemoryTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "save_memory".into(),
            description: "Save a durable preference, fact, person, routine, or goal to long-term memory.".into(),
            input_schema: json!({"type":"object","properties":{"content":{"type":"string"},"kind":{"type":"string","enum":["preference","person","routine","goal","fact"]}},"required":["content"]}),
            read_only: false,
            destructive: false,
            source: "builtin".into(),
        }
    }
    async fn execute(&self, ctx: &ToolContext, input: Value) -> ToolOutcome {
        let content = input["content"].as_str().unwrap_or("").trim();
        if content.is_empty() {
            return ToolOutcome::err("content is required.");
        }
        let kind: MemoryKind = input.get("kind").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or(MemoryKind::Fact);
        let item = MemoryItem {
            id: uuid::Uuid::new_v4().to_string(),
            content: content.to_owned(),
            kind,
            scope: MemoryScopeKind::Agent,
            scope_id: Some(ctx.agent_id.clone()),
            weight: 1.0,
            pinned: false,
            archived: false,
            created_at_ms: now_ms(),
            last_used_at_ms: None,
        };
        match self.storage.upsert_memory(&item, None) {
            Ok(()) => ToolOutcome::ok("Saved to memory."),
            Err(e) => ToolOutcome::err(e.user_message()),
        }
    }
}

struct SearchMemoryTool {
    storage: Storage,
}
#[async_trait]
impl ToolPlugin for SearchMemoryTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "search_memory".into(),
            description: "Search long-term memory for relevant facts, preferences, and goals.".into(),
            input_schema: json!({"type":"object","properties":{"query":{"type":"string"}},"required":["query"]}),
            read_only: true,
            destructive: false,
            source: "builtin".into(),
        }
    }
    async fn execute(&self, ctx: &ToolContext, input: Value) -> ToolOutcome {
        let q = input["query"].as_str().unwrap_or("");
        match self.storage.search_memories_hybrid(q, None, Some(&ctx.agent_id), 0.1, 8) {
            Ok(items) if items.is_empty() => ToolOutcome::ok("No matching memories found."),
            Ok(items) => ToolOutcome::ok(
                items.into_iter().map(|m| format!("- ({:?}) {}", m.kind, m.content)).collect::<Vec<_>>().join("\n"),
            ),
            Err(e) => ToolOutcome::err(e.user_message()),
        }
    }
}

struct ReadSkillTool {
    skills: Arc<SkillEngine>,
}
#[async_trait]
impl ToolPlugin for ReadSkillTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "read_skill".into(),
            description: "Read the full instructions of an installed SKILL.md by slug.".into(),
            input_schema: json!({"type":"object","properties":{"slug":{"type":"string"}},"required":["slug"]}),
            read_only: true,
            destructive: false,
            source: "builtin".into(),
        }
    }
    async fn execute(&self, ctx: &ToolContext, input: Value) -> ToolOutcome {
        let slug = input["slug"].as_str().unwrap_or("");
        match self.skills.read_skill(slug, Some(&ctx.agent_id), Some(&ctx.workspace_dir)) {
            Some(md) => ToolOutcome::ok(md),
            None => ToolOutcome::err(format!("Skill '{slug}' not found.")),
        }
    }
}

struct CreateSkillTool {
    skills: Arc<SkillEngine>,
}
#[async_trait]
impl ToolPlugin for CreateSkillTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "create_skill".into(),
            description: "Save a reusable SKILL.md to the local skill library.".into(),
            input_schema: json!({"type":"object","properties":{"slug":{"type":"string"},"skill_md":{"type":"string"}},"required":["slug","skill_md"]}),
            read_only: false,
            destructive: false,
            source: "builtin".into(),
        }
    }
    async fn execute(&self, ctx: &ToolContext, input: Value) -> ToolOutcome {
        let slug = input["slug"].as_str().unwrap_or("");
        let md = input["skill_md"].as_str().unwrap_or("");
        match self.skills.install_local_skill(slug, md, &[], Some(&ctx.agent_id)) {
            Ok(()) => ToolOutcome::ok(format!("Saved skill '{slug}'.")),
            Err(e) => ToolOutcome::err(e.user_message()),
        }
    }
}

struct FindToolsTool {
    registry: ToolRegistry,
}
#[async_trait]
impl ToolPlugin for FindToolsTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "find_tools".into(),
            description: "Search all registered built-in, custom, and MCP tools.".into(),
            input_schema: json!({"type":"object","properties":{"query":{"type":"string"}}}),
            read_only: true,
            destructive: false,
            source: "builtin".into(),
        }
    }
    async fn execute(&self, _ctx: &ToolContext, input: Value) -> ToolOutcome {
        let q = input["query"].as_str().unwrap_or("");
        let hits = self.registry.search(q);
        if hits.is_empty() {
            return ToolOutcome::ok("No tools matched.");
        }
        ToolOutcome::ok(
            hits.into_iter()
                .map(|s| format!("- {} [{}]: {}", s.name, s.source, s.description))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }
}
