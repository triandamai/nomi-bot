use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures_util::stream;

use crate::provider::LlmProvider;
use crate::types::{
    LlmContentBlock, LlmError, LlmEventStream, LlmRequest, LlmResponse, LlmStreamEvent, StopReason,
};

#[derive(Debug, Clone)]
pub struct FakeLlmProvider {
    responses: Arc<Mutex<VecDeque<LlmResponse>>>,
    recorded_requests: Arc<Mutex<Vec<LlmRequest>>>,
    label: String,
    context_window: u32,
    chunk_size: usize,
}

impl FakeLlmProvider {
    pub fn new(responses: Vec<LlmResponse>) -> Self {
        Self {
            responses: Arc::new(Mutex::new(VecDeque::from(responses))),
            recorded_requests: Arc::new(Mutex::new(Vec::new())),
            label: "fake".to_string(),
            context_window: 128_000,
            chunk_size: 16,
        }
    }

    pub fn from_texts(texts: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let responses = texts
            .into_iter()
            .map(|t| LlmResponse {
                content: vec![LlmContentBlock::Text(t.into())],
                stop_reason: StopReason::EndTurn,
                input_tokens: 0,
                output_tokens: 0,
            })
            .collect();
        Self::new(responses)
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn with_chunk_size(mut self, chunk_size: usize) -> Self {
        self.chunk_size = chunk_size.max(1);
        self
    }

    pub fn with_context_window(mut self, context_window: u32) -> Self {
        self.context_window = context_window;
        self
    }

    pub fn requests(&self) -> Vec<LlmRequest> {
        self.recorded_requests
            .lock()
            .expect("recorded_requests lock poisoned")
            .clone()
    }
}

#[async_trait]
impl LlmProvider for FakeLlmProvider {
    async fn complete_stream(&self, request: LlmRequest) -> Result<LlmEventStream, LlmError> {
        self.recorded_requests
            .lock()
            .expect("recorded_requests lock poisoned")
            .push(request);

        let response = self
            .responses
            .lock()
            .expect("responses lock poisoned")
            .pop_front()
            .ok_or_else(|| LlmError::config("FakeLlmProvider: no scripted responses remaining"))?;

        let mut events: Vec<Result<LlmStreamEvent, LlmError>> = Vec::new();
        for block in response.content {
            match block {
                LlmContentBlock::Thinking(text) => {
                    for chunk in chunk_utf8(&text, self.chunk_size) {
                        events.push(Ok(LlmStreamEvent::ThinkingDelta(chunk)));
                    }
                }
                LlmContentBlock::Text(text) => {
                    for chunk in chunk_utf8(&text, self.chunk_size) {
                        events.push(Ok(LlmStreamEvent::TextDelta(chunk)));
                    }
                }
                LlmContentBlock::ToolUse { id, name, input } => {
                    events.push(Ok(LlmStreamEvent::ToolUseComplete { id, name, input }));
                }
                LlmContentBlock::ToolResult { .. } => {}
            }
        }

        if response.input_tokens > 0 || response.output_tokens > 0 {
            events.push(Ok(LlmStreamEvent::Usage {
                input_tokens: response.input_tokens,
                output_tokens: response.output_tokens,
            }));
        }

        events.push(Ok(LlmStreamEvent::Done {
            stop_reason: response.stop_reason,
        }));

        Ok(Box::pin(stream::iter(events)))
    }

    fn model_label(&self) -> &str {
        &self.label
    }

    fn context_window(&self) -> u32 {
        self.context_window
    }
}

fn chunk_utf8(s: &str, max_chars: usize) -> Vec<String> {
    if s.is_empty() {
        return Vec::new();
    }
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut count = 0usize;
    for ch in s.chars() {
        current.push(ch);
        count += 1;
        if count >= max_chars {
            chunks.push(std::mem::take(&mut current));
            count = 0;
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}
