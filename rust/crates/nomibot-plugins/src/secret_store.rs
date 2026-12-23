use nomibot_core::CoreError;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

pub trait SecretStore: Send + Sync {
    fn read(&self, key: &str) -> Option<String>;
    fn write(&self, key: &str, value: &str) -> Result<(), CoreError>;
    fn delete(&self, key: &str) -> Result<(), CoreError>;
}

#[derive(Default)]
pub struct InMemorySecretStore {
    map: Mutex<HashMap<String, String>>,
}

impl InMemorySecretStore {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
}

impl SecretStore for InMemorySecretStore {
    fn read(&self, key: &str) -> Option<String> {
        self.map.lock().ok()?.get(key).cloned()
    }

    fn write(&self, key: &str, value: &str) -> Result<(), CoreError> {
        if let Ok(mut guard) = self.map.lock() {
            guard.insert(key.to_owned(), value.to_owned());
        }
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<(), CoreError> {
        if let Ok(mut guard) = self.map.lock() {
            guard.remove(key);
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
pub fn default_secret_store(data_dir: &Path) -> Arc<dyn SecretStore> {
    Arc::new(crate::keychain_store::KeychainSecretStore::for_data_dir(data_dir))
}

#[cfg(not(target_os = "macos"))]
pub fn default_secret_store(_data_dir: &Path) -> Arc<dyn SecretStore> {
    InMemorySecretStore::new()
}

/// Replaces `${secret:KEY}` placeholders with values from `SecretStore`.
pub fn interpolate_secrets(input: &str, secrets: &dyn SecretStore) -> String {
    let mut out = input.to_owned();
    let mut search_from = 0;
    while let Some(rel) = out[search_from..].find("${secret:") {
        let start = search_from + rel;
        let rest = &out[start + "${secret:".len()..];
        let Some(end_rel) = rest.find('}') else { break };
        let key = &rest[..end_rel];
        let end = start + "${secret:".len() + end_rel + 1;
        if let Some(val) = secrets.read(key) {
            out.replace_range(start..end, &val);
            search_from = start + val.len();
        } else {
            search_from = end;
        }
    }
    out
}

/// Replaces `{field}` placeholders from a JSON object (used by declarative HTTP tool manifests).
pub fn interpolate_json_template(template: &str, args: &serde_json::Value) -> String {
    let mut out = template.to_owned();
    if let Some(obj) = args.as_object() {
        for (k, v) in obj {
            let needle = format!("{{{k}}}");
            let replacement = match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            out = out.replace(&needle, &replacement);
        }
    }
    out
}

#[allow(deprecated)]
pub fn build_plugin_http_client(timeout_secs: u64) -> reqwest::Client {
    let mut root_store = rustls::RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let tls_cfg = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .expect("safe TLS versions")
        .with_root_certificates(root_store)
        .with_no_client_auth();

    reqwest::Client::builder()
        .use_preconfigured_tls(tls_cfg)
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("failed to build plugin HTTP client")
}
