use std::collections::{HashMap, VecDeque};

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

const DEFAULT_GEMINI_BASE_URL: &str = "https://generativelanguage.googleapis.com";

#[derive(Debug, Clone)]
pub struct GeminiProvider {
    client: reqwest::Client,
    base_url: String,
    api_key: String,
    model: String,
    label: String,
    context_window: u32,
}

impl GeminiProvider {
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
            DEFAULT_GEMINI_BASE_URL.to_string()
        } else {
            trimmed.to_string()
        };
        Self {
            client,
            base_url,
            api_key: api_key.into(),
            model,
            label,
            context_window: 1_000_000,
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
        let prefix = if self.base_url.ends_with("/v1beta") {
            self.base_url.clone()
        } else {
            format!("{}/v1beta", self.base_url)
        };
        format!(
            "{prefix}/models/{}:streamGenerateContent?alt=sse",
            self.model
        )
    }

    fn build_payload(&self, request: &LlmRequest) -> Value {
        let mut system_parts = Vec::new();
        if !request.system.trim().is_empty() {
            system_parts.push(json!({ "text": request.system }));
        }

        let mut tool_names: HashMap<String, String> = HashMap::new();
        for msg in &request.messages {
            for block in &msg.content {
                if let LlmContentBlock::ToolUse { id, name, .. } = block {
                    tool_names.insert(id.clone(), name.clone());
                }
            }
        }

        let mut contents = Vec::new();
        for msg in &request.messages {
            match msg.role {
                LlmRole::System => {
                    for block in &msg.content {
                        if let LlmContentBlock::Text(t) = block {
                            if !t.trim().is_empty() {
                                system_parts.push(json!({ "text": t }));
                            }
                        }
                    }
                }
                LlmRole::User | LlmRole::Assistant => {
                    let role = match msg.role {
                        LlmRole::User => "user",
                        LlmRole::Assistant => "model",
                        LlmRole::System => unreachable!(),
                    };
                    let mut parts = Vec::new();
                    for block in &msg.content {
                        match block {
                            LlmContentBlock::Text(t) => parts.push(json!({ "text": t })),
                            LlmContentBlock::Thinking(_) => {}
                            LlmContentBlock::ToolUse { name, input, .. } => {
                                parts.push(json!({
                                    "functionCall": {
                                        "name": name,
                                        "args": input,
                                    }
                                }));
                            }
                            LlmContentBlock::ToolResult {
                                tool_use_id,
                                content,
                                is_error,
                            } => {
                                let name = tool_names
                                    .get(tool_use_id)
                                    .map(String::as_str)
                                    .unwrap_or(tool_use_id.as_str());
                                parts.push(json!({
                                    "functionResponse": {
                                        "name": name,
                                        "response": {
                                            "content": content,
                                            "is_error": is_error,
                                        }
                                    }
                                }));
                            }
                        }
                    }
                    if !parts.is_empty() {
                        contents.push(json!({ "role": role, "parts": parts }));
                    }
                }
            }
        }

        let mut payload = json!({
            "contents": contents,
            "generationConfig": {
                "maxOutputTokens": request.max_tokens,
            }
        });

        if !system_parts.is_empty() {
            payload["systemInstruction"] = json!({ "parts": system_parts });
        }

        if !request.tools.is_empty() {
            let declarations: Vec<Value> = request
                .tools
                .iter()
                .map(|t| {
                    json!({
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.input_schema,
                    })
                })
                .collect();
            payload["tools"] = json!([{ "functionDeclarations": declarations }]);
        }

        payload
    }
}

struct GeminiStreamState<S> {
    bytes: S,
    decoder: SseDecoder,
    pending: VecDeque<Result<LlmStreamEvent, LlmError>>,
    stop_reason: StopReason,
    saw_tool_use: bool,
    done: bool,
}

impl<S> GeminiStreamState<S> {
    fn handle_data(&mut self, data: &str) {
        let trimmed = data.trim();
        if trimmed.is_empty() {
            return;
        }
        let value: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                self.pending.push_back(Err(LlmError::parse(format!(
                    "failed to parse Gemini SSE JSON: {e}"
                ))));
                return;
            }
        };

        if let Some(err_obj) = value.get("error") {
            let status = err_obj
                .get("code")
                .and_then(Value::as_u64)
                .map(|c| c as u16);
            let msg = err_obj
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("Gemini stream error");
            let retryable = status.is_some_and(LlmError::is_retryable_status);
            self.pending.push_back(Err(LlmError {
                message: msg.to_string(),
                status,
                retryable,
            }));
            self.done = true;
            return;
        }

        if let Some(candidate) = value
            .get("candidates")
            .and_then(Value::as_array)
            .and_then(|c| c.first())
        {
            if let Some(parts) = candidate
                .get("content")
                .and_then(|c| c.get("parts"))
                .and_then(Value::as_array)
            {
                for part in parts {
                    let is_thought = part
                        .get("thought")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    if let Some(text) = part.get("text").and_then(Value::as_str) {
                        if !text.is_empty() {
                            if is_thought {
                                self.pending
                                    .push_back(Ok(LlmStreamEvent::ThinkingDelta(text.to_string())));
                            } else {
                                self.pending
                                    .push_back(Ok(LlmStreamEvent::TextDelta(text.to_string())));
                            }
                        }
                    }
                    if let Some(fc) = part.get("functionCall") {
                        let name = fc
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let id = fc
                            .get("id")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned)
                            .unwrap_or_else(|| format!("call_{}", Uuid::new_v4()));
                        let input = fc.get("args").cloned().unwrap_or_else(|| json!({}));
                        self.saw_tool_use = true;
                        self.pending
                            .push_back(Ok(LlmStreamEvent::ToolUseComplete { id, name, input }));
                    }
                }
            }

            if let Some(reason) = candidate.get("finishReason").and_then(Value::as_str) {
                self.stop_reason = match reason {
                    "MAX_TOKENS" => StopReason::MaxTokens,
                    "STOP" => {
                        if self.saw_tool_use {
                            StopReason::ToolUse
                        } else {
                            StopReason::EndTurn
                        }
                    }
                    "SAFETY" | "RECITATION" | "OTHER" => StopReason::StopSequence,
                    _ => StopReason::EndTurn,
                };
            }
        }

        if let Some(usage) = value.get("usageMetadata").filter(|u| u.is_object()) {
            let input_tokens = usage
                .get("promptTokenCount")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let output_tokens = usage
                .get("candidatesTokenCount")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                + usage
                    .get("thoughtsTokenCount")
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
}

#[async_trait]
impl LlmProvider for GeminiProvider {
    async fn complete_stream(&self, request: LlmRequest) -> Result<LlmEventStream, LlmError> {
        let url = self.endpoint_url();
        let payload = self.build_payload(&request);
        debug!(model = %self.model, url = %url, "sending Gemini stream request");

        let response = self
            .client
            .post(&url)
            .header("x-goog-api-key", &self.api_key)
            .json(&payload)
            .send()
            .await
            .map_err(|e| LlmError::transport(format!("request failed: {e}")))?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(LlmError::from_status(status.as_u16(), &body));
        }

        let state = GeminiStreamState {
            bytes: response.bytes_stream(),
            decoder: SseDecoder::default(),
            pending: VecDeque::new(),
            stop_reason: StopReason::EndTurn,
            saw_tool_use: false,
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
                            let stop_reason = if state.saw_tool_use
                                && state.stop_reason == StopReason::EndTurn
                            {
                                StopReason::ToolUse
                            } else {
                                state.stop_reason
                            };
                            state
                                .pending
                                .push_back(Ok(LlmStreamEvent::Done { stop_reason }));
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
