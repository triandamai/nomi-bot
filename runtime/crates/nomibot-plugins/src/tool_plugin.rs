use async_trait::async_trait;
pub use nomibot_core::CapabilityId;
use nomibot_core::ContentBlock;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    pub read_only: bool,
    pub destructive: bool,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityStatus {
    pub id: CapabilityId,
    pub available: bool,
    pub tool_names: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ToolContext {
    pub agent_id: String,
    pub agent_name: String,
    pub conversation_id: String,
    pub thread_id: String,
    pub workspace_dir: PathBuf,
    pub confined: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolOutcome {
    pub text: String,
    pub block: Option<ContentBlock>,
    pub is_error: bool,
}

impl ToolOutcome {
    pub fn ok(text: impl Into<String>) -> Self {
        Self { text: text.into(), block: None, is_error: false }
    }

    pub fn ok_with_block(text: impl Into<String>, block: ContentBlock) -> Self {
        Self { text: text.into(), block: Some(block), is_error: false }
    }

    pub fn err(text: impl Into<String>) -> Self {
        Self { text: text.into(), block: None, is_error: true }
    }
}

#[async_trait]
pub trait ToolPlugin: Send + Sync {
    fn spec(&self) -> ToolSpec;
    async fn execute(&self, ctx: &ToolContext, input: Value) -> ToolOutcome;
}

#[derive(Clone, Default)]
pub struct ToolRegistry {
    tools: Arc<RwLock<HashMap<String, Arc<dyn ToolPlugin>>>>,
    capability_bindings: Arc<RwLock<HashMap<CapabilityId, std::collections::BTreeSet<String>>>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, tool: Arc<dyn ToolPlugin>) {
        let name = tool.spec().name;
        if let Ok(mut guard) = self.tools.write() {
            guard.insert(name, tool);
        }
    }

    pub fn unregister(&self, name: &str) {
        if let Ok(mut guard) = self.tools.write() {
            guard.remove(name);
        }
        if let Ok(mut bindings) = self.capability_bindings.write() {
            for tools in bindings.values_mut() {
                tools.remove(name);
            }
        }
    }

    pub fn clear_by_source(&self, source_prefix: &str) {
        let removed_names = if let Ok(mut guard) = self.tools.write() {
            let removed: std::collections::HashSet<String> = guard
                .iter()
                .filter(|(_, tool)| tool.spec().source.starts_with(source_prefix))
                .map(|(name, _)| name.clone())
                .collect();
            guard.retain(|_, tool| !tool.spec().source.starts_with(source_prefix));
            removed
        } else {
            std::collections::HashSet::new()
        };
        if let Ok(mut bindings) = self.capability_bindings.write() {
            for tools in bindings.values_mut() {
                tools.retain(|name| !removed_names.contains(name));
            }
        }
    }

    /// Declares which capability a registered adapter can provide. This is descriptive
    /// metadata only; authorization and permission checks remain separate.
    pub fn bind_capability(&self, capability: CapabilityId, tool_name: &str) -> bool {
        if self.get(tool_name).is_none() {
            return false;
        }
        self.capability_bindings
            .write()
            .map(|mut bindings| {
                bindings
                    .entry(capability)
                    .or_default()
                    .insert(tool_name.to_owned());
            })
            .is_ok()
    }

    pub fn list_capabilities(&self) -> Vec<CapabilityStatus> {
        let registered: std::collections::HashSet<String> = self
            .list_specs()
            .into_iter()
            .map(|spec| spec.name)
            .collect();
        let bindings = self.capability_bindings.read().ok();

        CapabilityId::ALL
            .into_iter()
            .map(|id| {
                let tool_names: Vec<String> = bindings
                    .as_ref()
                    .and_then(|map| map.get(&id))
                    .into_iter()
                    .flat_map(|names| names.iter())
                    .filter(|name| registered.contains(*name))
                    .cloned()
                    .collect();
                CapabilityStatus {
                    id,
                    available: !tool_names.is_empty(),
                    tool_names,
                }
            })
            .collect()
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn ToolPlugin>> {
        self.tools.read().ok()?.get(name).cloned()
    }

    pub fn list_specs(&self) -> Vec<ToolSpec> {
        let mut out: Vec<ToolSpec> = self
            .tools
            .read()
            .map(|g| g.values().map(|t| t.spec()).collect())
            .unwrap_or_default();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    pub fn search(&self, query: &str) -> Vec<ToolSpec> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return self.list_specs();
        }
        self.list_specs()
            .into_iter()
            .filter(|s| s.name.to_lowercase().contains(&q) || s.description.to_lowercase().contains(&q))
            .collect()
    }

    pub async fn execute(&self, name: &str, ctx: &ToolContext, input: Value) -> ToolOutcome {
        let Some(tool) = self.get(name) else {
            return ToolOutcome::err(format!("Unknown tool '{name}'. Use find_tools to discover available tools."));
        };
        tool.execute(ctx, input).await
    }
}
