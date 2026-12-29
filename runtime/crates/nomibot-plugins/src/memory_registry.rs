use async_trait::async_trait;
use nomibot_core::{CoreError, MemoryBackendConfig, MemoryBackendKind, MemoryItem, MemoryKind, MemoryScopeKind};
use nomibot_storage::{now_ms, Storage};
use std::path::PathBuf;

#[async_trait]
pub trait MemoryBackend: Send + Sync {
    async fn retrieve(&self, query: &str, scope_id: Option<&str>, embedding: Option<&[f32]>, limit: usize) -> Vec<MemoryItem>;
    async fn save(&self, item: &MemoryItem, embedding: Option<&[f32]>) -> Result<(), CoreError>;
    async fn remove(&self, id: &str) -> Result<bool, CoreError>;
    async fn mark_used(&self, ids: &[String]);
}

pub struct LocalSqliteMemory {
    storage: Storage,
    min_similarity: f64,
}

impl LocalSqliteMemory {
    pub fn new(storage: Storage, min_similarity: f64) -> Self {
        Self { storage, min_similarity }
    }
}

#[async_trait]
impl MemoryBackend for LocalSqliteMemory {
    async fn retrieve(&self, query: &str, scope_id: Option<&str>, embedding: Option<&[f32]>, limit: usize) -> Vec<MemoryItem> {
        self.storage
            .search_memories_hybrid(query, embedding, scope_id, self.min_similarity, limit)
            .unwrap_or_default()
    }

    async fn save(&self, item: &MemoryItem, embedding: Option<&[f32]>) -> Result<(), CoreError> {
        self.storage.upsert_memory(item, embedding)
    }

    async fn remove(&self, id: &str) -> Result<bool, CoreError> {
        self.storage.delete_memory(id)
    }

    async fn mark_used(&self, ids: &[String]) {
        let _ = self.storage.mark_memories_used(ids);
    }
}

/// Human-editable Markdown vault memory backend (Obsidian-friendly `MEMORY.md` folder).
pub struct MarkdownVaultMemory {
    vault_dir: PathBuf,
}

impl MarkdownVaultMemory {
    pub fn new(vault_dir: PathBuf) -> Self {
        Self { vault_dir }
    }
}

#[async_trait]
impl MemoryBackend for MarkdownVaultMemory {
    async fn retrieve(&self, query: &str, _scope_id: Option<&str>, _embedding: Option<&[f32]>, limit: usize) -> Vec<MemoryItem> {
        let q = query.to_lowercase();
        let Ok(entries) = std::fs::read_dir(&self.vault_dir) else { return Vec::new() };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&p) {
                if q.is_empty() || text.to_lowercase().contains(&q) {
                    out.push(MemoryItem {
                        id: p.file_stem().and_then(|s| s.to_str()).unwrap_or("note").to_owned(),
                        content: text.chars().take(600).collect(),
                        kind: MemoryKind::Fact,
                        scope: MemoryScopeKind::GlobalUser,
                        scope_id: None,
                        weight: 1.0,
                        pinned: false,
                        archived: false,
                        created_at_ms: now_ms(),
                        last_used_at_ms: None,
                    });
                }
            }
            if out.len() >= limit {
                break;
            }
        }
        out
    }

    async fn save(&self, item: &MemoryItem, _embedding: Option<&[f32]>) -> Result<(), CoreError> {
        std::fs::create_dir_all(&self.vault_dir)
            .map_err(|e| CoreError::runtime(format!("Could not create vault folder: {e}"), false))?;
        let path = self.vault_dir.join(format!("{}.md", item.id));
        std::fs::write(path, &item.content)
            .map_err(|e| CoreError::runtime(format!("Could not write memory note: {e}"), false))
    }

    async fn remove(&self, id: &str) -> Result<bool, CoreError> {
        let path = self.vault_dir.join(format!("{id}.md"));
        if path.exists() {
            std::fs::remove_file(path)
                .map_err(|e| CoreError::runtime(format!("Could not remove memory note: {e}"), false))?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    async fn mark_used(&self, _ids: &[String]) {}
}

pub fn build_memory_backend(storage: Storage, cfg: &MemoryBackendConfig) -> Box<dyn MemoryBackend> {
    match cfg.kind {
        MemoryBackendKind::MarkdownVault => {
            let dir = cfg
                .vault_path
                .as_deref()
                .map(PathBuf::from)
                .unwrap_or_else(|| storage.data_dir().join("memory-vault"));
            Box::new(MarkdownVaultMemory::new(dir))
        }
        MemoryBackendKind::LocalSqlite | MemoryBackendKind::McpAdapter => {
            Box::new(LocalSqliteMemory::new(storage, cfg.min_similarity))
        }
    }
}
