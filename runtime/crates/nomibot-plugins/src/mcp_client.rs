use crate::secret_store::SecretStore;
use crate::tool_plugin::{ToolContext, ToolOutcome, ToolPlugin, ToolRegistry, ToolSpec};
use async_trait::async_trait;
use nomibot_core::{McpServerConfig, McpTransport};
use serde_json::{json, Value};
use std::process::Stdio;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

pub const MCP_PROTOCOL_VERSION: &str = "2025-06-18";
pub const MAX_MCP_TOOLS: usize = 100;
pub const MAX_RESULT_CHARS: usize = 20_000;

#[derive(Debug, Clone, PartialEq)]
pub struct McpToolDescriptor {
    pub name: String,
    pub description: Option<String>,
    pub input_schema: Value,
    pub read_only: bool,
    pub destructive: bool,
}

#[derive(Clone)]
pub struct McpClient {
    config: McpServerConfig,
    http: reqwest::Client,
    secrets: Arc<dyn SecretStore>,
}

impl McpClient {
    pub fn new(config: McpServerConfig, http: reqwest::Client, secrets: Arc<dyn SecretStore>) -> Self {
        Self { config, http, secrets }
    }

    pub async fn list_tools(&self) -> Result<Vec<McpToolDescriptor>, String> {
        match self.config.transport {
            McpTransport::Http => self.http_list_tools().await,
            McpTransport::Stdio => self.stdio_list_tools().await,
        }
    }

    pub async fn call_tool(&self, tool_name: &str, args: &Value) -> Result<String, String> {
        match self.config.transport {
            McpTransport::Http => self.http_call_tool(tool_name, args).await,
            McpTransport::Stdio => self.stdio_call_tool(tool_name, args).await,
        }
    }

    async fn http_post(&self, session_id: Option<&str>, body: &Value) -> Result<(Value, Option<String>), String> {
        let url = self.config.url.as_deref().ok_or("MCP server URL is missing.")?;
        let mut req = self
            .http
            .post(url)
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", MCP_PROTOCOL_VERSION)
            .json(body);
        if let Some(sid) = session_id {
            req = req.header("mcp-session-id", sid);
        }
        if let Some(secret_key) = &self.config.bearer_secret_key {
            if let Some(tok) = self.secrets.read(secret_key) {
                req = req.bearer_auth(tok);
            }
        }
        for (k, v) in &self.config.headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let resp = req.send().await.map_err(|e| format!("Could not reach MCP server '{}': {e}", self.config.name))?;
        let sid = resp.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()).map(str::to_owned);
        if !resp.status().is_success() {
            return Err(format!("MCP server '{}' refused request ({}).", self.config.name, resp.status()));
        }
        let text = resp.text().await.unwrap_or_default();
        if text.trim().is_empty() {
            return Ok((json!({}), sid));
        }
        // Handle SSE `data: {...}` responses as well as plain JSON.
        let json_str = text
            .lines()
            .find_map(|l| l.strip_prefix("data:").map(str::trim))
            .unwrap_or(text.trim());
        let parsed: Value = serde_json::from_str(json_str).map_err(|e| format!("Invalid MCP JSON: {e}"))?;
        if let Some(err) = parsed.get("error") {
            return Err(format!("MCP error: {err}"));
        }
        Ok((parsed.get("result").cloned().unwrap_or(Value::Null), sid))
    }

    async fn http_list_tools(&self) -> Result<Vec<McpToolDescriptor>, String> {
        let init_req = json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": { "name": "nomibot", "version": "0.1.0" }
            }
        });
        let (_, sid) = self.http_post(None, &init_req).await?;
        let _ = self.http_post(sid.as_deref(), &json!({"jsonrpc":"2.0","method":"notifications/initialized"})).await;
        let (result, _) = self
            .http_post(sid.as_deref(), &json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}))
            .await?;
        Ok(parse_tool_list(&result))
    }

    async fn http_call_tool(&self, tool_name: &str, args: &Value) -> Result<String, String> {
        let init_req = json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": { "name": "nomibot", "version": "0.1.0" }
            }
        });
        let (_, sid) = self.http_post(None, &init_req).await?;
        let (result, _) = self
            .http_post(
                sid.as_deref(),
                &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":tool_name,"arguments":args}}),
            )
            .await?;
        extract_call_result(&result)
    }

    async fn stdio_exchange(&self, requests: &[Value]) -> Result<Value, String> {
        let cmd = self.config.command.as_deref().ok_or("MCP stdio command is missing.")?;
        let mut command = Command::new(cmd);
        command.args(&self.config.args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        if let Some(cwd) = &self.config.cwd {
            command.current_dir(cwd);
        }
        for key in &self.config.env_keys {
            if let Some(val) = self.secrets.read(key) {
                command.env(key, val);
            }
        }
        let mut child = command.spawn().map_err(|e| format!("Failed starting MCP process '{cmd}': {e}"))?;
        let mut stdin = child.stdin.take().ok_or("Missing stdin")?;
        let stdout = child.stdout.take().ok_or("Missing stdout")?;
        let mut reader = BufReader::new(stdout).lines();

        let mut last_result = Value::Null;
        for req in requests {
            let line = format!("{}\n", serde_json::to_string(req).unwrap_or_default());
            stdin.write_all(line.as_bytes()).await.map_err(|e| format!("MCP stdin write failed: {e}"))?;
            stdin.flush().await.ok();
            if req.get("id").is_some() {
                let raw = tokio::time::timeout(std::time::Duration::from_secs(20), reader.next_line())
                    .await
                    .map_err(|_| "MCP stdio request timed out.".to_string())?
                    .map_err(|e| format!("MCP stdout read failed: {e}"))?
                    .ok_or("MCP stdio process closed unexpectedly.")?;
                let parsed: Value = serde_json::from_str(&raw).map_err(|e| format!("Invalid MCP stdio JSON: {e}"))?;
                if let Some(err) = parsed.get("error") {
                    let _ = child.kill().await;
                    return Err(format!("MCP error: {err}"));
                }
                last_result = parsed.get("result").cloned().unwrap_or(Value::Null);
            }
        }
        let _ = child.kill().await;
        Ok(last_result)
    }

    async fn stdio_list_tools(&self) -> Result<Vec<McpToolDescriptor>, String> {
        let reqs = vec![
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":MCP_PROTOCOL_VERSION,"capabilities":{},"clientInfo":{"name":"nomibot","version":"0.1.0"}}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
        ];
        let result = self.stdio_exchange(&reqs).await?;
        Ok(parse_tool_list(&result))
    }

    async fn stdio_call_tool(&self, tool_name: &str, args: &Value) -> Result<String, String> {
        let reqs = vec![
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":MCP_PROTOCOL_VERSION,"capabilities":{},"clientInfo":{"name":"nomibot","version":"0.1.0"}}}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":tool_name,"arguments":args}}),
        ];
        let result = self.stdio_exchange(&reqs).await?;
        extract_call_result(&result)
    }
}

fn parse_tool_list(result: &Value) -> Vec<McpToolDescriptor> {
    result
        .get("tools")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .take(MAX_MCP_TOOLS)
                .filter_map(|t| {
                    let name = t.get("name")?.as_str()?.to_owned();
                    let ann = t.get("annotations");
                    Some(McpToolDescriptor {
                        name,
                        description: t.get("description").and_then(Value::as_str).map(str::to_owned),
                        input_schema: t.get("inputSchema").cloned().unwrap_or_else(|| json!({"type":"object"})),
                        read_only: ann.and_then(|a| a.get("readOnlyHint")).and_then(Value::as_bool).unwrap_or(false),
                        destructive: ann.and_then(|a| a.get("destructiveHint")).and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn extract_call_result(result: &Value) -> Result<String, String> {
    let is_error = result.get("isError").and_then(Value::as_bool).unwrap_or(false);
    let text = result
        .get("content")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_else(|| result.to_string());
    let capped = if text.len() > MAX_RESULT_CHARS {
        format!("{}\n…(cut short)", &text[..MAX_RESULT_CHARS])
    } else {
        text
    };
    if is_error { Err(capped) } else { Ok(capped) }
}

pub struct McpToolAdapter {
    server_id: String,
    server_name: String,
    tool: McpToolDescriptor,
    client: McpClient,
}

impl McpToolAdapter {
    pub fn namespaced_name(&self) -> String {
        let s: String = self.server_name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        format!("mcp_{s}_{}", self.tool.name)
    }
}

#[async_trait]
impl ToolPlugin for McpToolAdapter {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.namespaced_name(),
            description: self.tool.description.clone().unwrap_or_else(|| format!("MCP tool '{}' from {}", self.tool.name, self.server_name)),
            input_schema: self.tool.input_schema.clone(),
            read_only: self.tool.read_only,
            destructive: self.tool.destructive,
            source: format!("mcp:{}", self.server_id),
        }
    }

    async fn execute(&self, _ctx: &ToolContext, input: Value) -> ToolOutcome {
        match self.client.call_tool(&self.tool.name, &input).await {
            Ok(text) => ToolOutcome::ok(text),
            Err(err) => ToolOutcome::err(err),
        }
    }
}

/// Discovers tools from an MCP server and registers them into `ToolRegistry`.
pub async fn sync_mcp_server_tools(
    registry: &ToolRegistry,
    config: McpServerConfig,
    http: reqwest::Client,
    secrets: Arc<dyn SecretStore>,
) -> Result<u32, String> {
    registry.clear_by_source(&format!("mcp:{}", config.id));
    if !config.enabled {
        return Ok(0);
    }
    let client = McpClient::new(config.clone(), http, secrets);
    let tools = client.list_tools().await?;
    let count = tools.len() as u32;
    for tool in tools {
        registry.register(Arc::new(McpToolAdapter {
            server_id: config.id.clone(),
            server_name: config.name.clone(),
            tool,
            client: client.clone(),
        }));
    }
    Ok(count)
}
