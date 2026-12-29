use crate::secret_store::{interpolate_json_template, interpolate_secrets, SecretStore};
use crate::tool_plugin::{ToolContext, ToolOutcome, ToolPlugin, ToolSpec};
use async_trait::async_trait;
use nomibot_core::CustomToolManifest;
use reqwest::Method;
use serde_json::Value;
use std::sync::Arc;

pub struct HttpToolPlugin {
    manifest: CustomToolManifest,
    http: reqwest::Client,
    secrets: Arc<dyn SecretStore>,
}

impl HttpToolPlugin {
    pub fn new(manifest: CustomToolManifest, http: reqwest::Client, secrets: Arc<dyn SecretStore>) -> Self {
        Self { manifest, http, secrets }
    }
}

#[async_trait]
impl ToolPlugin for HttpToolPlugin {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.manifest.name.clone(),
            description: self.manifest.description.clone(),
            input_schema: self.manifest.input_schema.clone(),
            read_only: self.manifest.read_only,
            destructive: self.manifest.destructive,
            source: format!("custom:http:{}", self.manifest.id),
        }
    }

    async fn execute(&self, _ctx: &ToolContext, input: Value) -> ToolOutcome {
        let raw_url = self.manifest.url_template.as_deref().unwrap_or("");
        let url = interpolate_secrets(&interpolate_json_template(raw_url, &input), self.secrets.as_ref());
        let method_s = self.manifest.method.as_deref().unwrap_or("GET").to_ascii_uppercase();
        let method = Method::from_bytes(method_s.as_bytes()).unwrap_or(Method::GET);

        let mut req = self.http.request(method.clone(), &url);
        for (k, v) in &self.manifest.headers {
            let resolved = interpolate_secrets(&interpolate_json_template(v, &input), self.secrets.as_ref());
            req = req.header(k.as_str(), resolved);
        }

        if let Some(body_tpl) = &self.manifest.body_template {
            let body = interpolate_secrets(&interpolate_json_template(body_tpl, &input), self.secrets.as_ref());
            req = req.header("content-type", "application/json").body(body);
        } else if !matches!(method, Method::GET | Method::HEAD | Method::DELETE) {
            req = req.json(&input);
        }

        match req.send().await {
            Ok(resp) => {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                if !status.is_success() {
                    return ToolOutcome::err(format!("Tool '{}' request failed ({status}).", self.manifest.name));
                }
                if let Some(pointer) = self.manifest.output_pointer.as_deref().filter(|p| !p.is_empty()) {
                    if let Ok(json) = serde_json::from_str::<Value>(&body) {
                        if let Some(selected) = json.pointer(pointer) {
                            return ToolOutcome::ok(selected.to_string());
                        }
                    }
                }
                let capped = if body.len() > 20_000 {
                    format!("{}\n…(truncated)", &body[..20_000])
                } else {
                    body
                };
                ToolOutcome::ok(capped)
            }
            Err(e) => ToolOutcome::err(format!("Could not reach tool '{}': {e}", self.manifest.name)),
        }
    }
}
