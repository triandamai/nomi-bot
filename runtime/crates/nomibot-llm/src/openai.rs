use std::collections::{BTreeMap, VecDeque};

use async_trait::async_trait;
use futures_util::stream;
use serde_json::{json, Value};
use tracing::debug;
use uuid::Uuid;

use crate::provider::LlmProvider;
use crate::sse::SseDecoder;
use crate::tls::build_http_client;
use crate::types::{
    LlmContentBlock, LlmError, LlmEventStream, LlmRequest, LlmRole, LlmStreamEvent, StopReason,
};

#[derive(Debug, Clone)]
pub struct OpenAiCompatibleProvider {
    client: reqwest::Client,
    base_url: String,
    api_key: Option<String>,
    model: String,
    label: String,
    context_window: u32,
}

impl OpenAiCompatibleProvider {
    pub fn new(
        base_url: impl Into<String>,
        model: impl Into<String>,
        api_key: Option<String>,
    ) -> Result<Self, LlmError> {
        let client = build_http_client()?;
        Ok(Self::with_client(client, base_url, model, api_key))
    }

    pub fn with_client(
        client: reqwest::Client,
        base_url: impl Into<String>,
        model: impl Into<String>,
        api_key: Option<String>,
    ) -> Self {
        let model = model.into();
        let label = model.clone();
        Self {
            client,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            api_key: api_key.filter(|s| !s.trim().is_empty()),
            model,
            label,
            context_window: 128_000,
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
        if self.base_url.ends_with("/chat/completions") {
            self.base_url.clone()
        } else {
            format!("{}/chat/completions", self.base_url)
        }
    }

    fn build_payload(&self, request: &LlmRequest) -> Value {
        let mut messages = Vec::new();
        if !request.system.trim().is_empty() {
            messages.push(json!({
                "role": "system",
                "content": request.system,
            }));
        }

        for msg in &request.messages {
            match msg.role {
                LlmRole::System => {
                    let text = join_text_blocks(&msg.content);
                    if !text.is_empty() {
                        messages.push(json!({ "role": "system", "content": text }));
                    }
                }
                LlmRole::User => {
                    let mut text_parts = Vec::new();
                    for block in &msg.content {
                        match block {
                            LlmContentBlock::ToolResult {
                                tool_use_id,
                                content,
                                ..
                            } => {
                                messages.push(json!({
                                    "role": "tool",
                                    "tool_call_id": tool_use_id,
                                    "content": content,
                                }));
                            }
                            LlmContentBlock::Text(t) => text_parts.push(t.as_str()),
                            LlmContentBlock::Thinking(_) | LlmContentBlock::ToolUse { .. } => {}
                        }
                    }
                    if !text_parts.is_empty() {
                        messages.push(json!({
                            "role": "user",
                            "content": text_parts.join("\n"),
                        }));
                    }
                }
                LlmRole::Assistant => {
                    let mut text_parts = Vec::new();
                    let mut tool_calls = Vec::new();
                    for block in &msg.content {
                        match block {
                            LlmContentBlock::Text(t) => text_parts.push(t.as_str()),
                            LlmContentBlock::ToolUse { id, name, input } => {
                                tool_calls.push(json!({
                                    "id": id,
                                    "type": "function",
                                    "function": {
                                        "name": name,
                                        "arguments": serde_json::to_string(input).unwrap_or_else(|_| "{}".to_string()),
                                    },
                                }));
                            }
                            LlmContentBlock::Thinking(_) | LlmContentBlock::ToolResult { .. } => {}
                        }
                    }
                    let mut obj = serde_json::Map::new();
                    obj.insert("role".to_string(), json!("assistant"));
                    if text_parts.is_empty() && !tool_calls.is_empty() {
                        obj.insert("content".to_string(), Value::Null);
                    } else {
                        obj.insert("content".to_string(), json!(text_parts.join("")));
                    }
                    if !tool_calls.is_empty() {
                        obj.insert("tool_calls".to_string(), Value::Array(tool_calls));
                    }
                    messages.push(Value::Object(obj));
                }
            }
        }

        let mut payload = json!({
            "model": self.model,
            "messages": messages,
            "max_tokens": request.max_tokens,
            "stream": true,
            "stream_options": { "include_usage": true },
        });

        if !request.tools.is_empty() {
            let tools: Vec<Value> = request
                .tools
                .iter()
                .map(|t| {
                    json!({
                        "type": "function",
                        "function": {
                            "name": t.name,
                            "description": t.description,
                            "parameters": t.input_schema,
                        }
                    })
                })
                .collect();
            payload["tools"] = Value::Array(tools);
        }

        payload
    }
}

#[derive(Debug, Default)]
struct PendingToolCall {
    id: String,
    name: String,
    arguments: String,
}

struct OpenAiStreamState<S> {
    bytes: S,
    decoder: SseDecoder,
    pending: VecDeque<Result<LlmStreamEvent, LlmError>>,
    tool_calls: BTreeMap<usize, PendingToolCall>,
    stop_reason: StopReason,
    done: bool,
}

impl<S> OpenAiStreamState<S> {
    fn flush_tool_calls(&mut self) {
        let calls = std::mem::take(&mut self.tool_calls);
        for (_, call) in calls {
            let parsed = if call.arguments.trim().is_empty() {
                Ok(json!({}))
            } else {
                serde_json::from_str::<Value>(&call.arguments).map_err(|e| {
                    LlmError::parse(format!(
                        "invalid JSON arguments for tool '{}': {e}",
                        call.name
                    ))
                })
            };
            match parsed {
                Ok(input) => {
                    let id = if call.id.is_empty() {
                        format!("call_{}", Uuid::new_v4())
                    } else {
                        call.id
                    };
                    self.pending.push_back(Ok(LlmStreamEvent::ToolUseComplete {
                        id,
                        name: call.name,
                        input,
                    }));
                }
                Err(err) => self.pending.push_back(Err(err)),
            }
        }
    }

    fn handle_data(&mut self, data: &str) {
        let trimmed = data.trim();
        if trimmed.is_empty() {
            return;
        }
        if trimmed == "[DONE]" {
            self.flush_tool_calls();
            self.pending.push_back(Ok(LlmStreamEvent::Done {
                stop_reason: self.stop_reason,
            }));
            self.done = true;
            return;
        }

        let value: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                self.pending.push_back(Err(LlmError::parse(format!(
                    "failed to parse OpenAI SSE JSON: {e}"
                ))));
                return;
            }
        };

        if let Some(err_obj) = value.get("error") {
            let msg = err_obj
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("provider returned stream error");
            self.pending.push_back(Err(LlmError {
                message: msg.to_string(),
                status: None,
                retryable: false,
            }));
            self.done = true;
            return;
        }

        if let Some(usage) = value.get("usage").filter(|u| u.is_object()) {
            let input_tokens = usage
                .get("prompt_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let output_tokens = usage
                .get("completion_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            if input_tokens > 0 || output_tokens > 0 {
                self.pending.push_back(Ok(LlmStreamEvent::Usage {
                    input_tokens,
                    output_tokens,
                }));
            }
        }

        let Some(choice) = value
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|c| c.first())
        else {
            return;
        };

        if let Some(delta) = choice.get("delta") {
            let reasoning = delta
                .get("reasoning_content")
                .or_else(|| delta.get("reasoning"))
                .and_then(Value::as_str);
            if let Some(r) = reasoning {
                if !r.is_empty() {
                    self.pending
                        .push_back(Ok(LlmStreamEvent::ThinkingDelta(r.to_string())));
                }
            }

            if let Some(content) = delta.get("content").and_then(Value::as_str) {
                if !content.is_empty() {
                    self.pending
                        .push_back(Ok(LlmStreamEvent::TextDelta(content.to_string())));
                }
            }

            if let Some(calls) = delta.get("tool_calls").and_then(Value::as_array) {
                for (pos, tc) in calls.iter().enumerate() {
                    let index = tc
                        .get("index")
                        .and_then(Value::as_u64)
                        .map(|i| i as usize)
                        .unwrap_or(pos);
                    let entry = self.tool_calls.entry(index).or_default();
                    if let Some(id) = tc.get("id").and_then(Value::as_str) {
                        if !id.is_empty() {
                            entry.id = id.to_string();
                        }
                    }
                    if let Some(func) = tc.get("function") {
                        if let Some(name) = func.get("name").and_then(Value::as_str) {
                            if !name.is_empty() {
                                entry.name.push_str(name);
                            }
                        }
                        if let Some(args) = func.get("arguments").and_then(Value::as_str) {
                            entry.arguments.push_str(args);
                        }
                    }
                }
            }
        }

        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            self.stop_reason = match reason {
                "tool_calls" | "function_call" => StopReason::ToolUse,
                "length" => StopReason::MaxTokens,
                "content_filter" => StopReason::StopSequence,
                _ => StopReason::EndTurn,
            };
        }
    }
}

#[async_trait]
impl LlmProvider for OpenAiCompatibleProvider {
    async fn complete_stream(&self, request: LlmRequest) -> Result<LlmEventStream, LlmError> {
        let url = self.endpoint_url();
        let payload = self.build_payload(&request);
        debug!(model = %self.model, url = %url, "sending OpenAI-compatible stream request");

        let mut req = self.client.post(&url).json(&payload);
        if let Some(ref key) = self.api_key {
            req = req.bearer_auth(key);
        }

        let response = req
            .send()
            .await
            .map_err(|e| LlmError::transport(format!("request failed: {e}")))?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(LlmError::from_status(status.as_u16(), &body));
        }

        let state = OpenAiStreamState {
            bytes: response.bytes_stream(),
            decoder: SseDecoder::default(),
            pending: VecDeque::new(),
            tool_calls: BTreeMap::new(),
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
                            state.handle_data(&sse.data);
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
                            state.handle_data(&sse.data);
                        }
                        if !state.done {
                            state.flush_tool_calls();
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

fn join_text_blocks(blocks: &[LlmContentBlock]) -> String {
    let mut out = String::new();
    for block in blocks {
        if let LlmContentBlock::Text(t) = block {
            out.push_str(t);
        }
    }
    out
}
