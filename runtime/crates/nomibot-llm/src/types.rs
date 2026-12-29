use std::pin::Pin;

use futures_util::{Stream, StreamExt};
use nomibot_core::CoreError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmRole {
    System,
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LlmContentBlock {
    Text(String),
    Thinking(String),
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
        is_error: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmMessage {
    pub role: LlmRole,
    pub content: Vec<LlmContentBlock>,
}

impl LlmMessage {
    pub fn system_text(text: impl Into<String>) -> Self {
        Self {
            role: LlmRole::System,
            content: vec![LlmContentBlock::Text(text.into())],
        }
    }

    pub fn user_text(text: impl Into<String>) -> Self {
        Self {
            role: LlmRole::User,
            content: vec![LlmContentBlock::Text(text.into())],
        }
    }

    pub fn assistant_text(text: impl Into<String>) -> Self {
        Self {
            role: LlmRole::Assistant,
            content: vec![LlmContentBlock::Text(text.into())],
        }
    }

    pub fn tool_result(
        tool_use_id: impl Into<String>,
        content: impl Into<String>,
        is_error: bool,
    ) -> Self {
        Self {
            role: LlmRole::User,
            content: vec![LlmContentBlock::ToolResult {
                tool_use_id: tool_use_id.into(),
                content: content.into(),
                is_error,
            }],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmRequest {
    pub system: String,
    pub messages: Vec<LlmMessage>,
    pub tools: Vec<ToolDefinition>,
    pub max_tokens: u32,
    pub reasoning: bool,
}

impl Default for LlmRequest {
    fn default() -> Self {
        Self {
            system: String::new(),
            messages: Vec::new(),
            tools: Vec::new(),
            max_tokens: 4096,
            reasoning: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    #[default]
    EndTurn,
    ToolUse,
    MaxTokens,
    StopSequence,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LlmStreamEvent {
    TextDelta(String),
    ThinkingDelta(String),
    ToolUseComplete {
        id: String,
        name: String,
        input: Value,
    },
    Usage {
        input_tokens: u64,
        output_tokens: u64,
    },
    Done {
        stop_reason: StopReason,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmResponse {
    pub content: Vec<LlmContentBlock>,
    pub stop_reason: StopReason,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

impl LlmResponse {
    pub fn text(&self) -> String {
        let mut out = String::new();
        for block in &self.content {
            if let LlmContentBlock::Text(t) = block {
                out.push_str(t);
            }
        }
        out
    }

    pub fn thinking(&self) -> String {
        let mut out = String::new();
        for block in &self.content {
            if let LlmContentBlock::Thinking(t) = block {
                out.push_str(t);
            }
        }
        out
    }

    pub fn tool_uses(&self) -> Vec<(&str, &str, &Value)> {
        self.content
            .iter()
            .filter_map(|block| match block {
                LlmContentBlock::ToolUse { id, name, input } => {
                    Some((id.as_str(), name.as_str(), input))
                }
                _ => None,
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{message}")]
pub struct LlmError {
    pub message: String,
    pub status: Option<u16>,
    pub retryable: bool,
}

impl LlmError {
    pub fn is_retryable_status(status: u16) -> bool {
        status == 408 || status == 429 || (500..=599).contains(&status)
    }

    pub fn from_status(status: u16, body: &str) -> Self {
        let trimmed = body.trim();
        let snippet = truncate_chars(trimmed, 512);
        let message = if snippet.is_empty() {
            format!("LLM request failed with HTTP {status}")
        } else {
            format!("LLM request failed with HTTP {status}: {snippet}")
        };
        Self {
            message,
            status: Some(status),
            retryable: Self::is_retryable_status(status),
        }
    }

    pub fn transport(err: impl Into<String>) -> Self {
        Self {
            message: err.into(),
            status: None,
            retryable: true,
        }
    }

    pub fn parse(err: impl Into<String>) -> Self {
        Self {
            message: err.into(),
            status: None,
            retryable: false,
        }
    }

    pub fn config(err: impl Into<String>) -> Self {
        Self {
            message: err.into(),
            status: None,
            retryable: false,
        }
    }
}

impl From<LlmError> for CoreError {
    fn from(err: LlmError) -> Self {
        if err.status == Some(429) {
            CoreError::RateLimited {
                reason: err.message,
                retry_after_secs: None,
            }
        } else if err.status.is_some() {
            CoreError::Runtime {
                reason: err.message,
                retryable: err.retryable,
            }
        } else {
            CoreError::Transport {
                reason: err.message,
                retryable: err.retryable,
            }
        }
    }
}

pub type LlmEventStream = Pin<Box<dyn Stream<Item = Result<LlmStreamEvent, LlmError>> + Send>>;

pub async fn collect_stream(mut stream: LlmEventStream) -> Result<LlmResponse, LlmError> {
    let mut content: Vec<LlmContentBlock> = Vec::new();
    let mut stop_reason = StopReason::EndTurn;
    let mut input_tokens = 0u64;
    let mut output_tokens = 0u64;

    while let Some(item) = stream.next().await {
        match item? {
            LlmStreamEvent::TextDelta(delta) => {
                if delta.is_empty() {
                    continue;
                }
                if let Some(LlmContentBlock::Text(existing)) = content.last_mut() {
                    existing.push_str(&delta);
                } else {
                    content.push(LlmContentBlock::Text(delta));
                }
            }
            LlmStreamEvent::ThinkingDelta(delta) => {
                if delta.is_empty() {
                    continue;
                }
                if let Some(LlmContentBlock::Thinking(existing)) = content.last_mut() {
                    existing.push_str(&delta);
                } else {
                    content.push(LlmContentBlock::Thinking(delta));
                }
            }
            LlmStreamEvent::ToolUseComplete { id, name, input } => {
                content.push(LlmContentBlock::ToolUse { id, name, input });
            }
            LlmStreamEvent::Usage {
                input_tokens: inp,
                output_tokens: out,
            } => {
                if inp > 0 {
                    input_tokens = inp;
                }
                if out > 0 {
                    output_tokens = out;
                }
            }
            LlmStreamEvent::Done { stop_reason: sr } => {
                stop_reason = sr;
            }
        }
    }

    Ok(LlmResponse {
        content,
        stop_reason,
        input_tokens,
        output_tokens,
    })
}

fn truncate_chars(s: &str, max_chars: usize) -> &str {
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => &s[..idx],
        None => s,
    }
}
