use crate::database::Storage;
use crate::automations::plan_workflow;
use crate::vector::{cosine_similarity, decode_embedding, encode_embedding, rrf_score};
use nomibot_core::*;
use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn enum_to_str<T: serde::Serialize>(val: &T) -> String {
    serde_json::to_value(val)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

pub(crate) fn str_to_enum<T: serde::de::DeserializeOwned + Default>(s: &str) -> T {
    serde_json::from_value(Value::String(s.to_owned())).unwrap_or_default()
}

fn provider_account_from_row(row: &Row<'_>) -> rusqlite::Result<ProviderAccount> {
    let id: String = row.get(0)?;
    let provider_id: String = row.get(1)?;
    let auth_method: String = row.get(5)?;
    let credential_ref: Option<String> = row.get(6)?;
    let has_legacy_credential: Option<String> = row.get(7)?;
    Ok(ProviderAccount {
        id: id.clone(),
        provider_id: str_to_enum(&provider_id),
        label: row.get(2)?,
        base_url: row.get(3)?,
        default_model_id: row.get(4)?,
        auth_method: str_to_enum(&auth_method),
        credential_ref: credential_ref
            .or_else(|| has_legacy_credential.map(|_| format!("provider:{id}"))),
        enabled: row.get::<_, i32>(8)? != 0,
    })
}

pub(crate) fn append_event_to_connection(
    conn: &Connection,
    event: DomainEvent,
    timestamp_ms: u64,
) -> Result<DomainEventEnvelope, CoreError> {
    append_event_to_connection_with_metadata(conn, event, timestamp_ms, None, None)
}

pub(crate) fn append_event_to_connection_with_metadata(
    conn: &Connection,
    event: DomainEvent,
    timestamp_ms: u64,
    correlation_id: Option<&str>,
    causation_id: Option<&str>,
) -> Result<DomainEventEnvelope, CoreError> {
    let payload_json = serde_json::to_string(&event)
        .map_err(|e| CoreError::runtime(format!("Failed encoding event: {e}"), false))?;
    let event_id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO domain_events (
            schema_version, event_id, correlation_id, causation_id, timestamp_ms, payload_json
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            CURRENT_EVENT_SCHEMA_VERSION as i64,
            event_id,
            correlation_id,
            causation_id,
            timestamp_ms as i64,
            payload_json
        ],
    )
    .map_err(|e| CoreError::runtime(format!("Failed inserting event: {e}"), false))?;
    Ok(DomainEventEnvelope {
        schema_version: CURRENT_EVENT_SCHEMA_VERSION,
        event_id: Some(event_id),
        correlation_id: correlation_id.map(str::to_owned),
        causation_id: causation_id.map(str::to_owned),
        seq: conn.last_insert_rowid() as u64,
        timestamp_ms,
        event,
    })
}

pub(crate) fn ensure_row_exists(
    conn: &Connection,
    table: &str,
    id: &str,
    entity: &str,
) -> Result<(), CoreError> {
    let query = format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE id = ?1)");
    let exists: bool = conn
        .query_row(&query, params![id], |r| r.get(0))
        .map_err(|e| CoreError::runtime(format!("Could not verify {entity}: {e}"), false))?;
    if !exists {
        return Err(CoreError::not_found(
            entity,
            id,
            format!("{} not found.", capitalize(entity)),
        ));
    }
    Ok(())
}

fn capitalize(value: &str) -> String {
    let mut chars = value.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default()
}

impl Storage {
    // ── Events ───────────────────────────────────────────────────────────────
    pub fn append_event(
        &self,
        event: DomainEvent,
        timestamp_ms: u64,
    ) -> Result<DomainEventEnvelope, CoreError> {
        self.with_conn_mut(|conn| append_event_to_connection(conn, event, timestamp_ms))
    }

    pub fn latest_seq(&self) -> Result<u64, CoreError> {
        self.with_conn(|conn| {
            let seq: i64 = conn
                .query_row("SELECT COALESCE(MAX(seq), 0) FROM domain_events", [], |r| {
                    r.get(0)
                })
                .unwrap_or(0);
            Ok(seq as u64)
        })
    }

    pub fn events_after(
        &self,
        after_seq: u64,
        limit: u32,
    ) -> Result<Vec<DomainEventEnvelope>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT schema_version, event_id, correlation_id, causation_id,
                            seq, timestamp_ms, payload_json
                     FROM domain_events WHERE seq > ?1 ORDER BY seq ASC LIMIT ?2",
                )
                .map_err(|e| CoreError::runtime(format!("Failed querying events: {e}"), false))?;
            let rows = stmt
                .query_map(params![after_seq as i64, limit as i64], |r| {
                    let schema_version: i64 = r.get(0)?;
                    let event_id: String = r.get(1)?;
                    let correlation_id: Option<String> = r.get(2)?;
                    let causation_id: Option<String> = r.get(3)?;
                    let seq: i64 = r.get(4)?;
                    let ts: i64 = r.get(5)?;
                    let json: String = r.get(6)?;
                    Ok((
                        schema_version as u16,
                        event_id,
                        correlation_id,
                        causation_id,
                        seq as u64,
                        ts as u64,
                        json,
                    ))
                })
                .map_err(|e| CoreError::runtime(format!("Failed reading events: {e}"), false))?;
            let mut out = Vec::new();
            for row in rows.flatten() {
                if let Ok(event) = serde_json::from_str::<DomainEvent>(&row.6) {
                    out.push(DomainEventEnvelope {
                        schema_version: row.0,
                        event_id: Some(row.1),
                        correlation_id: row.2,
                        causation_id: row.3,
                        seq: row.4,
                        timestamp_ms: row.5,
                        event,
                    });
                }
            }
            Ok(out)
        })
    }

    // ── Meta ─────────────────────────────────────────────────────────────────
    pub fn get_meta(&self, key: &str) -> Result<Option<String>, CoreError> {
        self.with_conn(|conn| {
            conn.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|e| CoreError::runtime(format!("Could not read meta value: {e}"), false))
        })
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save meta value: {e}"), false))?;
            Ok(())
        })
    }

    pub fn delete_meta(&self, key: &str) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM meta WHERE key = ?1", params![key])
                .map_err(|e| {
                    CoreError::runtime(format!("Could not delete meta value: {e}"), false)
                })?;
            Ok(())
        })
    }

    // ── Agents ───────────────────────────────────────────────────────────────
    pub fn upsert_agent(&self, agent: &AgentProfile) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            let tools = serde_json::to_string(&agent.enabled_tools).unwrap_or_else(|_| "[]".into());
            let mcps = serde_json::to_string(&agent.enabled_mcp_servers).unwrap_or_else(|_| "[]".into());
            conn.execute(
                "INSERT INTO agents (
                    id, name, title, avatar_seed, accent_color, system_soul, base_soul_id,
                    workspace_dir, runtime_kind, acp_flavor, acp_command, provider_id, model_id,
                    permission_level, pinned, hidden, uses_memory, max_tool_turns,
                    enabled_tools_json, enabled_mcp_servers_json, created_at_ms, updated_at_ms
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22)
                 ON CONFLICT(id) DO UPDATE SET
                    name=excluded.name, title=excluded.title, accent_color=excluded.accent_color,
                    system_soul=excluded.system_soul, base_soul_id=excluded.base_soul_id,
                    workspace_dir=excluded.workspace_dir, runtime_kind=excluded.runtime_kind,
                    acp_flavor=excluded.acp_flavor, acp_command=excluded.acp_command,
                    provider_id=excluded.provider_id, model_id=excluded.model_id,
                    permission_level=excluded.permission_level, pinned=excluded.pinned,
                    hidden=excluded.hidden, uses_memory=excluded.uses_memory,
                    max_tool_turns=excluded.max_tool_turns,
                    enabled_tools_json=excluded.enabled_tools_json,
                    enabled_mcp_servers_json=excluded.enabled_mcp_servers_json,
                    updated_at_ms=excluded.updated_at_ms",
                params![
                    agent.id, agent.name, agent.title, agent.avatar_seed, agent.accent_color,
                    agent.system_soul, agent.base_soul_id, agent.workspace_dir,
                    enum_to_str(&agent.runtime_kind),
                    agent.acp_flavor.as_ref().map(enum_to_str),
                    agent.acp_command, agent.provider_id, agent.model_id,
                    enum_to_str(&agent.permission_level),
                    agent.pinned as i32, agent.hidden as i32, agent.uses_memory as i32,
                    agent.max_tool_turns as i64, tools, mcps,
                    agent.created_at_ms as i64, agent.updated_at_ms as i64,
                ],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save agent: {e}"), false))?;
            Ok(())
        })
    }

    pub fn get_agent(&self, id: &str) -> Result<Option<AgentProfile>, CoreError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, name, title, avatar_seed, accent_color, system_soul, base_soul_id,
                        workspace_dir, runtime_kind, acp_flavor, acp_command, provider_id, model_id,
                        permission_level, pinned, hidden, uses_memory, max_tool_turns,
                        enabled_tools_json, enabled_mcp_servers_json, created_at_ms, updated_at_ms
                 FROM agents WHERE id = ?1",
                params![id],
                row_to_agent,
            )
            .optional()
            .map_err(|e| CoreError::runtime(format!("Could not load agent: {e}"), false))
        })
    }

    pub fn list_agents(&self) -> Result<Vec<AgentProfile>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, name, title, avatar_seed, accent_color, system_soul, base_soul_id,
                            workspace_dir, runtime_kind, acp_flavor, acp_command, provider_id, model_id,
                            permission_level, pinned, hidden, uses_memory, max_tool_turns,
                            enabled_tools_json, enabled_mcp_servers_json, created_at_ms, updated_at_ms
                     FROM agents ORDER BY pinned DESC, updated_at_ms DESC",
                )
                .map_err(|e| CoreError::runtime(format!("Could not list agents: {e}"), false))?;
            let rows = stmt
                .query_map([], row_to_agent)
                .map_err(|e| CoreError::runtime(format!("Could not read agents: {e}"), false))?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn delete_agent(&self, id: &str) -> Result<bool, CoreError> {
        self.with_conn(|conn| {
            let n = conn
                .execute("DELETE FROM agents WHERE id = ?1", params![id])
                .map_err(|e| CoreError::runtime(format!("Could not delete agent: {e}"), false))?;
            Ok(n > 0)
        })
    }

    // ── Threads & Messages ───────────────────────────────────────────────────
    pub fn ensure_main_thread(&self, agent_id: &str) -> Result<String, CoreError> {
        self.with_conn(|conn| {
            let existing: Option<String> = conn
                .query_row(
                    "SELECT id FROM threads WHERE agent_id = ?1 AND is_main = 1 LIMIT 1",
                    params![agent_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| CoreError::runtime(format!("Could not look up thread: {e}"), false))?;
            if let Some(id) = existing {
                return Ok(id);
            }
            let id = format!("main-{agent_id}");
            let ts = now_ms() as i64;
            conn.execute(
                "INSERT INTO threads (id, agent_id, title, is_main, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, 'Main', 1, ?3, ?3)",
                params![id, agent_id, ts],
            )
            .map_err(|e| CoreError::runtime(format!("Could not create main thread: {e}"), false))?;
            Ok(id)
        })
    }

    pub fn create_thread(
        &self,
        agent_id: &str,
        title: &str,
        parent_thread_id: Option<&str>,
        branched_from_message_id: Option<&str>,
    ) -> Result<String, CoreError> {
        let id = uuid::Uuid::new_v4().to_string();
        let ts = now_ms() as i64;
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO threads (id, agent_id, title, is_main, parent_thread_id, branched_from_message_id, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, 0, ?4, ?5, ?6, ?6)",
                params![id, agent_id, title, parent_thread_id, branched_from_message_id, ts],
            )
            .map_err(|e| CoreError::runtime(format!("Could not create thread: {e}"), false))?;
            Ok(id)
        })
    }

    /// Older apps kept Studio chats without listing them, so a restart hid them. This lists them
    /// again under the crew member they were with, named after the first message.
    pub fn recover_studio_chats(&self) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO threads (id, agent_id, title, is_main, created_at_ms, updated_at_ms)
                 SELECT m.thread_id, m.conversation_id,
                        COALESCE((SELECT substr(trim(replace(u.text, char(10), ' ')), 1, 60) FROM messages u
                                  WHERE u.thread_id = m.thread_id AND u.role = 'user'
                                  ORDER BY u.created_at_ms LIMIT 1), 'Studio chat'),
                        0, MIN(m.created_at_ms), MAX(m.created_at_ms)
                 FROM messages m WHERE m.thread_id LIKE 'studio-%'
                 GROUP BY m.thread_id, m.conversation_id",
                [],
            )
            .map_err(|e| CoreError::runtime(format!("Could not recover chats: {e}"), false))?;
            Ok(())
        })
    }

    pub fn list_threads(&self, agent_id: &str) -> Result<Vec<ThreadSummary>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT t.id, t.agent_id, t.title, t.is_main, t.parent_thread_id, t.branched_from_message_id,
                            (SELECT COUNT(*) FROM messages m WHERE m.thread_id = t.id), t.updated_at_ms
                     FROM threads t WHERE t.agent_id = ?1 ORDER BY t.is_main DESC, t.updated_at_ms DESC",
                )
                .map_err(|e| CoreError::runtime(format!("Could not list threads: {e}"), false))?;
            let rows = stmt
                .query_map(params![agent_id], |r| {
                    Ok(ThreadSummary {
                        id: r.get(0)?,
                        agent_id: r.get(1)?,
                        title: r.get(2)?,
                        is_main: r.get::<_, i32>(3)? != 0,
                        parent_thread_id: r.get(4)?,
                        branched_from_message_id: r.get(5)?,
                        message_count: r.get::<_, i64>(6)? as u32,
                        updated_at_ms: r.get::<_, i64>(7)? as u64,
                    })
                })
                .map_err(|e| CoreError::runtime(format!("Could not read threads: {e}"), false))?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn append_message(&self, msg: &MessageView) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            let blocks = serde_json::to_string(&msg.blocks).unwrap_or_else(|_| "[]".into());
            conn.execute(
                "INSERT INTO messages (id, conversation_id, thread_id, role, sender_name, sender_agent_id, text, blocks_json, created_at_ms)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![
                    msg.id, msg.conversation_id, msg.thread_id, enum_to_str(&msg.role),
                    msg.sender_name, msg.sender_agent_id, msg.text, blocks, msg.created_at_ms as i64,
                ],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save message: {e}"), false))?;
            let _ = conn.execute(
                "UPDATE threads SET updated_at_ms = ?1 WHERE id = ?2",
                params![msg.created_at_ms as i64, msg.thread_id],
            );
            if msg.role == MessageRole::User {
                let first_line = msg.text.trim().lines().next().unwrap_or_default();
                let title: String = first_line.chars().take(60).collect();
                if !title.is_empty() {
                    let _ = conn.execute(
                        "UPDATE threads SET title = ?1 WHERE id = ?2 AND title = ?3 AND is_main = 0",
                        params![title, msg.thread_id, NEW_THREAD_TITLE],
                    );
                }
            }
            Ok(())
        })
    }

    pub fn list_messages(
        &self,
        conversation_id: &str,
        thread_id: &str,
        limit: u32,
    ) -> Result<Vec<MessageView>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, conversation_id, thread_id, role, sender_name, sender_agent_id, text, blocks_json, created_at_ms
                     FROM (
                       SELECT * FROM messages WHERE conversation_id = ?1 AND thread_id = ?2
                       ORDER BY created_at_ms DESC LIMIT ?3
                     ) ORDER BY created_at_ms ASC",
                )
                .map_err(|e| CoreError::runtime(format!("Could not query messages: {e}"), false))?;
            let rows = stmt
                .query_map(params![conversation_id, thread_id, limit as i64], |r| {
                    let role_s: String = r.get(3)?;
                    let blocks_s: String = r.get(7)?;
                    Ok(MessageView {
                        id: r.get(0)?,
                        conversation_id: r.get(1)?,
                        thread_id: r.get(2)?,
                        role: str_to_enum(&role_s),
                        sender_name: r.get(4)?,
                        sender_agent_id: r.get(5)?,
                        text: r.get(6)?,
                        blocks: serde_json::from_str(&blocks_s).unwrap_or_default(),
                        created_at_ms: r.get::<_, i64>(8)? as u64,
                    })
                })
                .map_err(|e| CoreError::runtime(format!("Could not read messages: {e}"), false))?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn update_approval_status_in_messages(
        &self,
        request_id: &str,
        new_status: ApprovalStatus,
    ) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT id, blocks_json FROM messages WHERE blocks_json LIKE ?1")
                .map_err(|e| {
                    CoreError::runtime(format!("Could not find approval message: {e}"), false)
                })?;
            let pattern = format!("%{request_id}%");
            let found: Vec<(String, String)> = stmt
                .query_map(params![pattern], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(|e| {
                    CoreError::runtime(format!("Could not read approval message: {e}"), false)
                })?
                .flatten()
                .collect();
            for (msg_id, raw) in found {
                if let Ok(mut blocks) = serde_json::from_str::<Vec<ContentBlock>>(&raw) {
                    let mut changed = false;
                    for block in &mut blocks {
                        if let ContentBlock::Approval {
                            request_id: rid,
                            status,
                            ..
                        } = block
                        {
                            if rid == request_id {
                                *status = new_status;
                                changed = true;
                            }
                        }
                    }
                    if changed {
                        let updated = serde_json::to_string(&blocks).unwrap_or(raw);
                        conn.execute(
                            "UPDATE messages SET blocks_json = ?1 WHERE id = ?2",
                            params![updated, msg_id],
                        )
                        .map_err(|e| {
                            CoreError::runtime(
                                format!("Could not update approval block: {e}"),
                                false,
                            )
                        })?;
                    }
                }
            }
            Ok(())
        })
    }

    // ── Crash-safe FIFO Queue ────────────────────────────────────────────────
    pub fn enqueue_item(
        &self,
        agent_id: &str,
        conversation_id: &str,
        thread_id: &str,
        sender: &str,
        preview: &str,
        payload_json: &str,
    ) -> Result<QueueItemView, CoreError> {
        let id = uuid::Uuid::new_v4().to_string();
        let ts = now_ms();
        self.with_conn_mut(|conn| {
            let next_pos: i64 = conn
                .query_row(
                    "SELECT COALESCE(MAX(position), 0) + 1 FROM message_queue WHERE agent_id = ?1",
                    params![agent_id],
                    |r| r.get(0),
                )
                .unwrap_or(1);
            conn.execute(
                "INSERT INTO message_queue (id, agent_id, conversation_id, thread_id, sender, preview, payload_json, status, position, created_at_ms)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,'queued',?8,?9)",
                params![id, agent_id, conversation_id, thread_id, sender, preview, payload_json, next_pos, ts as i64],
            )
            .map_err(|e| CoreError::runtime(format!("Could not enqueue message: {e}"), false))?;
            Ok(QueueItemView {
                id,
                agent_id: agent_id.to_owned(),
                thread_id: thread_id.to_owned(),
                preview: preview.to_owned(),
                sender: sender.to_owned(),
                status: QueueItemStatus::Queued,
                created_at_ms: ts,
            })
        })
    }

    pub fn list_queue(&self, agent_id: &str) -> Result<Vec<QueueItemView>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, agent_id, thread_id, preview, sender, status, created_at_ms
                     FROM message_queue
                     WHERE agent_id = ?1 AND status IN ('queued','paused','running')
                     ORDER BY position ASC",
                )
                .map_err(|e| CoreError::runtime(format!("Could not list queue: {e}"), false))?;
            let rows = stmt
                .query_map(params![agent_id], |r| {
                    let s: String = r.get(5)?;
                    Ok(QueueItemView {
                        id: r.get(0)?,
                        agent_id: r.get(1)?,
                        thread_id: r.get(2)?,
                        preview: r.get(3)?,
                        sender: r.get(4)?,
                        status: str_to_enum_queue(&s),
                        created_at_ms: r.get::<_, i64>(6)? as u64,
                    })
                })
                .map_err(|e| CoreError::runtime(format!("Could not read queue: {e}"), false))?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn claim_next_queued(
        &self,
        agent_id: &str,
    ) -> Result<Option<(String, String, String, String)>, CoreError> {
        self.with_conn_mut(|conn| {
            let row: Option<(String, String, String, String)> = conn
                .query_row(
                    "SELECT id, conversation_id, thread_id, payload_json FROM message_queue
                     WHERE agent_id = ?1 AND status = 'queued' ORDER BY position ASC LIMIT 1",
                    params![agent_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()
                .map_err(|e| {
                    CoreError::runtime(format!("Could not claim queued item: {e}"), false)
                })?;
            if let Some((ref id, ..)) = row {
                conn.execute(
                    "UPDATE message_queue SET status = 'running' WHERE id = ?1",
                    params![id],
                )
                .map_err(|e| {
                    CoreError::runtime(format!("Could not update queue item: {e}"), false)
                })?;
            }
            Ok(row)
        })
    }

    pub fn set_queue_status(&self, id: &str, status: QueueItemStatus) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE message_queue SET status = ?1 WHERE id = ?2",
                params![enum_to_str(&status), id],
            )
            .map_err(|e| CoreError::runtime(format!("Could not set queue status: {e}"), false))?;
            Ok(())
        })
    }

    pub fn pause_or_resume_queue(&self, agent_id: &str, pause: bool) -> Result<(), CoreError> {
        let (from, to) = if pause {
            ("queued", "paused")
        } else {
            ("paused", "queued")
        };
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE message_queue SET status = ?1 WHERE agent_id = ?2 AND status = ?3",
                params![to, agent_id, from],
            )
            .map_err(|e| CoreError::runtime(format!("Could not update queue: {e}"), false))?;
            Ok(())
        })
    }

    pub fn clear_queue(&self, agent_id: &str) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE message_queue SET status = 'cancelled' WHERE agent_id = ?1 AND status IN ('queued','paused')",
                params![agent_id],
            )
            .map_err(|e| CoreError::runtime(format!("Could not clear queue: {e}"), false))?;
            Ok(())
        })
    }

    pub fn recover_stale_queue(&self) -> Result<usize, CoreError> {
        self.with_conn(|conn| {
            let n = conn
                .execute(
                    "UPDATE message_queue SET status = 'queued' WHERE status = 'running'",
                    [],
                )
                .map_err(|e| CoreError::runtime(format!("Could not recover queue: {e}"), false))?;
            Ok(n)
        })
    }

    // ── Approvals ────────────────────────────────────────────────────────────
    #[allow(clippy::too_many_arguments)]
    pub fn insert_approval(
        &self,
        request_id: &str,
        agent_id: &str,
        conversation_id: &str,
        thread_id: &str,
        tool_name: &str,
        summary: &str,
        target_path: Option<&str>,
        execution_task_id: Option<&str>,
        execution_attempt_id: Option<&str>,
        arguments: Option<&Value>,
    ) -> Result<(), CoreError> {
        let arguments_hash = arguments
            .map(serde_json::to_string)
            .transpose()
            .map_err(|error| {
                CoreError::runtime(
                    format!("Could not encode approved tool arguments: {error}"),
                    false,
                )
            })?
            .map(|value| hash_token(&value));
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO approvals (
                    request_id, agent_id, conversation_id, thread_id, tool_name, summary,
                    target_path, status, created_at_ms, execution_task_id,
                    execution_attempt_id, arguments_hash
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,'pending',?8,?9,?10,?11)",
                params![
                    request_id,
                    agent_id,
                    conversation_id,
                    thread_id,
                    tool_name,
                    summary,
                    target_path,
                    now_ms() as i64,
                    execution_task_id,
                    execution_attempt_id,
                    arguments_hash
                ],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save approval: {e}"), false))?;
            Ok(())
        })
    }

    pub fn resolve_approval(
        &self,
        request_id: &str,
        decision: ApprovalDecision,
    ) -> Result<Option<(String, String, Option<String>)>, CoreError> {
        self.with_conn(|conn| {
            let meta: Option<(String, String, Option<String>)> = conn
                .query_row(
                    "SELECT agent_id, tool_name, execution_attempt_id
                     FROM approvals WHERE request_id = ?1 AND status = 'pending'",
                    params![request_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .map_err(|e| CoreError::runtime(format!("Could not read approval: {e}"), false))?;
            let Some((agent_id, tool_name, execution_attempt_id)) = meta else {
                return Ok(None);
            };
            let status = match decision {
                ApprovalDecision::Decline => "declined",
                ApprovalDecision::Accept | ApprovalDecision::AlwaysAllowForAgent => "accepted",
            };
            conn.execute(
                "UPDATE approvals SET status = ?1, decision = ?2, resolved_at_ms = ?3 WHERE request_id = ?4",
                params![status, enum_to_str(&decision), now_ms() as i64, request_id],
            )
            .map_err(|e| CoreError::runtime(format!("Could not resolve approval: {e}"), false))?;
            if decision == ApprovalDecision::AlwaysAllowForAgent {
                let _ = conn.execute(
                    "INSERT OR IGNORE INTO always_allowed_tools (agent_id, tool_name) VALUES (?1, ?2)",
                    params![agent_id, tool_name],
                );
            }
            Ok(Some((agent_id, tool_name, execution_attempt_id)))
        })
    }

    pub fn consume_execution_approval(
        &self,
        task_id: &str,
        attempt_id: &str,
        agent_id: &str,
        tool_name: &str,
        arguments: &Value,
    ) -> Result<bool, CoreError> {
        let serialized_arguments = serde_json::to_string(arguments).map_err(|error| {
            CoreError::runtime(
                format!("Could not encode tool arguments for approval: {error}"),
                false,
            )
        })?;
        let arguments_hash = hash_token(&serialized_arguments);
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not start approval grant consumption: {error}"),
                        false,
                    )
                })?;
            let request_id: Option<String> = tx
                .query_row(
                    "SELECT request_id FROM approvals
                     WHERE execution_task_id = ?1
                       AND execution_attempt_id = ?2
                       AND agent_id = ?3
                       AND tool_name = ?4
                       AND arguments_hash = ?5
                       AND status = 'accepted'
                       AND consumed_at_ms IS NULL
                     ORDER BY created_at_ms, request_id
                     LIMIT 1",
                    params![task_id, attempt_id, agent_id, tool_name, arguments_hash],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not find approved execution tool call: {error}"),
                        false,
                    )
                })?;
            if let Some(request_id) = request_id {
                tx.execute(
                    "UPDATE approvals SET consumed_at_ms = ?1
                     WHERE request_id = ?2 AND consumed_at_ms IS NULL",
                    params![now_ms() as i64, request_id],
                )
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not consume approved execution tool call: {error}"),
                        false,
                    )
                })?;
                tx.commit().map_err(|error| {
                    CoreError::runtime(
                        format!("Could not commit approval grant consumption: {error}"),
                        false,
                    )
                })?;
                Ok(true)
            } else {
                tx.commit().map_err(|error| {
                    CoreError::runtime(
                        format!("Could not finish approval grant lookup: {error}"),
                        false,
                    )
                })?;
                Ok(false)
            }
        })
    }

    pub fn is_tool_always_allowed(
        &self,
        agent_id: &str,
        tool_name: &str,
    ) -> Result<bool, CoreError> {
        self.with_conn(|conn| {
            let exists: Option<i32> = conn
                .query_row(
                    "SELECT 1 FROM always_allowed_tools WHERE agent_id = ?1 AND tool_name = ?2",
                    params![agent_id, tool_name],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| {
                    CoreError::runtime(format!("Could not check tool permission: {e}"), false)
                })?;
            Ok(exists.is_some())
        })
    }

    pub fn count_pending_approvals(&self, agent_id: Option<&str>) -> Result<u32, CoreError> {
        self.with_conn(|conn| {
            let count: i64 = match agent_id {
                Some(id) => conn.query_row(
                    "SELECT COUNT(*) FROM approvals WHERE agent_id = ?1 AND status = 'pending'",
                    params![id],
                    |r| r.get(0),
                ),
                None => conn.query_row(
                    "SELECT COUNT(*) FROM approvals WHERE status = 'pending'",
                    [],
                    |r| r.get(0),
                ),
            }
            .unwrap_or(0);
            Ok(count as u32)
        })
    }

    // ── Channels ─────────────────────────────────────────────────────────────
    pub fn upsert_channel(&self, ch: &ChannelView) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            let members = serde_json::to_string(&ch.member_agent_ids).unwrap_or_else(|_| "[]".into());
            conn.execute(
                "INSERT INTO channels (id, name, topic, owner_agent_id, member_agent_ids_json, archived, created_at_ms, updated_at_ms)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name, topic=excluded.topic, owner_agent_id=excluded.owner_agent_id,
                   member_agent_ids_json=excluded.member_agent_ids_json, archived=excluded.archived,
                   updated_at_ms=excluded.updated_at_ms",
                params![ch.id, ch.name, ch.topic, ch.owner_agent_id, members, ch.archived as i32, ch.created_at_ms as i64, ch.updated_at_ms as i64],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save channel: {e}"), false))?;
            Ok(())
        })
    }

    pub fn list_channels(&self) -> Result<Vec<ChannelView>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT id, name, topic, owner_agent_id, member_agent_ids_json, archived, created_at_ms, updated_at_ms FROM channels ORDER BY updated_at_ms DESC")
                .map_err(|e| CoreError::runtime(format!("Could not list channels: {e}"), false))?;
            let rows = stmt
                .query_map([], |r| {
                    let members_s: String = r.get(4)?;
                    Ok(ChannelView {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        topic: r.get(2)?,
                        owner_agent_id: r.get(3)?,
                        member_agent_ids: serde_json::from_str(&members_s).unwrap_or_default(),
                        archived: r.get::<_, i32>(5)? != 0,
                        created_at_ms: r.get::<_, i64>(6)? as u64,
                        updated_at_ms: r.get::<_, i64>(7)? as u64,
                    })
                })
                .map_err(|e| CoreError::runtime(format!("Could not read channels: {e}"), false))?;
            Ok(rows.flatten().collect())
        })
    }

    // ── Memories (Hybrid FTS5 + Vector Cosine RRF) ───────────────────────────
    pub fn upsert_memory(
        &self,
        item: &MemoryItem,
        embedding: Option<&[f32]>,
    ) -> Result<(), CoreError> {
        self.with_conn_mut(|conn| {
            let emb_bytes = embedding.map(encode_embedding);
            let tx = conn
                .transaction()
                .map_err(|e| CoreError::runtime(format!("Could not start memory tx: {e}"), false))?;
            tx.execute(
                "INSERT INTO memories (id, content, kind, scope, scope_id, embedding, weight, pinned, archived, created_at_ms, last_used_at_ms)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
                 ON CONFLICT(id) DO UPDATE SET
                   content=excluded.content, kind=excluded.kind, scope=excluded.scope,
                   scope_id=excluded.scope_id, embedding=COALESCE(excluded.embedding, memories.embedding),
                   weight=excluded.weight, pinned=excluded.pinned, archived=excluded.archived,
                   last_used_at_ms=excluded.last_used_at_ms",
                params![
                    item.id, item.content, enum_to_str(&item.kind), enum_to_str(&item.scope),
                    item.scope_id, emb_bytes, item.weight, item.pinned as i32, item.archived as i32,
                    item.created_at_ms as i64, item.last_used_at_ms.map(|v| v as i64),
                ],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save memory: {e}"), false))?;
            tx.execute("DELETE FROM memories_fts WHERE id = ?1", params![item.id]).ok();
            if !item.archived {
                tx.execute(
                    "INSERT INTO memories_fts (id, content, kind) VALUES (?1, ?2, ?3)",
                    params![item.id, item.content, enum_to_str(&item.kind)],
                )
                .map_err(|e| CoreError::runtime(format!("Could not index memory: {e}"), false))?;
            }
            tx.commit()
                .map_err(|e| CoreError::runtime(format!("Could not commit memory: {e}"), false))?;
            Ok(())
        })
    }

    pub fn delete_memory(&self, id: &str) -> Result<bool, CoreError> {
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction()
                .map_err(|e| CoreError::runtime(format!("Could not start tx: {e}"), false))?;
            let n = tx
                .execute("DELETE FROM memories WHERE id = ?1", params![id])
                .map_err(|e| CoreError::runtime(format!("Could not delete memory: {e}"), false))?;
            tx.execute("DELETE FROM memories_fts WHERE id = ?1", params![id])
                .ok();
            tx.commit()
                .map_err(|e| CoreError::runtime(format!("Could not commit tx: {e}"), false))?;
            Ok(n > 0)
        })
    }

    pub fn list_memories(
        &self,
        scope_id: Option<&str>,
        query: Option<&str>,
        limit: usize,
    ) -> Result<Vec<MemoryItem>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, content, kind, scope, scope_id, weight, pinned, archived, created_at_ms, last_used_at_ms
                     FROM memories WHERE archived = 0 ORDER BY pinned DESC, weight DESC, created_at_ms DESC LIMIT ?1",
                )
                .map_err(|e| CoreError::runtime(format!("Could not list memories: {e}"), false))?;
            let all: Vec<MemoryItem> = stmt
                .query_map(params![(limit.max(1) * 4) as i64], row_to_memory)
                .map_err(|e| CoreError::runtime(format!("Could not read memories: {e}"), false))?
                .flatten()
                .collect();
            let q = query.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
            let filtered: Vec<MemoryItem> = all
                .into_iter()
                .filter(|m| scope_id.is_none_or(|sid| m.scope_id.as_deref() == Some(sid) || m.scope == MemoryScopeKind::GlobalUser))
                .filter(|m| q.as_deref().is_none_or(|needle| m.content.to_lowercase().contains(needle)))
                .take(limit)
                .collect();
            Ok(filtered)
        })
    }

    pub fn search_memories_hybrid(
        &self,
        query_text: &str,
        query_embedding: Option<&[f32]>,
        scope_id: Option<&str>,
        min_similarity: f64,
        limit: usize,
    ) -> Result<Vec<MemoryItem>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, content, kind, scope, scope_id, weight, pinned, archived, created_at_ms, last_used_at_ms, embedding
                     FROM memories WHERE archived = 0",
                )
                .map_err(|e| CoreError::runtime(format!("Could not load memories: {e}"), false))?;
            let mut items: HashMap<String, MemoryItem> = HashMap::new();
            let mut vec_scores: Vec<(String, f64)> = Vec::new();
            let rows = stmt
                .query_map([], |r| {
                    let item = row_to_memory(r)?;
                    let emb: Option<Vec<u8>> = r.get(10)?;
                    Ok((item, emb))
                })
                .map_err(|e| CoreError::runtime(format!("Could not read memories: {e}"), false))?;
            for (item, emb) in rows.flatten() {
                if let Some(sid) = scope_id {
                    if item.scope != MemoryScopeKind::GlobalUser && item.scope_id.as_deref() != Some(sid) {
                        continue;
                    }
                }
                if let (Some(qe), Some(raw_emb)) = (query_embedding, emb) {
                    let stored = decode_embedding(&raw_emb);
                    let sim = cosine_similarity(qe, &stored);
                    if sim >= min_similarity {
                        vec_scores.push((item.id.clone(), sim));
                    }
                }
                items.insert(item.id.clone(), item);
            }
            vec_scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

            // FTS5 BM25 lexical search
            let fts_terms: Vec<String> = query_text
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| w.len() >= 2)
                .map(|w| format!("\"{}\"", w.replace('"', "")))
                .collect();
            let mut fts_ranks: Vec<String> = Vec::new();
            if !fts_terms.is_empty() {
                let fts_query = fts_terms.join(" OR ");
                if let Ok(mut fts_stmt) = conn.prepare(
                    "SELECT id FROM memories_fts WHERE memories_fts MATCH ?1 ORDER BY bm25(memories_fts) LIMIT 25",
                ) {
                    if let Ok(iter) = fts_stmt.query_map(params![fts_query], |r| r.get::<_, String>(0)) {
                        for id in iter.flatten() {
                            if items.contains_key(&id) {
                                fts_ranks.push(id);
                            }
                        }
                    }
                }
            }

            let mut fused: HashMap<String, f64> = HashMap::new();
            for (rank, (id, _)) in vec_scores.iter().enumerate() {
                *fused.entry(id.clone()).or_insert(0.0) += rrf_score(rank);
            }
            for (rank, id) in fts_ranks.iter().enumerate() {
                *fused.entry(id.clone()).or_insert(0.0) += rrf_score(rank);
            }

            let mut ranked: Vec<(String, f64)> = fused
                .into_iter()
                .filter_map(|(id, score)| {
                    let item = items.get(&id)?;
                    let boost = if item.pinned { 1.5 } else { 1.0 };
                    Some((id, score * item.weight.max(0.1).sqrt() * boost))
                })
                .collect();
            ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            Ok(ranked
                .into_iter()
                .take(limit)
                .filter_map(|(id, _)| items.remove(&id))
                .collect())
        })
    }

    pub fn mark_memories_used(&self, ids: &[String]) -> Result<(), CoreError> {
        let ts = now_ms() as i64;
        self.with_conn(|conn| {
            for id in ids {
                let _ = conn.execute(
                    "UPDATE memories SET weight = MIN(weight * 1.15, 5.0), last_used_at_ms = ?1 WHERE id = ?2",
                    params![ts, id],
                );
            }
            Ok(())
        })
    }

    pub fn save_memory_backend_config(&self, cfg: &MemoryBackendConfig) -> Result<(), CoreError> {
        let raw = serde_json::to_string(cfg).unwrap_or_default();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO memory_backend_settings (id, config_json) VALUES (1, ?1)
                 ON CONFLICT(id) DO UPDATE SET config_json = excluded.config_json",
                params![raw],
            )
            .map_err(|e| {
                CoreError::runtime(format!("Could not save memory backend: {e}"), false)
            })?;
            Ok(())
        })
    }

    pub fn load_memory_backend_config(&self) -> Result<MemoryBackendConfig, CoreError> {
        self.with_conn(|conn| {
            let raw: Option<String> = conn
                .query_row(
                    "SELECT config_json FROM memory_backend_settings WHERE id = 1",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .unwrap_or(None);
            Ok(raw
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default())
        })
    }

    // ── Episodes & File Ledger ───────────────────────────────────────────────
    pub fn save_episode(
        &self,
        conversation_id: &str,
        thread_id: &str,
        summary: &str,
        up_to_message_id: Option<&str>,
    ) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO chat_episodes (id, conversation_id, thread_id, summary, up_to_message_id, created_at_ms)
                 VALUES (?1,?2,?3,?4,?5,?6)",
                params![uuid::Uuid::new_v4().to_string(), conversation_id, thread_id, summary, up_to_message_id, now_ms() as i64],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save episode: {e}"), false))?;
            Ok(())
        })
    }

    pub fn list_episodes(
        &self,
        conversation_id: &str,
        thread_id: &str,
    ) -> Result<Vec<String>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT summary FROM chat_episodes WHERE conversation_id = ?1 AND thread_id = ?2 ORDER BY created_at_ms ASC")
                .map_err(|e| CoreError::runtime(format!("Could not load episodes: {e}"), false))?;
            let rows = stmt.query_map(params![conversation_id, thread_id], |r| r.get(0)).ok();
            Ok(rows.map(|it| it.flatten().collect()).unwrap_or_default())
        })
    }

    pub fn record_file_ledger(
        &self,
        conversation_id: &str,
        path: &str,
        action: &str,
        note: &str,
    ) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO file_ledger (id, conversation_id, path, action, note, created_at_ms) VALUES (?1,?2,?3,?4,?5,?6)",
                params![uuid::Uuid::new_v4().to_string(), conversation_id, path, action, note, now_ms() as i64],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save file ledger: {e}"), false))?;
            Ok(())
        })
    }

    pub fn list_file_ledger(
        &self,
        conversation_id: &str,
    ) -> Result<Vec<(String, String, String)>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT path, action, note FROM file_ledger WHERE conversation_id = ?1 ORDER BY created_at_ms DESC LIMIT 30")
                .map_err(|e| CoreError::runtime(format!("Could not read file ledger: {e}"), false))?;
            let rows = stmt.query_map(params![conversation_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).ok();
            Ok(rows.map(|it| it.flatten().collect()).unwrap_or_default())
        })
    }

    // ── Providers ────────────────────────────────────────────────────────────
    pub fn upsert_provider(&self, p: &ProviderConfig) -> Result<(), CoreError> {
        let has_inline = p
            .api_key_inline
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty());
        let credential_ref = p
            .api_key_secret
            .as_deref()
            .map(str::trim)
            .filter(|reference| !reference.is_empty())
            .map(str::to_owned)
            .or_else(|| has_inline.then(|| format!("provider:{}", p.id)));
        let account = ProviderAccount {
            id: p.id.clone(),
            provider_id: p.kind,
            label: p.label.clone(),
            base_url: p.base_url.clone(),
            default_model_id: p.default_model.clone(),
            auth_method: if credential_ref.is_some() {
                ProviderAuthMethod::CredentialReference
            } else {
                ProviderAuthMethod::None
            },
            credential_ref,
            enabled: p.enabled,
        };
        self.upsert_provider_account(&account)
    }

    pub fn upsert_provider_account(&self, account: &ProviderAccount) -> Result<(), CoreError> {
        if account.id.trim().is_empty() {
            return Err(CoreError::validation(
                Some("id"),
                "Provider account ID cannot be empty.",
            ));
        }
        if account.label.trim().is_empty() {
            return Err(CoreError::validation(
                Some("label"),
                "Provider account label cannot be empty.",
            ));
        }
        if account.default_model_id.trim().is_empty() {
            return Err(CoreError::validation(
                Some("default_model_id"),
                "Provider account default model cannot be empty.",
            ));
        }
        let credential_ref = account
            .credential_ref
            .as_deref()
            .map(str::trim)
            .filter(|reference| !reference.is_empty())
            .map(str::to_owned);
        if account.auth_method == ProviderAuthMethod::CredentialReference
            && credential_ref.is_none()
        {
            return Err(CoreError::validation(
                Some("credential_ref"),
                "Credential-reference authentication requires a credential reference.",
            ));
        }
        let auth_method = if credential_ref.is_some() {
            ProviderAuthMethod::CredentialReference
        } else {
            account.auth_method
        };
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO provider_accounts (
                    id, provider_id, label, base_url, default_model_id, auth_method,
                    credential_ref, legacy_inline_credential, enabled
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,NULL,?8)
                 ON CONFLICT(id) DO UPDATE SET
                   provider_id=excluded.provider_id, label=excluded.label,
                   base_url=excluded.base_url, default_model_id=excluded.default_model_id,
                   auth_method=excluded.auth_method, credential_ref=excluded.credential_ref,
                   legacy_inline_credential=NULL,
                   enabled=excluded.enabled",
                params![
                    account.id,
                    enum_to_str(&account.provider_id),
                    account.label,
                    account.base_url,
                    account.default_model_id,
                    enum_to_str(&auth_method),
                    credential_ref,
                    account.enabled as i32,
                ],
            )
            .map_err(|e| {
                CoreError::runtime(format!("Could not save provider account: {e}"), false)
            })?;
            Ok(())
        })
    }

    pub fn get_provider_account(&self, id: &str) -> Result<Option<ProviderAccount>, CoreError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, provider_id, label, base_url, default_model_id, auth_method,
                        credential_ref, legacy_inline_credential, enabled
                 FROM provider_accounts WHERE id = ?1",
                params![id],
                provider_account_from_row,
            )
            .optional()
            .map_err(|error| {
                CoreError::runtime(format!("Could not read provider account: {error}"), false)
            })
        })
    }

    pub fn list_provider_accounts(&self) -> Result<Vec<ProviderAccount>, CoreError> {
        self.with_conn(|conn| {
            let mut statement = conn
                .prepare(
                    "SELECT id, provider_id, label, base_url, default_model_id, auth_method,
                            credential_ref, legacy_inline_credential, enabled
                     FROM provider_accounts ORDER BY label ASC, id ASC",
                )
                .map_err(|error| {
                    CoreError::runtime(format!("Could not list provider accounts: {error}"), false)
                })?;
            let rows = statement
                .query_map([], provider_account_from_row)
                .map_err(|error| {
                    CoreError::runtime(format!("Could not read provider accounts: {error}"), false)
                })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|error| {
                CoreError::runtime(
                    format!("Could not decode provider accounts: {error}"),
                    false,
                )
            })
        })
    }

    /// Reads legacy inline credentials only for migration into the injected SecretStore.
    pub fn legacy_provider_credentials_for_migration(
        &self,
    ) -> Result<Vec<(String, String)>, CoreError> {
        self.with_conn(|conn| {
            let mut statement = conn
                .prepare(
                    "SELECT id, credential_ref, legacy_inline_credential
                     FROM provider_accounts
                     WHERE legacy_inline_credential IS NOT NULL
                       AND trim(legacy_inline_credential) <> ''",
                )
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not inspect legacy provider credentials: {error}"),
                        false,
                    )
                })?;
            let rows = statement
                .query_map([], |row| {
                    let id: String = row.get(0)?;
                    let reference: Option<String> = row.get(1)?;
                    let value: String = row.get(2)?;
                    Ok((reference.unwrap_or_else(|| format!("provider:{id}")), value))
                })
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not read legacy provider credentials: {error}"),
                        false,
                    )
                })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|error| {
                CoreError::runtime(
                    format!("Could not decode legacy provider credentials: {error}"),
                    false,
                )
            })
        })
    }

    /// Clears legacy inline values after the host has copied them into SecretStore.
    pub fn clear_legacy_provider_credentials(&self) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE provider_accounts
                 SET credential_ref = COALESCE(NULLIF(trim(credential_ref), ''), 'provider:' || id),
                     auth_method = 'credential_reference',
                     legacy_inline_credential = NULL
                 WHERE legacy_inline_credential IS NOT NULL",
                [],
            )
            .map_err(|error| {
                CoreError::runtime(
                    format!("Could not clear legacy provider credentials: {error}"),
                    false,
                )
            })?;
            Ok(())
        })
    }

    pub fn list_providers(&self) -> Result<Vec<ProviderConfig>, CoreError> {
        Ok(self
            .list_provider_accounts()?
            .into_iter()
            .map(ProviderConfig::from)
            .collect())
    }

    pub fn delete_provider(&self, id: &str) -> Result<bool, CoreError> {
        self.with_conn(|conn| {
            Ok(conn
                .execute("DELETE FROM provider_accounts WHERE id = ?1", params![id])
                .unwrap_or(0)
                > 0)
        })
    }

    // ── MCP Servers & Grants ─────────────────────────────────────────────────
    pub fn upsert_mcp_server(&self, s: &McpServerConfig) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO mcp_servers (id, name, transport, url, command, args_json, cwd, env_keys_json, headers_json, bearer_secret_key, enabled, discovered_tools)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name, transport=excluded.transport, url=excluded.url,
                   command=excluded.command, args_json=excluded.args_json, cwd=excluded.cwd,
                   env_keys_json=excluded.env_keys_json, headers_json=excluded.headers_json,
                   bearer_secret_key=excluded.bearer_secret_key, enabled=excluded.enabled,
                   discovered_tools=excluded.discovered_tools",
                params![
                    s.id, s.name, enum_to_str(&s.transport), s.url, s.command,
                    serde_json::to_string(&s.args).unwrap_or_else(|_| "[]".into()),
                    s.cwd,
                    serde_json::to_string(&s.env_keys).unwrap_or_else(|_| "[]".into()),
                    serde_json::to_string(&s.headers).unwrap_or_else(|_| "{}".into()),
                    s.bearer_secret_key, s.enabled as i32, s.discovered_tools as i64,
                ],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save MCP server: {e}"), false))?;
            Ok(())
        })
    }

    pub fn list_mcp_servers(&self) -> Result<Vec<McpServerConfig>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT id, name, transport, url, command, args_json, cwd, env_keys_json, headers_json, bearer_secret_key, enabled, discovered_tools FROM mcp_servers ORDER BY name ASC")
                .map_err(|e| CoreError::runtime(format!("Could not list MCP servers: {e}"), false))?;
            let rows = stmt
                .query_map([], |r| {
                    let tr: String = r.get(2)?;
                    let args_s: String = r.get(5)?;
                    let env_s: String = r.get(7)?;
                    let hdr_s: String = r.get(8)?;
                    Ok(McpServerConfig {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        transport: str_to_enum(&tr),
                        url: r.get(3)?,
                        command: r.get(4)?,
                        args: serde_json::from_str(&args_s).unwrap_or_default(),
                        cwd: r.get(6)?,
                        env_keys: serde_json::from_str(&env_s).unwrap_or_default(),
                        headers: serde_json::from_str(&hdr_s).unwrap_or_default(),
                        bearer_secret_key: r.get(9)?,
                        enabled: r.get::<_, i32>(10)? != 0,
                        discovered_tools: r.get::<_, i64>(11)? as u32,
                    })
                })
                .map_err(|e| CoreError::runtime(format!("Could not read MCP servers: {e}"), false))?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn delete_mcp_server(&self, id: &str) -> Result<bool, CoreError> {
        self.with_conn(|conn| {
            Ok(conn
                .execute("DELETE FROM mcp_servers WHERE id = ?1", params![id])
                .unwrap_or(0)
                > 0)
        })
    }

    pub fn upsert_mcp_grant(&self, g: &IncomingMcpGrant) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO mcp_grants (id, client_name, token_hash, preset, allowed_agent_ids_json, allowed_workflow_ids_json, daily_call_limit, calls_used_today, revoked, created_at_ms)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
                 ON CONFLICT(id) DO UPDATE SET
                   client_name=excluded.client_name, token_hash=COALESCE(excluded.token_hash, mcp_grants.token_hash),
                   preset=excluded.preset, allowed_agent_ids_json=excluded.allowed_agent_ids_json,
                   allowed_workflow_ids_json=excluded.allowed_workflow_ids_json,
                   daily_call_limit=excluded.daily_call_limit, calls_used_today=excluded.calls_used_today,
                   revoked=excluded.revoked",
                params![
                    g.id, g.client_name, g.token_hash, enum_to_str(&g.preset),
                    serde_json::to_string(&g.allowed_agent_ids).unwrap_or_else(|_| "[]".into()),
                    serde_json::to_string(&g.allowed_workflow_ids).unwrap_or_else(|_| "[]".into()),
                    g.daily_call_limit as i64, g.calls_used_today as i64, g.revoked as i32, g.created_at_ms as i64,
                ],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save MCP grant: {e}"), false))?;
            Ok(())
        })
    }

    pub fn list_mcp_grants(&self) -> Result<Vec<IncomingMcpGrant>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT id, client_name, token_hash, preset, allowed_agent_ids_json, allowed_workflow_ids_json, daily_call_limit, calls_used_today, revoked, created_at_ms FROM mcp_grants ORDER BY created_at_ms DESC")
                .map_err(|e| CoreError::runtime(format!("Could not list MCP grants: {e}"), false))?;
            let rows = stmt
                .query_map([], |r| {
                    let p: String = r.get(3)?;
                    let agents_s: String = r.get(4)?;
                    let wfs_s: String = r.get(5)?;
                    Ok(IncomingMcpGrant {
                        id: r.get(0)?,
                        client_name: r.get(1)?,
                        token_hash: r.get(2)?,
                        preset: str_to_enum(&p),
                        allowed_agent_ids: serde_json::from_str(&agents_s).unwrap_or_default(),
                        allowed_workflow_ids: serde_json::from_str(&wfs_s).unwrap_or_default(),
                        daily_call_limit: r.get::<_, i64>(6)? as u32,
                        calls_used_today: r.get::<_, i64>(7)? as u32,
                        revoked: r.get::<_, i32>(8)? != 0,
                        created_at_ms: r.get::<_, i64>(9)? as u64,
                    })
                })
                .map_err(|e| CoreError::runtime(format!("Could not read MCP grants: {e}"), false))?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn revoke_mcp_grant(&self, id: &str) -> Result<bool, CoreError> {
        self.with_conn(|conn| {
            Ok(conn
                .execute(
                    "UPDATE mcp_grants SET revoked = 1 WHERE id = ?1",
                    params![id],
                )
                .unwrap_or(0)
                > 0)
        })
    }

    // ── Custom Tools ─────────────────────────────────────────────────────────
    pub fn upsert_custom_tool(&self, manifest: &CustomToolManifest) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            let raw = serde_json::to_string(manifest).unwrap_or_default();
            conn.execute(
                "INSERT INTO custom_tools (id, name, manifest_json, enabled, updated_at_ms)
                 VALUES (?1,?2,?3,?4,?5)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name, manifest_json=excluded.manifest_json,
                   enabled=excluded.enabled, updated_at_ms=excluded.updated_at_ms",
                params![
                    manifest.id,
                    manifest.name,
                    raw,
                    manifest.enabled as i32,
                    now_ms() as i64
                ],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save custom tool: {e}"), false))?;
            Ok(())
        })
    }

    pub fn list_custom_tools(&self) -> Result<Vec<CustomToolManifest>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT manifest_json FROM custom_tools ORDER BY name ASC")
                .map_err(|e| {
                    CoreError::runtime(format!("Could not list custom tools: {e}"), false)
                })?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0)).ok();
            Ok(rows
                .map(|it| {
                    it.flatten()
                        .filter_map(|s| serde_json::from_str(&s).ok())
                        .collect()
                })
                .unwrap_or_default())
        })
    }

    pub fn delete_custom_tool(&self, id: &str) -> Result<bool, CoreError> {
        self.with_conn(|conn| {
            Ok(conn
                .execute("DELETE FROM custom_tools WHERE id = ?1", params![id])
                .unwrap_or(0)
                > 0)
        })
    }

    // ── Skills & Plugins ─────────────────────────────────────────────────────
    pub fn upsert_skill(
        &self,
        slug: &str,
        agent_id: Option<&str>,
        source_root: &str,
        skill_md: &str,
        references: &[SkillRef],
        enabled: bool,
    ) -> Result<(), CoreError> {
        let key = format!("{}:{slug}", agent_id.unwrap_or("*"));
        let sha = hash_token(skill_md);
        let refs_json = serde_json::to_string(references).unwrap_or_else(|_| "[]".into());
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO skills (key, slug, agent_id, source_root, skill_md, references_json, sha256, enabled, updated_at_ms)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
                 ON CONFLICT(key) DO UPDATE SET
                   source_root=excluded.source_root, skill_md=excluded.skill_md,
                   references_json=excluded.references_json, sha256=excluded.sha256,
                   enabled=excluded.enabled, updated_at_ms=excluded.updated_at_ms",
                params![key, slug, agent_id, source_root, skill_md, refs_json, sha, enabled as i32, now_ms() as i64],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save skill: {e}"), false))?;
            Ok(())
        })
    }

    #[allow(clippy::type_complexity)]
    pub fn list_stored_skills(
        &self,
    ) -> Result<Vec<(String, Option<String>, String, String, Vec<SkillRef>, bool)>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT slug, agent_id, source_root, skill_md, references_json, enabled FROM skills ORDER BY slug ASC")
                .map_err(|e| CoreError::runtime(format!("Could not list skills: {e}"), false))?;
            let rows = stmt
                .query_map([], |r| {
                    let refs_s: String = r.get(4)?;
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        serde_json::from_str(&refs_s).unwrap_or_default(),
                        r.get::<_, i32>(5)? != 0,
                    ))
                })
                .map_err(|e| CoreError::runtime(format!("Could not read skills: {e}"), false))?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn toggle_skill(
        &self,
        slug: &str,
        agent_id: Option<&str>,
        enabled: bool,
    ) -> Result<(), CoreError> {
        let key = format!("{}:{slug}", agent_id.unwrap_or("*"));
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE skills SET enabled = ?1 WHERE key = ?2",
                params![enabled as i32, key],
            )
            .map_err(|e| CoreError::runtime(format!("Could not toggle skill: {e}"), false))?;
            Ok(())
        })
    }

    pub fn delete_skill(&self, slug: &str, agent_id: Option<&str>) -> Result<bool, CoreError> {
        let key = format!("{}:{slug}", agent_id.unwrap_or("*"));
        self.with_conn(|conn| {
            Ok(conn
                .execute("DELETE FROM skills WHERE key = ?1", params![key])
                .unwrap_or(0)
                > 0)
        })
    }

    pub fn upsert_installed_plugin(&self, bundle: &PluginBundleManifest) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            let raw = serde_json::to_string(bundle).unwrap_or_default();
            conn.execute(
                "INSERT INTO installed_plugins (slug, name, version, description, bundle_json, installed_at_ms)
                 VALUES (?1,?2,?3,?4,?5,?6)
                 ON CONFLICT(slug) DO UPDATE SET
                   name=excluded.name, version=excluded.version, description=excluded.description,
                   bundle_json=excluded.bundle_json, installed_at_ms=excluded.installed_at_ms",
                params![bundle.slug, bundle.name, bundle.version, bundle.description, raw, now_ms() as i64],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save plugin: {e}"), false))?;
            Ok(())
        })
    }

    pub fn list_installed_plugins(&self) -> Result<Vec<InstalledPluginView>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT slug, name, version, description, bundle_json, installed_at_ms FROM installed_plugins ORDER BY name ASC")
                .map_err(|e| CoreError::runtime(format!("Could not list plugins: {e}"), false))?;
            let rows = stmt
                .query_map([], |r| {
                    let raw: String = r.get(4)?;
                    let bundle: Option<PluginBundleManifest> = serde_json::from_str(&raw).ok();
                    Ok(InstalledPluginView {
                        slug: r.get(0)?,
                        name: r.get(1)?,
                        version: r.get(2)?,
                        description: r.get(3)?,
                        tool_count: bundle.as_ref().map(|b| b.tools.len() as u32).unwrap_or(0),
                        mcp_count: bundle.as_ref().map(|b| b.mcp_servers.len() as u32).unwrap_or(0),
                        skill_count: bundle.as_ref().map(|b| b.skills.len() as u32).unwrap_or(0),
                        installed_at_ms: r.get::<_, i64>(5)? as u64,
                    })
                })
                .map_err(|e| CoreError::runtime(format!("Could not read plugins: {e}"), false))?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn delete_installed_plugin(&self, slug: &str) -> Result<bool, CoreError> {
        self.with_conn(|conn| {
            Ok(conn
                .execute(
                    "DELETE FROM installed_plugins WHERE slug = ?1",
                    params![slug],
                )
                .unwrap_or(0)
                > 0)
        })
    }

    // ── Context Providers ────────────────────────────────────────────────────
    pub fn upsert_context_provider(&self, cp: &ContextProviderView) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO context_providers (id, name, description, enabled, priority, token_budget, config_json)
                 VALUES (?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name, description=excluded.description, enabled=excluded.enabled,
                   priority=excluded.priority, token_budget=excluded.token_budget, config_json=excluded.config_json",
                params![cp.id, cp.name, cp.description, cp.enabled as i32, cp.priority as i64, cp.token_budget as i64, cp.config.to_string()],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save context provider: {e}"), false))?;
            Ok(())
        })
    }

    pub fn list_context_providers(&self) -> Result<Vec<ContextProviderView>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT id, name, description, enabled, priority, token_budget, config_json FROM context_providers ORDER BY priority ASC")
                .map_err(|e| CoreError::runtime(format!("Could not list context providers: {e}"), false))?;
            let rows = stmt
                .query_map([], |r| {
                    let cfg_s: String = r.get(6)?;
                    Ok(ContextProviderView {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        description: r.get(2)?,
                        enabled: r.get::<_, i32>(3)? != 0,
                        priority: r.get::<_, i64>(4)? as u32,
                        token_budget: r.get::<_, i64>(5)? as u32,
                        config: serde_json::from_str(&cfg_s).unwrap_or(Value::Object(Default::default())),
                    })
                })
                .map_err(|e| CoreError::runtime(format!("Could not read context providers: {e}"), false))?;
            Ok(rows.flatten().collect())
        })
    }

    // ── Scout, Follow-ups, Routines, Workflows ───────────────────────────────
    pub fn load_scout_config(&self) -> Result<ScoutConfig, CoreError> {
        self.with_conn(|conn| {
            let raw: Option<String> = conn
                .query_row(
                    "SELECT config_json FROM scout_settings WHERE id = 1",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .unwrap_or(None);
            Ok(raw
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default())
        })
    }

    pub fn save_scout_config(&self, cfg: &ScoutConfig) -> Result<(), CoreError> {
        let raw = serde_json::to_string(cfg).unwrap_or_default();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO scout_settings (id, config_json) VALUES (1, ?1)
                 ON CONFLICT(id) DO UPDATE SET config_json = excluded.config_json",
                params![raw],
            )
            .map_err(|e| {
                CoreError::runtime(format!("Could not save scout settings: {e}"), false)
            })?;
            Ok(())
        })
    }

    pub fn upsert_follow_up(&self, item: &FollowUpItem) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO follow_ups (id, agent_id, thread_id, source_message_id, topic, title, detail, draft_reply, status, pinned, due_at_ms, snoozed_until_ms, created_at_ms, updated_at_ms)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
                 ON CONFLICT(id) DO UPDATE SET
                   title=excluded.title, detail=excluded.detail, draft_reply=excluded.draft_reply,
                   status=excluded.status, pinned=excluded.pinned, due_at_ms=excluded.due_at_ms,
                   snoozed_until_ms=excluded.snoozed_until_ms, updated_at_ms=excluded.updated_at_ms",
                params![
                    item.id, item.agent_id, item.thread_id, item.source_message_id,
                    enum_to_str(&item.topic), item.title, item.detail, item.draft_reply,
                    enum_to_str(&item.status), item.pinned as i32,
                    item.due_at_ms.map(|v| v as i64), item.snoozed_until_ms.map(|v| v as i64),
                    item.created_at_ms as i64, item.updated_at_ms as i64,
                ],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save follow-up: {e}"), false))?;
            Ok(())
        })
    }

    pub fn list_follow_ups(&self) -> Result<Vec<FollowUpItem>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT id, agent_id, thread_id, source_message_id, topic, title, detail, draft_reply, status, pinned, due_at_ms, snoozed_until_ms, created_at_ms, updated_at_ms FROM follow_ups ORDER BY updated_at_ms DESC")
                .map_err(|e| CoreError::runtime(format!("Could not list follow-ups: {e}"), false))?;
            let rows = stmt
                .query_map([], |r| {
                    let topic_s: String = r.get(4)?;
                    let status_s: String = r.get(8)?;
                    Ok(FollowUpItem {
                        id: r.get(0)?,
                        agent_id: r.get(1)?,
                        thread_id: r.get(2)?,
                        source_message_id: r.get(3)?,
                        topic: str_to_enum(&topic_s),
                        title: r.get(5)?,
                        detail: r.get(6)?,
                        draft_reply: r.get(7)?,
                        status: str_to_enum(&status_s),
                        pinned: r.get::<_, i32>(9)? != 0,
                        due_at_ms: r.get::<_, Option<i64>>(10)?.map(|v| v as u64),
                        snoozed_until_ms: r.get::<_, Option<i64>>(11)?.map(|v| v as u64),
                        created_at_ms: r.get::<_, i64>(12)? as u64,
                        updated_at_ms: r.get::<_, i64>(13)? as u64,
                    })
                })
                .map_err(|e| CoreError::runtime(format!("Could not read follow-ups: {e}"), false))?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn upsert_routine(&self, r: &RoutineSpec) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO routines (id, agent_id, name, prompt, trigger_kind, schedule, check_script, quiet_run, enabled, flow_targets_json, last_run_at_ms, last_status)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
                 ON CONFLICT(id) DO UPDATE SET
                   agent_id=excluded.agent_id, name=excluded.name, prompt=excluded.prompt,
                   trigger_kind=excluded.trigger_kind, schedule=excluded.schedule,
                   check_script=excluded.check_script, quiet_run=excluded.quiet_run,
                   enabled=excluded.enabled, flow_targets_json=excluded.flow_targets_json,
                   last_run_at_ms=excluded.last_run_at_ms, last_status=excluded.last_status",
                params![
                    r.id, r.agent_id, r.name, r.prompt, enum_to_str(&r.trigger_kind), r.schedule,
                    r.check_script, r.quiet_run as i32, r.enabled as i32,
                    serde_json::to_string(&r.flow_targets).unwrap_or_else(|_| "[]".into()),
                    r.last_run_at_ms.map(|v| v as i64), r.last_status,
                ],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save routine: {e}"), false))?;
            Ok(())
        })
    }

    pub fn list_routines(&self) -> Result<Vec<RoutineSpec>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT id, agent_id, name, prompt, trigger_kind, schedule, check_script, quiet_run, enabled, flow_targets_json, last_run_at_ms, last_status FROM routines ORDER BY name ASC")
                .map_err(|e| CoreError::runtime(format!("Could not list routines: {e}"), false))?;
            let rows = stmt
                .query_map([], |r| {
                    let tk: String = r.get(4)?;
                    let flows_s: String = r.get(9)?;
                    Ok(RoutineSpec {
                        id: r.get(0)?,
                        agent_id: r.get(1)?,
                        name: r.get(2)?,
                        prompt: r.get(3)?,
                        trigger_kind: str_to_enum(&tk),
                        schedule: r.get(5)?,
                        check_script: r.get(6)?,
                        quiet_run: r.get::<_, i32>(7)? != 0,
                        enabled: r.get::<_, i32>(8)? != 0,
                        flow_targets: serde_json::from_str(&flows_s).unwrap_or_default(),
                        last_run_at_ms: r.get::<_, Option<i64>>(10)?.map(|v| v as u64),
                        last_status: r.get(11)?,
                    })
                })
                .map_err(|e| CoreError::runtime(format!("Could not read routines: {e}"), false))?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn delete_routine(&self, id: &str) -> Result<bool, CoreError> {
        self.with_conn(|conn| {
            Ok(conn
                .execute("DELETE FROM routines WHERE id = ?1", params![id])
                .unwrap_or(0)
                > 0)
        })
    }

    pub fn record_routine_run(&self, run: &RoutineRunView) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO routine_runs (id, routine_id, status, check_triggered, summary, started_at_ms, finished_at_ms)
                 VALUES (?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(id) DO UPDATE SET status=excluded.status, check_triggered=excluded.check_triggered, summary=excluded.summary, finished_at_ms=excluded.finished_at_ms",
                params![run.id, run.routine_id, run.status, run.check_triggered as i32, run.summary, run.started_at_ms as i64, run.finished_at_ms.map(|v| v as i64)],
            )
            .map_err(|e| CoreError::runtime(format!("Could not record routine run: {e}"), false))?;
            let _ = conn.execute(
                "UPDATE routines SET last_run_at_ms = ?1, last_status = ?2 WHERE id = ?3",
                params![run.started_at_ms as i64, run.status, run.routine_id],
            );
            Ok(())
        })
    }

    pub fn list_routine_runs(&self, limit: u32) -> Result<Vec<RoutineRunView>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT id, routine_id, status, check_triggered, summary, started_at_ms, finished_at_ms FROM routine_runs ORDER BY started_at_ms DESC LIMIT ?1")
                .map_err(|e| CoreError::runtime(format!("Could not list routine runs: {e}"), false))?;
            let rows = stmt
                .query_map(params![limit as i64], |r| {
                    Ok(RoutineRunView {
                        id: r.get(0)?,
                        routine_id: r.get(1)?,
                        status: r.get(2)?,
                        check_triggered: r.get::<_, i32>(3)? != 0,
                        summary: r.get(4)?,
                        started_at_ms: r.get::<_, i64>(5)? as u64,
                        finished_at_ms: r.get::<_, Option<i64>>(6)?.map(|v| v as u64),
                    })
                })
                .ok();
            Ok(rows.map(|it| it.flatten().collect()).unwrap_or_default())
        })
    }

    pub fn save_workflow(
        &self,
        graph: &WorkflowGraph,
        expected_revision: Option<u64>,
    ) -> Result<WorkflowGraph, CoreError> {
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction()
                .map_err(|e| CoreError::runtime(format!("Could not start workflow tx: {e}"), false))?;
            let current_rev: Option<u64> = tx
                .query_row("SELECT revision FROM workflows WHERE id = ?1", params![graph.id], |r| r.get::<_, i64>(0))
                .optional()
                .unwrap_or(None)
                .map(|v| v as u64);
            if let (Some(exp), Some(cur)) = (expected_revision, current_rev) {
                if exp != cur {
                    return Err(CoreError::conflict("Workflow was modified on another device.", Some(cur)));
                }
            }
            let mut saved = graph.clone();
            saved.revision = current_rev.unwrap_or(0) + 1;
            let raw = serde_json::to_string(&saved).unwrap_or_default();
            let ts = now_ms() as i64;
            tx.execute(
                "INSERT INTO workflows (id, name, description, revision, graph_json, updated_at_ms)
                 VALUES (?1,?2,?3,?4,?5,?6)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name, description=excluded.description,
                   revision=excluded.revision, graph_json=excluded.graph_json,
                   updated_at_ms=excluded.updated_at_ms",
                params![saved.id, saved.name, saved.description, saved.revision as i64, raw, ts],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save workflow: {e}"), false))?;
            tx.execute(
                "INSERT INTO workflow_versions (workflow_id, revision, graph_json, created_at_ms) VALUES (?1,?2,?3,?4)",
                params![saved.id, saved.revision as i64, raw, ts],
            )
            .ok();
            // Keep at most 50 version snapshots per workflow
            tx.execute(
                "DELETE FROM workflow_versions WHERE workflow_id = ?1 AND id NOT IN (
                   SELECT id FROM workflow_versions WHERE workflow_id = ?1 ORDER BY id DESC LIMIT 50
                 )",
                params![saved.id],
            )
            .ok();
            plan_workflow(&tx, &saved, ts as u64)?;
            tx.commit()
                .map_err(|e| CoreError::runtime(format!("Could not commit workflow: {e}"), false))?;
            Ok(saved)
        })
    }

    pub fn list_workflows(&self) -> Result<Vec<WorkflowGraph>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT graph_json FROM workflows ORDER BY updated_at_ms DESC")
                .map_err(|e| CoreError::runtime(format!("Could not list workflows: {e}"), false))?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0)).ok();
            Ok(rows
                .map(|it| {
                    it.flatten()
                        .filter_map(|s| serde_json::from_str(&s).ok())
                        .collect()
                })
                .unwrap_or_default())
        })
    }

    pub fn delete_workflow(&self, id: &str) -> Result<bool, CoreError> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM workflow_schedules WHERE workflow_id = ?1", params![id])
                .map_err(|e| CoreError::runtime(format!("Could not remove schedule: {e}"), false))?;
            Ok(conn
                .execute("DELETE FROM workflows WHERE id = ?1", params![id])
                .unwrap_or(0)
                > 0)
        })
    }

    pub fn record_workflow_run(&self, run: &WorkflowRunView) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO workflow_runs (id, workflow_id, status, current_node, output_json, started_at_ms, finished_at_ms)
                 VALUES (?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(id) DO UPDATE SET status=excluded.status, current_node=excluded.current_node, output_json=excluded.output_json, finished_at_ms=excluded.finished_at_ms",
                params![
                    run.id, run.workflow_id, run.status, run.current_node,
                    run.output.as_ref().map(|v| v.to_string()),
                    run.started_at_ms as i64, run.finished_at_ms.map(|v| v as i64),
                ],
            )
            .map_err(|e| CoreError::runtime(format!("Could not record workflow run: {e}"), false))?;
            Ok(())
        })
    }

    pub fn list_workflow_runs(&self, limit: u32) -> Result<Vec<WorkflowRunView>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT id, workflow_id, status, current_node, output_json, started_at_ms, finished_at_ms FROM workflow_runs ORDER BY started_at_ms DESC LIMIT ?1")
                .map_err(|e| CoreError::runtime(format!("Could not list workflow runs: {e}"), false))?;
            let rows = stmt
                .query_map(params![limit as i64], |r| {
                    let out_s: Option<String> = r.get(4)?;
                    Ok(WorkflowRunView {
                        id: r.get(0)?,
                        workflow_id: r.get(1)?,
                        status: r.get(2)?,
                        current_node: r.get(3)?,
                        output: out_s.and_then(|s| serde_json::from_str(&s).ok()),
                        started_at_ms: r.get::<_, i64>(5)? as u64,
                        finished_at_ms: r.get::<_, Option<i64>>(6)?.map(|v| v as u64),
                    })
                })
                .ok();
            Ok(rows.map(|it| it.flatten().collect()).unwrap_or_default())
        })
    }

    // ── Pairing & Devices ────────────────────────────────────────────────────
    pub fn create_pairing_code(
        &self,
        code: &str,
        label: Option<&str>,
        expires_at_ms: u64,
    ) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO pairing_codes (code, label, expires_at_ms, used) VALUES (?1,?2,?3,0)",
                params![code, label, expires_at_ms as i64],
            )
            .map_err(|e| {
                CoreError::runtime(format!("Could not create pairing code: {e}"), false)
            })?;
            Ok(())
        })
    }

    pub fn consume_pairing_code(&self, code: &str, now_ms: u64) -> Result<bool, CoreError> {
        self.with_conn_mut(|conn| {
            let valid: Option<(i64, i32)> = conn
                .query_row(
                    "SELECT expires_at_ms, used FROM pairing_codes WHERE code = ?1",
                    params![code.trim()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| {
                    CoreError::runtime(format!("Could not verify pairing code: {e}"), false)
                })?;
            match valid {
                Some((exp, used)) if used == 0 && (exp as u64) >= now_ms => {
                    conn.execute(
                        "UPDATE pairing_codes SET used = 1 WHERE code = ?1",
                        params![code.trim()],
                    )
                    .map_err(|e| {
                        CoreError::runtime(format!("Could not consume pairing code: {e}"), false)
                    })?;
                    Ok(true)
                }
                _ => Ok(false),
            }
        })
    }

    pub fn insert_paired_device(
        &self,
        id: &str,
        name: &str,
        platform: &str,
        raw_token: &str,
    ) -> Result<PairedDeviceView, CoreError> {
        let ts = now_ms();
        let hash = hash_token(raw_token);
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO paired_devices (id, name, platform, token_hash, paired_at_ms, last_seen_at_ms, revoked)
                 VALUES (?1,?2,?3,?4,?5,?5,0)",
                params![id, name, platform, hash, ts as i64],
            )
            .map_err(|e| CoreError::runtime(format!("Could not save paired device: {e}"), false))?;
            Ok(PairedDeviceView {
                id: id.to_owned(),
                name: name.to_owned(),
                platform: platform.to_owned(),
                paired_at_ms: ts,
                last_seen_at_ms: ts,
                revoked: false,
            })
        })
    }

    pub fn verify_device_token(&self, raw_token: &str) -> Result<Option<String>, CoreError> {
        let hash = hash_token(raw_token);
        self.with_conn(|conn| {
            let id: Option<String> = conn
                .query_row(
                    "SELECT id FROM paired_devices WHERE token_hash = ?1 AND revoked = 0",
                    params![hash],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| CoreError::runtime(format!("Could not verify token: {e}"), false))?;
            if let Some(ref device_id) = id {
                let _ = conn.execute(
                    "UPDATE paired_devices SET last_seen_at_ms = ?1 WHERE id = ?2",
                    params![now_ms() as i64, device_id],
                );
            }
            Ok(id)
        })
    }

    pub fn list_paired_devices(&self) -> Result<Vec<PairedDeviceView>, CoreError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT id, name, platform, paired_at_ms, last_seen_at_ms, revoked FROM paired_devices ORDER BY paired_at_ms DESC")
                .map_err(|e| CoreError::runtime(format!("Could not list devices: {e}"), false))?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(PairedDeviceView {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        platform: r.get(2)?,
                        paired_at_ms: r.get::<_, i64>(3)? as u64,
                        last_seen_at_ms: r.get::<_, i64>(4)? as u64,
                        revoked: r.get::<_, i32>(5)? != 0,
                    })
                })
                .ok();
            Ok(rows.map(|it| it.flatten().collect()).unwrap_or_default())
        })
    }

    pub fn revoke_paired_device(&self, id: &str) -> Result<bool, CoreError> {
        self.with_conn(|conn| {
            Ok(conn
                .execute(
                    "UPDATE paired_devices SET revoked = 1 WHERE id = ?1",
                    params![id],
                )
                .unwrap_or(0)
                > 0)
        })
    }
}

fn str_to_enum_queue(s: &str) -> QueueItemStatus {
    match s {
        "queued" => QueueItemStatus::Queued,
        "paused" => QueueItemStatus::Paused,
        "running" => QueueItemStatus::Running,
        "completed" => QueueItemStatus::Completed,
        "cancelled" => QueueItemStatus::Cancelled,
        "failed" => QueueItemStatus::Failed,
        _ => QueueItemStatus::Queued,
    }
}

fn row_to_agent(r: &rusqlite::Row<'_>) -> rusqlite::Result<AgentProfile> {
    let runtime_s: String = r.get(8)?;
    let flavor_s: Option<String> = r.get(9)?;
    let perm_s: String = r.get(13)?;
    let tools_s: String = r.get(18)?;
    let mcps_s: String = r.get(19)?;
    Ok(AgentProfile {
        id: r.get(0)?,
        name: r.get(1)?,
        title: r.get(2)?,
        avatar_seed: r.get(3)?,
        accent_color: r.get(4)?,
        system_soul: r.get(5)?,
        base_soul_id: r.get(6)?,
        workspace_dir: r.get(7)?,
        runtime_kind: str_to_enum(&runtime_s),
        acp_flavor: flavor_s.map(|s| str_to_enum(&s)),
        acp_command: r.get(10)?,
        provider_id: r.get(11)?,
        model_id: r.get(12)?,
        permission_level: str_to_enum(&perm_s),
        pinned: r.get::<_, i32>(14)? != 0,
        hidden: r.get::<_, i32>(15)? != 0,
        uses_memory: r.get::<_, i32>(16)? != 0,
        max_tool_turns: r.get::<_, i64>(17)? as u32,
        enabled_tools: serde_json::from_str(&tools_s).unwrap_or_default(),
        enabled_mcp_servers: serde_json::from_str(&mcps_s).unwrap_or_default(),
        created_at_ms: r.get::<_, i64>(20)? as u64,
        updated_at_ms: r.get::<_, i64>(21)? as u64,
    })
}

fn row_to_memory(r: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryItem> {
    let kind_s: String = r.get(2)?;
    let scope_s: String = r.get(3)?;
    Ok(MemoryItem {
        id: r.get(0)?,
        content: r.get(1)?,
        kind: str_to_enum(&kind_s),
        scope: str_to_enum(&scope_s),
        scope_id: r.get(4)?,
        weight: r.get(5)?,
        pinned: r.get::<_, i32>(6)? != 0,
        archived: r.get::<_, i32>(7)? != 0,
        created_at_ms: r.get::<_, i64>(8)? as u64,
        last_used_at_ms: r.get::<_, Option<i64>>(9)?.map(|v| v as u64),
    })
}
