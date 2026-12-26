use crate::builtin_tools::{cut, resolve_safe_path};
use async_trait::async_trait;
use nomibot_core::ContextProviderView;
use nomibot_storage::Storage;
use serde_json::json;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone)]
pub struct ContextRequest {
    pub agent_id: String,
    pub conversation_id: String,
    pub thread_id: String,
    pub workspace_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct ContextBlock {
    pub provider_id: String,
    pub heading: String,
    pub body: String,
}

#[async_trait]
pub trait ContextProvider: Send + Sync {
    fn view(&self) -> ContextProviderView;
    async fn resolve(&self, req: &ContextRequest) -> Option<ContextBlock>;
}

#[derive(Clone, Default)]
pub struct ContextRegistry {
    providers: Arc<RwLock<Vec<Arc<dyn ContextProvider>>>>,
}

impl ContextRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, provider: Arc<dyn ContextProvider>) {
        if let Ok(mut g) = self.providers.write() {
            let id = provider.view().id;
            g.retain(|p| p.view().id != id);
            g.push(provider);
            g.sort_by_key(|p| p.view().priority);
        }
    }

    pub fn list_views(&self, storage: &Storage) -> Vec<ContextProviderView> {
        let overrides = storage.list_context_providers().unwrap_or_default();
        let list = self.providers.read().map(|g| g.clone()).unwrap_or_default();
        list.into_iter()
            .map(|p| {
                let mut v = p.view();
                if let Some(ov) = overrides.iter().find(|o| o.id == v.id) {
                    v.enabled = ov.enabled;
                    v.priority = ov.priority;
                    v.token_budget = ov.token_budget;
                    v.config = ov.config.clone();
                }
                v
            })
            .collect()
    }

    pub async fn assemble(&self, storage: &Storage, req: &ContextRequest) -> Vec<ContextBlock> {
        let views = self.list_views(storage);
        let list = self.providers.read().map(|g| g.clone()).unwrap_or_default();
        let mut out = Vec::new();
        for p in list {
            let view = views.iter().find(|v| v.id == p.view().id);
            if view.is_some_and(|v| !v.enabled) {
                continue;
            }
            if let Some(block) = p.resolve(req).await {
                out.push(block);
            }
        }
        out
    }
}

pub fn register_default_context_providers(registry: &ContextRegistry, storage: Storage) {
    registry.register(Arc::new(FileLedgerProvider { storage: storage.clone() }));
    registry.register(Arc::new(EpisodeProvider { storage }));
    registry.register(Arc::new(WorkspaceRulesProvider));
}

struct FileLedgerProvider {
    storage: Storage,
}
#[async_trait]
impl ContextProvider for FileLedgerProvider {
    fn view(&self) -> ContextProviderView {
        ContextProviderView {
            id: "file_ledger".into(),
            name: "File Ledger".into(),
            description: "Tracks files written or edited during this conversation.".into(),
            enabled: true,
            priority: 10,
            token_budget: 400,
            config: json!({}),
        }
    }
    async fn resolve(&self, req: &ContextRequest) -> Option<ContextBlock> {
        let entries = self.storage.list_file_ledger(&req.conversation_id).ok()?;
        if entries.is_empty() {
            return None;
        }
        let body = entries
            .into_iter()
            .map(|(p, a, n)| format!("- {a} `{p}` ({n})"))
            .collect::<Vec<_>>()
            .join("\n");
        Some(ContextBlock { provider_id: "file_ledger".into(), heading: "Files touched in this chat".into(), body })
    }
}

struct EpisodeProvider {
    storage: Storage,
}
#[async_trait]
impl ContextProvider for EpisodeProvider {
    fn view(&self) -> ContextProviderView {
        ContextProviderView {
            id: "episodes".into(),
            name: "Episode Summaries".into(),
            description: "Injects compacted summaries of earlier turns in long threads.".into(),
            enabled: true,
            priority: 20,
            token_budget: 800,
            config: json!({}),
        }
    }
    async fn resolve(&self, req: &ContextRequest) -> Option<ContextBlock> {
        let eps = self.storage.list_episodes(&req.conversation_id, &req.thread_id).ok()?;
        if eps.is_empty() {
            return None;
        }
        Some(ContextBlock { provider_id: "episodes".into(), heading: "Earlier in this thread".into(), body: eps.join("\n\n") })
    }
}

struct WorkspaceRulesProvider;
#[async_trait]
impl ContextProvider for WorkspaceRulesProvider {
    fn view(&self) -> ContextProviderView {
        ContextProviderView {
            id: "workspace_rules".into(),
            name: "Workspace Rules".into(),
            description: "Loads AGENTS.md or NOMIBOT.md from the agent's workspace if present.".into(),
            enabled: true,
            priority: 5,
            token_budget: 1000,
            config: json!({}),
        }
    }
    async fn resolve(&self, req: &ContextRequest) -> Option<ContextBlock> {
        for name in ["NOMIBOT.md", "AGENTS.md"] {
            // A link could point at a private file elsewhere.
            let Ok(p) = resolve_safe_path(&req.workspace_dir, name, true) else {
                continue;
            };
            if let Ok(content) = tokio::fs::read_to_string(&p).await {
                if !content.trim().is_empty() {
                    let capped = if content.len() > 4_000 { format!("{}\n…", cut(&content, 4_000)) } else { content };
                    return Some(ContextBlock {
                        provider_id: "workspace_rules".into(),
                        heading: format!("Workspace rules ({name})"),
                        body: capped,
                    });
                }
            }
        }
        None
    }
}
