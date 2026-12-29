use std::collections::{BTreeMap, VecDeque};

use async_trait::async_trait;
use futures_util::stream;
use serde_json::{json, Value};
use tracing::debug;

use crate::provider::LlmProvider;
use crate::sse::SseDecoder;
use crate::tls::build_http_client;
use crate::types::{
    LlmContentBlock, LlmError, LlmEventStream, LlmRequest, LlmRole, LlmStreamEvent, StopReason,
};

const ANTHROPIC_VERSION: &str = "2023-06-01";
const DEFAULT_ANTHROPIC_BASE_URL: &str = "https://api.anthropic.com";

#[derive(Debug, Clone)]
pub struct AnthropicProvider {
    client: reqwest::Client,
    base_url: String,
    api_key: String,
    model: String,
    label: String,
    context_window: u32,
}

impl AnthropicProvider {
    pub fn new(
        base_url: impl Into<String>,
        model: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Result<Self, LlmError> {
        let client = build_http_client()?;
        Ok(Self::with_client(client, base_url, model, api_key))
    }

    pub fn with_client(
        client: reqwest::Client,
        base_url: impl Into<String>,
        model: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Self {
        let model = model.into();
        let label = model.clone();
        let raw_base = base_url.into();
        let trimmed = raw_base.trim().trim_end_matches('/');
        let base_url = if trimmed.is_empty() {
            DEFAULT_ANTHROPIC_BASE_URL.to_string()
        } else {
            trimmed.to_string()
        };
        Self {
            client,
            base_url,
            api_key: api_key.into(),
            model,
            label,
            context_window: 200_000,
        }
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn with_context_window(mut self, context_window: u32) -> Self {
        self.context_window = context_window;
        self
    }

    fn endpoint_url(&self) -> String {
        if self.base_url.ends_with("/v1/messages") {
            self.base_url.clone()
        } else if self.base_url.ends_with("/v1") {
            format!("{}/messages", self.base_url)
        } else {
            format!("{}/v1/messages", self.base_url)
        }
    }

    fn build_payload(&self, request: &LlmRequest) -> Value {
        let mut system_parts = Vec::new();
        if !request.system.trim().is_empty() {
            system_parts.push(request.system.clone());
        }

        let mut messages = Vec::new();
        for msg in &request.messages {
            match msg.role {
                LlmRole::System => {
                    for block in &msg.content {
                        if let LlmContentBlock::Text(t) = block {
                            if !t.trim().is_empty() {
                                system_parts.push(t.clone());
                            }
                        }
                    }
                }
                LlmRole::User | LlmRole::Assistant => {
                    let role = match msg.role {
                        LlmRole::User => "user",
                        LlmRole::Assistant => "assistant",
                        LlmRole::System => unreachable!(),
                    };
                    let content: Vec<Value> = msg
                        .content
                        .iter()
                        .map(|block| match block {
                            LlmContentBlock::Text(t) => json!({ "type": "text", "text": t }),
                            LlmContentBlock::Thinking(t) => {
                                json!({ "type": "thinking", "thinking": t })
                            }
                            LlmContentBlock::ToolUse { id, name, input } => json!({
                                "type": "tool_use",
                                "id": id,
                                "name": name,
                                "input": input,
                            }),
                            LlmContentBlock::ToolResult {
                                tool_use_id,
                                content,
                                is_error,
                            } => json!({
                                "type": "tool_result",
                                "tool_use_id": tool_use_id,
                                "content": content,
                                "is_error": is_error,
                            }),
                        })
                        .collect();
                    if !content.is_empty() {
                        messages.push(json!({ "role": role, "content": content }));
                    }
                }
            }
        }

        let mut payload = json!({
            "model": self.model,
            "max_tokens": request.max_tokens,
            "stream": true,
            "messages": messages,
        });

        if !system_parts.is_empty() {
            payload["system"] = json!(system_parts.join("\n\n"));
        }

        if request.reasoning && request.max_tokens > 1024 {
            let budget = request.max_tokens.saturating_sub(256).clamp(1024, 4096);
            payload["thinking"] = json!({
                "type": "enabled",
                "budget_tokens": budget,
            });
        }

        if !request.tools.is_empty() {
            let tools: Vec<Value> = request
                .tools
                .iter()
                .map(|t| {
                    json!({
                        "name": t.name,
                        "description": t.description,
                        "input_schema": t.input_schema,
                    })
                })
                .collect();
            payload["tools"] = Value::Array(tools);
        }

        payload
    }
}

#[derive(Debug)]
struct ActiveToolBlock {
    id: String,
    name: String,
    partial_json: String,
    fallback_input: Option<Value>,
}

struct AnthropicStreamState<S> {
    bytes: S,
    decoder: SseDecoder,
    pending: VecDeque<Result<LlmStreamEvent, LlmError>>,
    active_tools: BTreeMap<usize, ActiveToolBlock>,
    stop_reason: StopReason,
    done: bool,
}

impl<S> AnthropicStreamState<S> {
    fn emit_tool_block(&mut self, block: ActiveToolBlock) {
        let parsed = if block.partial_json.trim().is_empty() {
            Ok(block.fallback_input.unwrap_or_else(|| json!({})))
        } else {
            serde_json::from_str::<Value>(&block.partial_json).map_err(|e| {
                LlmError::parse(format!(
                    "invalid JSON input for Anthropic tool '{}': {e}",
                    block.name
                ))
            })
        };
        match parsed {
            Ok(input) => {
                self.pending.push_back(Ok(LlmStreamEvent::ToolUseComplete {
                    id: block.id,
                    name: block.name,
                    input,
                }));
            }
            Err(err) => self.pending.push_back(Err(err)),
        }
    }

    fn flush_remaining_tools(&mut self) {
        let remaining = std::mem::take(&mut self.active_tools);
        for (_, block) in remaining {
            self.emit_tool_block(block);
        }
    }

    fn handle_event(&mut self, event_name: Option<&str>, data: &str) {
        let trimmed = data.trim();
        if trimmed.is_empty() {
            return;
        }
        let value: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                self.pending.push_back(Err(LlmError::parse(format!(
                    "failed to parse Anthropic SSE JSON: {e}"
                ))));
                return;
            }
        };

        let kind = value
            .get("type")
            .and_then(Value::as_str)
            .or(event_name)
            .unwrap_or("");

        match kind {
            "message_start" => {
                if let Some(usage) = value
                    .get("message")
                    .and_then(|m| m.get("usage"))
                    .filter(|u| u.is_object())
                {
                    let input_tokens = usage
                        .get("input_tokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    let output_tokens = usage
                        .get("output_tokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    if input_tokens > 0 || output_tokens > 0 {
                        self.pending.push_back(Ok(LlmStreamEvent::Usage {
                            input_tokens,
                            output_tokens,
                        }));
                    }
                }
            }
            "content_block_start" => {
                let index = value.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let Some(block) = value.get("content_block") else {
                    return;
                };
                match block.get("type").and_then(Value::as_str) {
                    Some("tool_use") => {
                        let id = block
                            .get("id")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let name = block
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let fallback_input = block.get("input").cloned();
                        self.active_tools.insert(
                            index,
                            ActiveToolBlock {
                                id,
                                name,
                                partial_json: String::new(),
                                fallback_input,
                            },
                        );
                    }
                    Some("text") => {
                        if let Some(text) = block.get("text").and_then(Value::as_str) {
                            if !text.is_empty() {
                                self.pending
                                    .push_back(Ok(LlmStreamEvent::TextDelta(text.to_string())));
                            }
                        }
                    }
                    Some("thinking") => {
                        if let Some(thinking) = block.get("thinking").and_then(Value::as_str) {
                            if !thinking.is_empty() {
                                self.pending.push_back(Ok(LlmStreamEvent::ThinkingDelta(
                                    thinking.to_string(),
                                )));
                            }
                        }
                    }
                    _ => {}
                }
            }
            "content_block_delta" => {
                let index = value.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let Some(delta) = value.get("delta") else {
                    return;
                };
                match delta.get("type").and_then(Value::as_str) {
                    Some("text_delta") => {
                        if let Some(text) = delta.get("text").and_then(Value::as_str) {
                            if !text.is_empty() {
                                self.pending
                                    .push_back(Ok(LlmStreamEvent::TextDelta(text.to_string())));
                            }
                        }
                    }
                    Some("thinking_delta") => {
                        if let Some(thinking) = delta.get("thinking").and_then(Value::as_str) {
                            if !thinking.is_empty() {
                                self.pending.push_back(Ok(LlmStreamEvent::ThinkingDelta(
                                    thinking.to_string(),
                                )));
                            }
                        }
                    }
                    Some("input_json_delta") => {
                        if let Some(partial) = delta.get("partial_json").and_then(Value::as_str) {
                            if let Some(tool) = self.active_tools.get_mut(&index) {
                                tool.partial_json.push_str(partial);
                            }
                        }
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                let index = value.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                if let Some(block) = self.active_tools.remove(&index) {
                    self.emit_tool_block(block);
                }
            }
            "message_delta" => {
                if let Some(sr) = value
                    .get("delta")
                    .and_then(|d| d.get("stop_reason"))
                    .and_then(Value::as_str)
                {
                    self.stop_reason = match sr {
                        "tool_use" => StopReason::ToolUse,
                        "max_tokens" => StopReason::MaxTokens,
                        "stop_sequence" => StopReason::StopSequence,
                        _ => StopReason::EndTurn,
                    };
                }
                if let Some(usage) = value.get("usage").filter(|u| u.is_object()) {
                    let input_tokens = usage
                        .get("input_tokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    let output_tokens = usage
                        .get("output_tokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    if input_tokens > 0 || output_tokens > 0 {
                        self.pending.push_back(Ok(LlmStreamEvent::Usage {
                            input_tokens,
                            output_tokens,
                        }));
                    }
                }
            }
            "message_stop" => {
                self.flush_remaining_tools();
                self.pending.push_back(Ok(LlmStreamEvent::Done {
                    stop_reason: self.stop_reason,
                }));
                self.done = true;
            }
            "error" => {
                let err_obj = value.get("error");
                let err_type = err_obj
                    .and_then(|e| e.get("type"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let msg = err_obj
                    .and_then(|e| e.get("message"))
                    .and_then(Value::as_str)
                    .unwrap_or("Anthropic stream error");
                let retryable = matches!(err_type, "overloaded_error" | "rate_limit_error");
                self.pending.push_back(Err(LlmError {
                    message: msg.to_string(),
                    status: None,
                    retryable,
                }));
                self.done = true;
            }
            _ => {}
        }
    }
}

#[async_trait]
impl LlmProvider for AnthropicProvider {
    async fn complete_stream(&self, request: LlmRequest) -> Result<LlmEventStream, LlmError> {
        let url = self.endpoint_url();
        let payload = self.build_payload(&request);
        debug!(model = %self.model, url = %url, "sending Anthropic stream request");

        let response = self
            .client
            .post(&url)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .json(&payload)
            .send()
            .await
            .map_err(|e| LlmError::transport(format!("request failed: {e}")))?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(LlmError::from_status(status.as_u16(), &body));
        }

        let state = AnthropicStreamState {
            bytes: response.bytes_stream(),
            decoder: SseDecoder::default(),
            pending: VecDeque::new(),
            active_tools: BTreeMap::new(),
            stop_reason: StopReason::EndTurn,
            done: false,
        };

        let event_stream = stream::unfold(state, |mut state| async move {
            use futures_util::StreamExt;
            loop {
                if let Some(ev) = state.pending.pop_front() {
                    return Some((ev, state));
                }
                if state.done {
                    return None;
                }
                match state.bytes.next().await {
                    Some(Ok(chunk)) => {
                        for sse in state.decoder.push(&chunk) {
                            state.handle_event(sse.event.as_deref(), &sse.data);
                        }
                    }
                    Some(Err(e)) => {
                        state.done = true;
                        return Some((
                            Err(LlmError::transport(format!("stream read error: {e}"))),
                            state,
                        ));
                    }
                    None => {
                        if let Some(sse) = state.decoder.finish() {
                            state.handle_event(sse.event.as_deref(), &sse.data);
                        }
                        if !state.done {
                            state.flush_remaining_tools();
                            state.pending.push_back(Ok(LlmStreamEvent::Done {
                                stop_reason: state.stop_reason,
                            }));
                            state.done = true;
                        }
                    }
                }
            }
        });

        Ok(Box::pin(event_stream))
    }

    fn model_label(&self) -> &str {
        &self.label
    }

    fn context_window(&self) -> u32 {
        self.context_window
    }
}
