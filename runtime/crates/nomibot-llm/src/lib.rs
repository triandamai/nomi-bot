//! Streaming LLM provider implementations and local embedding utilities for NomiBot.

pub mod anthropic;
pub mod factory;
pub mod fake;
pub mod gemini;
pub mod openai;
pub mod provider;
mod sse;
pub mod tls;
pub mod types;

pub use anthropic::AnthropicProvider;
pub use factory::build_provider_from_config;
pub use fake::FakeLlmProvider;
pub use gemini::GeminiProvider;
pub use openai::OpenAiCompatibleProvider;
pub use provider::{EmbeddingProvider, LlmProvider, LocalHashEmbedding};
pub use tls::build_http_client;
pub use types::{
    collect_stream, LlmContentBlock, LlmError, LlmEventStream, LlmMessage, LlmRequest, LlmResponse,
    LlmRole, LlmStreamEvent, StopReason, ToolDefinition,
};
