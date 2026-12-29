use std::sync::Arc;

use nomibot_core::{ProviderConfig, ProviderKind};

use crate::anthropic::AnthropicProvider;
use crate::fake::FakeLlmProvider;
use crate::gemini::GeminiProvider;
use crate::openai::OpenAiCompatibleProvider;
use crate::provider::LlmProvider;
use crate::types::LlmError;

pub fn build_provider_from_config(
    cfg: &ProviderConfig,
    api_key: Option<String>,
) -> Result<Arc<dyn LlmProvider>, LlmError> {
    let resolved_key = api_key
        .or_else(|| cfg.api_key_inline.clone())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let base_url = cfg.base_url.trim();

    match cfg.kind {
        ProviderKind::OpenAiCompatible => {
            let url = if base_url.is_empty() {
                "https://api.openai.com/v1"
            } else {
                base_url
            };
            let provider = OpenAiCompatibleProvider::new(url, &cfg.default_model, resolved_key)?
                .with_label(&cfg.label)
                .with_context_window(128_000);
            Ok(Arc::new(provider))
        }
        ProviderKind::Ollama => {
            let url = if base_url.is_empty() {
                "http://127.0.0.1:11434/v1"
            } else {
                base_url
            };
            let provider = OpenAiCompatibleProvider::new(url, &cfg.default_model, resolved_key)?
                .with_label(&cfg.label)
                .with_context_window(32_768);
            Ok(Arc::new(provider))
        }
        ProviderKind::DeepSeek => {
            let key = resolved_key
                .ok_or_else(|| LlmError::config(format!("missing API key for '{}'", cfg.label)))?;
            let url = if base_url.is_empty() {
                "https://api.deepseek.com/v1"
            } else {
                base_url
            };
            let provider = OpenAiCompatibleProvider::new(url, &cfg.default_model, Some(key))?
                .with_label(&cfg.label)
                .with_context_window(64_000);
            Ok(Arc::new(provider))
        }
        ProviderKind::OpenRouter => {
            let key = resolved_key
                .ok_or_else(|| LlmError::config(format!("missing API key for '{}'", cfg.label)))?;
            let url = if base_url.is_empty() {
                "https://openrouter.ai/api/v1"
            } else {
                base_url
            };
            let provider = OpenAiCompatibleProvider::new(url, &cfg.default_model, Some(key))?
                .with_label(&cfg.label)
                .with_context_window(128_000);
            Ok(Arc::new(provider))
        }
        ProviderKind::Anthropic => {
            let key = resolved_key
                .ok_or_else(|| LlmError::config(format!("missing API key for '{}'", cfg.label)))?;
            let url = if base_url.is_empty() {
                "https://api.anthropic.com"
            } else {
                base_url
            };
            let provider = AnthropicProvider::new(url, &cfg.default_model, key)?
                .with_label(&cfg.label)
                .with_context_window(200_000);
            Ok(Arc::new(provider))
        }
        ProviderKind::Gemini => {
            let key = resolved_key
                .ok_or_else(|| LlmError::config(format!("missing API key for '{}'", cfg.label)))?;
            let url = if base_url.is_empty() {
                "https://generativelanguage.googleapis.com"
            } else {
                base_url
            };
            let provider = GeminiProvider::new(url, &cfg.default_model, key)?
                .with_label(&cfg.label)
                .with_context_window(1_000_000);
            Ok(Arc::new(provider))
        }
        ProviderKind::Fake => Ok(Arc::new(FakeLlmProvider::new(Vec::new()))),
    }
}
