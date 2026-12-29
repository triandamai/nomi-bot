use nomibot_core::{IncomingMcpGrant, McpGrantPreset};
use nomibot_storage::{hash_token, Storage};
use serde_json::{json, Value};

/// Incoming MCP server handler exposing NomiBot agents & memory under strict scoped grants.
/// Never exposes shell commands, raw SQL, or stored credentials.
pub struct IncomingMcpServer {
    storage: Storage,
}

impl IncomingMcpServer {
    pub fn new(storage: Storage) -> Self {
        Self { storage }
    }

    pub fn authenticate_grant(&self, bearer_token: &str) -> Option<IncomingMcpGrant> {
        let hash = hash_token(bearer_token);
        let grants = self.storage.list_mcp_grants().ok()?;
        grants
            .into_iter()
            .find(|g| !g.revoked && g.token_hash.as_deref() == Some(hash.as_str()) && g.calls_used_today < g.daily_call_limit)
    }

    pub fn handle_json_rpc(&self, grant: &IncomingMcpGrant, req: &Value) -> Value {
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2025-06-18",
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "nomibot", "version": "0.1.0" }
                }
            }),
            "tools/list" => {
                let mut tools = vec![json!({
                    "name": "list_agents",
                    "description": "List agents granted to this client.",
                    "inputSchema": { "type": "object", "properties": {} },
                    "annotations": { "readOnlyHint": true }
                })];
                if matches!(grant.preset, McpGrantPreset::RequestWork | McpGrantPreset::ManageSelected) {
                    tools.push(json!({
                        "name": "send_agent_message",
                        "description": "Queue a message for a permitted agent.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "agent_id": { "type": "string" },
                                "text": { "type": "string" }
                            },
                            "required": ["agent_id", "text"]
                        }
                    }));
                }
                if grant.preset == McpGrantPreset::ManageSelected {
                    tools.push(json!({
                        "name": "search_memories",
                        "description": "Search memories scoped to permitted agents.",
                        "inputSchema": {
                            "type": "object",
                            "properties": { "query": { "type": "string" } },
                            "required": ["query"]
                        },
                        "annotations": { "readOnlyHint": true }
                    }));
                }
                json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": tools } })
            }
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                let res = self.execute_tool(grant, name, &args);
                let mut updated = grant.clone();
                updated.calls_used_today += 1;
                let _ = self.storage.upsert_mcp_grant(&updated);
                match res {
                    Ok(text) => json!({
                        "jsonrpc": "2.0", "id": id,
                        "result": { "content": [{ "type": "text", "text": text }] }
                    }),
                    Err(err) => json!({
                        "jsonrpc": "2.0", "id": id,
                        "result": { "isError": true, "content": [{ "type": "text", "text": err }] }
                    }),
                }
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method '{method}' not supported.") }
            }),
        }
    }

    fn execute_tool(&self, grant: &IncomingMcpGrant, name: &str, args: &Value) -> Result<String, String> {
        let is_allowed_agent = |agent_id: &str| {
            grant.allowed_agent_ids.is_empty() || grant.allowed_agent_ids.iter().any(|a| a == agent_id)
        };
        match name {
            "list_agents" => {
                let agents = self.storage.list_agents().map_err(|e| e.user_message().to_owned())?;
                let filtered: Vec<Value> = agents
                    .into_iter()
                    .filter(|a| is_allowed_agent(&a.id))
                    .map(|a| json!({ "id": a.id, "name": a.name, "title": a.title }))
                    .collect();
                Ok(serde_json::to_string_pretty(&filtered).unwrap_or_else(|_| "[]".into()))
            }
            "send_agent_message" => {
                if !matches!(grant.preset, McpGrantPreset::RequestWork | McpGrantPreset::ManageSelected) {
                    return Err("This grant does not allow sending messages.".into());
                }
                let agent_id = args.get("agent_id").and_then(Value::as_str).unwrap_or("");
                let text = args.get("text").and_then(Value::as_str).unwrap_or("");
                if !is_allowed_agent(agent_id) {
                    return Err("Agent is not included in this grant.".into());
                }
                let thread_id = self.storage.ensure_main_thread(agent_id).map_err(|e| e.user_message().to_owned())?;
                let payload = json!({ "text": text, "sender": format!("mcp:{}", grant.client_name) }).to_string();
                let item = self
                    .storage
                    .enqueue_item(agent_id, agent_id, &thread_id, &format!("mcp:{}", grant.client_name), text, &payload)
                    .map_err(|e| e.user_message().to_owned())?;
                Ok(format!("Queued message {} for agent {agent_id}.", item.id))
            }
            "search_memories" => {
                if grant.preset != McpGrantPreset::ManageSelected {
                    return Err("This grant does not allow reading memories.".into());
                }
                let q = args.get("query").and_then(Value::as_str).unwrap_or("");
                let hits = self.storage.search_memories_hybrid(q, None, None, 0.1, 8).map_err(|e| e.user_message().to_owned())?;
                let out: Vec<String> = hits.into_iter().map(|m| m.content).collect();
                Ok(out.join("\n"))
            }
            _ => Err(format!("Tool '{name}' is not available under this grant.")),
        }
    }
}
