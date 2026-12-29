use nomibot_core::{AcpFlavor, ProviderKind};
use serde_json::Value;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

use crate::runtime::resolve_binary_path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredModel {
    pub id: String,
    pub label: String,
}

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                let _ = chars.next();
                for ch in chars.by_ref() {
                    if ch.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

pub fn parse_cli_models_output(raw: &str) -> Vec<DiscoveredModel> {
    let mut models = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for raw_line in raw.lines() {
        // Spinner output uses '\r' to overwrite progress before the real line.
        let segment = raw_line.rsplit('\r').next().unwrap_or(raw_line);
        let cleaned = strip_ansi(segment);
        let line = cleaned.trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_lowercase();
        if lower.starts_with("fetching ")
            || lower.starts_with("loading ")
            || lower.starts_with("available models")
            || lower.starts_with("model ")
            || lower.starts_with("id ")
            || lower.starts_with("usage:")
            || lower.starts_with("error:")
            || line.chars().all(|c| c == '-' || c == '=' || c == '─')
        {
            continue;
        }

        // Two-column table (`id    Display Name`) or single token (`provider/model`).
        let mut parts = line.splitn(2, |c: char| c.is_whitespace());
        let id = parts.next().unwrap_or("").trim();
        if id.is_empty() || id.starts_with('-') {
            continue;
        }
        // Filter out spinner glyphs or prose sentences.
        if !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '@'))
        {
            continue;
        }
        let rest = parts.next().unwrap_or("").trim();
        let label = if rest.is_empty() {
            id.to_owned()
        } else {
            rest.to_owned()
        };
        if seen.insert(id.to_owned()) {
            models.push(DiscoveredModel {
                id: id.to_owned(),
                label,
            });
        }
    }

    models
}

pub fn parse_openai_models_json(body: &str) -> Result<Vec<DiscoveredModel>, String> {
    let val: Value =
        serde_json::from_str(body).map_err(|e| format!("Invalid OpenAI models response: {e}"))?;
    let arr = val
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| "Response did not include a models list.".to_owned())?;
    let mut out: Vec<DiscoveredModel> = arr
        .iter()
        .filter_map(|item| {
            let id = item.get("id").and_then(Value::as_str)?.trim();
            if id.is_empty() {
                return None;
            }
            let label = item
                .get("display_name")
                .or_else(|| item.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(id);
            Some(DiscoveredModel {
                id: id.to_owned(),
                label: label.to_owned(),
            })
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

pub fn parse_anthropic_models_json(body: &str) -> Result<Vec<DiscoveredModel>, String> {
    parse_openai_models_json(body)
}

pub fn parse_gemini_models_json(body: &str) -> Result<Vec<DiscoveredModel>, String> {
    let val: Value =
        serde_json::from_str(body).map_err(|e| format!("Invalid Gemini models response: {e}"))?;
    let arr = val
        .get("models")
        .and_then(Value::as_array)
        .ok_or_else(|| "Gemini response did not include a models list.".to_owned())?;
    let out: Vec<DiscoveredModel> = arr
        .iter()
        .filter_map(|item| {
            let raw_name = item.get("name").and_then(Value::as_str)?.trim();
            let id = raw_name.strip_prefix("models/").unwrap_or(raw_name);
            if id.is_empty() {
                return None;
            }
            let label = item
                .get("displayName")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(id);
            Some(DiscoveredModel {
                id: id.to_owned(),
                label: label.to_owned(),
            })
        })
        .collect();
    Ok(out)
}

pub fn parse_ollama_tags_json(body: &str) -> Result<Vec<DiscoveredModel>, String> {
    let val: Value =
        serde_json::from_str(body).map_err(|e| format!("Invalid Ollama tags response: {e}"))?;
    let arr = val
        .get("models")
        .and_then(Value::as_array)
        .ok_or_else(|| "Ollama response did not include a models list.".to_owned())?;
    let out: Vec<DiscoveredModel> = arr
        .iter()
        .filter_map(|item| {
            let name = item
                .get("name")
                .or_else(|| item.get("model"))
                .and_then(Value::as_str)?
                .trim();
            if name.is_empty() {
                return None;
            }
            Some(DiscoveredModel {
                id: name.to_owned(),
                label: name.to_owned(),
            })
        })
        .collect();
    Ok(out)
}

async fn run_cli_list_models(bin: &str, args: &[&str]) -> Result<Vec<DiscoveredModel>, String> {
    let Some(resolved) = resolve_binary_path(bin) else {
        return Err(format!("`{bin}` CLI is not installed on PATH."));
    };
    let fut = Command::new(&resolved)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output();
    let output = tokio::time::timeout(Duration::from_secs(12), fut)
        .await
        .map_err(|_| format!("Timed out waiting for `{bin}` to list models."))?
        .map_err(|e| format!("Could not run `{bin}`: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed = parse_cli_models_output(&stdout);
    if !parsed.is_empty() {
        return Ok(parsed);
    }
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr.lines().next().unwrap_or("command failed").trim();
        return Err(format!("`{bin}` could not list models: {msg}"));
    }
    Err(format!("`{bin}` returned no models."))
}

fn read_json_string_key(path: &std::path::Path, keys: &[&str]) -> Option<String> {
    let raw = std::fs::read_to_string(path).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    for key in keys {
        if let Some(s) = val.get(*key).and_then(Value::as_str) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t.to_owned());
            }
        }
    }
    None
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn env_or_none(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn build_gemini_models_request(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
) -> reqwest::RequestBuilder {
    client
        .get(format!("{}/models", base_url.trim_end_matches('/')))
        .header("x-goog-api-key", api_key)
}

pub async fn fetch_api_models(
    kind: ProviderKind,
    base_url: &str,
    api_key: Option<&str>,
) -> Result<Vec<DiscoveredModel>, String> {
    let client = nomibot_llm::build_http_client().map_err(|e| e.to_string())?;
    let trimmed_base = base_url.trim_end_matches('/');

    match kind {
        ProviderKind::Ollama => {
            let root = trimmed_base.strip_suffix("/v1").unwrap_or(trimmed_base);
            let url = format!("{root}/api/tags");
            let resp = client
                .get(&url)
                .timeout(Duration::from_secs(8))
                .send()
                .await
                .map_err(|_| format!("Could not reach Ollama at {root}. Is Ollama running?"))?;
            if !resp.status().is_success() {
                return Err(format!("Ollama returned HTTP {}", resp.status()));
            }
            let body = resp.text().await.map_err(|e| e.to_string())?;
            let models = parse_ollama_tags_json(&body)?;
            if models.is_empty() {
                return Err(
                    "No local Ollama models found. Pull one with `ollama pull <model>`.".into(),
                );
            }
            Ok(models)
        }
        ProviderKind::Anthropic => {
            let key = api_key
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .or_else(|| env_or_none("ANTHROPIC_API_KEY"))
                .ok_or_else(|| {
                    "Add your Anthropic API key in Plugins → Providers (or set ANTHROPIC_API_KEY) to load live models.".to_owned()
                })?;
            let url = format!("{trimmed_base}/models");
            let resp = client
                .get(&url)
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .timeout(Duration::from_secs(10))
                .send()
                .await
                .map_err(|e| format!("Could not reach Anthropic models API: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!(
                    "Anthropic models API returned HTTP {}",
                    resp.status()
                ));
            }
            let body = resp.text().await.map_err(|e| e.to_string())?;
            parse_anthropic_models_json(&body)
        }
        ProviderKind::Gemini => {
            let key = api_key
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .or_else(|| env_or_none("GEMINI_API_KEY"))
                .ok_or_else(|| {
                    "Add your Gemini API key in Plugins → Providers (or set GEMINI_API_KEY) to load live models.".to_owned()
                })?;
            let resp = build_gemini_models_request(&client, trimmed_base, &key)
                .timeout(Duration::from_secs(10))
                .send()
                .await
                .map_err(|e| format!("Could not reach Gemini models API: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Gemini models API returned HTTP {}", resp.status()));
            }
            let body = resp.text().await.map_err(|e| e.to_string())?;
            parse_gemini_models_json(&body)
        }
        ProviderKind::DeepSeek => {
            let key = api_key
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .or_else(|| env_or_none("DEEPSEEK_API_KEY"))
                .ok_or_else(|| {
                    "Add your DeepSeek API key in Plugins → Providers (or set DEEPSEEK_API_KEY) to load live models.".to_owned()
                })?;
            let url = format!("{trimmed_base}/models");
            let resp = client
                .get(&url)
                .bearer_auth(key)
                .timeout(Duration::from_secs(10))
                .send()
                .await
                .map_err(|e| format!("Could not reach DeepSeek models API: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!(
                    "DeepSeek models API returned HTTP {}",
                    resp.status()
                ));
            }
            let body = resp.text().await.map_err(|e| e.to_string())?;
            parse_openai_models_json(&body)
        }
        _ => {
            let key = api_key
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .or_else(|| env_or_none("OPENAI_API_KEY"))
                .ok_or_else(|| {
                    "Add your API key in Plugins → Providers (or set OPENAI_API_KEY) to load live models.".to_owned()
                })?;
            let url = format!("{trimmed_base}/models");
            let resp = client
                .get(&url)
                .bearer_auth(key)
                .timeout(Duration::from_secs(10))
                .send()
                .await
                .map_err(|e| format!("Could not reach models API: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Models API returned HTTP {}", resp.status()));
            }
            let body = resp.text().await.map_err(|e| e.to_string())?;
            parse_openai_models_json(&body)
        }
    }
}

pub async fn fetch_cli_models(flavor: AcpFlavor) -> Result<Vec<DiscoveredModel>, String> {
    match flavor {
        AcpFlavor::Antigravity => run_cli_list_models("agy", &["models"]).await,
        AcpFlavor::OpenCode => run_cli_list_models("opencode", &["models"]).await,
        AcpFlavor::Pi => run_cli_list_models("pi", &["--list-models"]).await,
        AcpFlavor::Muse => run_cli_list_models("muse", &["models"]).await,
        AcpFlavor::Codex => {
            let key = env_or_none("OPENAI_API_KEY").or_else(|| {
                home_dir().and_then(|h| {
                    read_json_string_key(
                        &h.join(".codex/auth.json"),
                        &["OPENAI_API_KEY", "api_key"],
                    )
                })
            });
            if let Some(k) = key {
                return fetch_api_models(
                    ProviderKind::OpenAiCompatible,
                    "https://api.openai.com/v1",
                    Some(&k),
                )
                .await;
            }
            run_cli_list_models("codex", &["models"]).await
        }
        AcpFlavor::Grok => {
            let key = env_or_none("XAI_API_KEY").or_else(|| {
                home_dir().and_then(|h| {
                    read_json_string_key(&h.join(".grok/auth.json"), &["api_key", "XAI_API_KEY"])
                        .or_else(|| {
                            read_json_string_key(
                                &h.join(".config/grok/auth.json"),
                                &["api_key", "XAI_API_KEY"],
                            )
                        })
                })
            });
            if let Some(k) = key {
                return fetch_api_models(
                    ProviderKind::OpenAiCompatible,
                    "https://api.x.ai/v1",
                    Some(&k),
                )
                .await;
            }
            run_cli_list_models("grok", &["models"]).await
        }
        AcpFlavor::ClaudeCode => {
            if let Some(k) = env_or_none("ANTHROPIC_API_KEY") {
                return fetch_api_models(
                    ProviderKind::Anthropic,
                    "https://api.anthropic.com/v1",
                    Some(&k),
                )
                .await;
            }
            if let Some(h) = home_dir() {
                if let Some(configured) =
                    read_json_string_key(&h.join(".claude/settings.json"), &["model"])
                {
                    return Ok(vec![DiscoveredModel {
                        id: configured.clone(),
                        label: format!("{configured} (from ~/.claude/settings.json)"),
                    }]);
                }
            }
            Err("Set ANTHROPIC_API_KEY to fetch live Claude models from Anthropic, or configure a default model in ~/.claude/settings.json.".into())
        }
        AcpFlavor::GeminiCli => {
            if let Some(k) = env_or_none("GEMINI_API_KEY") {
                return fetch_api_models(
                    ProviderKind::Gemini,
                    "https://generativelanguage.googleapis.com/v1beta",
                    Some(&k),
                )
                .await;
            }
            run_cli_list_models("gemini", &["models"]).await
        }
        _ => Err("Live model discovery is not supported for this generic runtime.".into()),
    }
}

#[cfg(test)]
mod request_tests {
    use super::*;

    #[test]
    fn gemini_model_discovery_keeps_api_keys_out_of_urls() {
        let client = nomibot_llm::build_http_client().unwrap();
        let request = build_gemini_models_request(
            &client,
            "http://127.0.0.1:9000/v1beta",
            "fixture-secret",
        )
        .build()
        .unwrap();

        assert_eq!(request.url().as_str(), "http://127.0.0.1:9000/v1beta/models");
        assert!(request.url().query().is_none());
        assert_eq!(
            request
                .headers()
                .get("x-goog-api-key")
                .and_then(|value| value.to_str().ok()),
            Some("fixture-secret")
        );
    }
}
