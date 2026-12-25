use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

pub trait SecretStore: Send + Sync {
    fn read(&self, key: &str) -> Option<String>;
    fn write(&self, key: &str, value: &str);
    fn delete(&self, key: &str);

    /// Returns true only when values survive process restarts in protected storage.
    ///
    /// Hosts must not claim this for plaintext files or process-local memory.
    fn supports_secure_persistence(&self) -> bool {
        false
    }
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

    fn write(&self, key: &str, value: &str) {
        if let Ok(mut guard) = self.map.lock() {
            guard.insert(key.to_owned(), value.to_owned());
        }
    }

    fn delete(&self, key: &str) {
        if let Ok(mut guard) = self.map.lock() {
            guard.remove(key);
        }
    }
}

trait CredentialBackend: Send + Sync {
    fn available(&self) -> bool;
    fn read(&self, service: &str, username: &str) -> Option<String>;
    fn write(&self, service: &str, username: &str, value: &str) -> bool;
    fn delete(&self, service: &str, username: &str) -> bool;
}

struct OsKeyringBackend {
    available: bool,
}

impl OsKeyringBackend {
    fn new() -> Self {
        Self {
            available: keyring::Entry::new("nomibot", "availability-check").is_ok(),
        }
    }

    fn entry(service: &str, username: &str) -> Option<keyring::Entry> {
        keyring::Entry::new(service, username).ok()
    }
}

impl CredentialBackend for OsKeyringBackend {
    fn available(&self) -> bool {
        self.available
    }

    fn read(&self, service: &str, username: &str) -> Option<String> {
        Self::entry(service, username)?.get_password().ok()
    }

    fn write(&self, service: &str, username: &str, value: &str) -> bool {
        Self::entry(service, username).is_some_and(|entry| entry.set_password(value).is_ok())
    }

    fn delete(&self, service: &str, username: &str) -> bool {
        Self::entry(service, username).is_some_and(|entry| entry.delete_credential().is_ok())
    }
}

/// Stores credentials in the operating system's protected credential manager.
///
/// The workspace data directory scopes the keyring service; both that namespace
/// and individual keys are hashed so local paths and provider account IDs are
/// not exposed as credential-manager metadata. There is deliberately no
/// plaintext-file or SQLite fallback.
pub struct KeyringSecretStore {
    service: String,
    backend: Arc<dyn CredentialBackend>,
}

impl KeyringSecretStore {
    pub fn for_data_dir(data_dir: &Path) -> Arc<Self> {
        let resolved_data_dir = std::fs::canonicalize(data_dir).unwrap_or_else(|_| {
            if data_dir.is_absolute() {
                data_dir.to_path_buf()
            } else {
                std::env::current_dir()
                    .map(|current_dir| current_dir.join(data_dir))
                    .unwrap_or_else(|_| data_dir.to_path_buf())
            }
        });
        let namespace = resolved_data_dir.to_string_lossy().into_owned();
        Self::with_backend(&namespace, Arc::new(OsKeyringBackend::new()))
    }

    fn with_backend(namespace: &str, backend: Arc<dyn CredentialBackend>) -> Arc<Self> {
        Arc::new(Self {
            service: format!("nomibot.{}", digest(namespace)),
            backend,
        })
    }

    fn username_for_key(key: &str) -> String {
        digest(key)
    }
}

impl SecretStore for KeyringSecretStore {
    fn read(&self, key: &str) -> Option<String> {
        if !self.backend.available() {
            return None;
        }
        self.backend
            .read(&self.service, &Self::username_for_key(key))
    }

    fn write(&self, key: &str, value: &str) {
        if !self.backend.available() {
            return;
        }
        let _ = self
            .backend
            .write(&self.service, &Self::username_for_key(key), value);
    }

    fn delete(&self, key: &str) {
        if !self.backend.available() {
            return;
        }
        let _ = self
            .backend
            .delete(&self.service, &Self::username_for_key(key));
    }

    fn supports_secure_persistence(&self) -> bool {
        self.backend.available()
    }
}

fn digest(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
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
    let tls_cfg = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct FakeCredentialBackend {
        available: bool,
        values: Mutex<HashMap<(String, String), String>>,
    }

    impl CredentialBackend for FakeCredentialBackend {
        fn available(&self) -> bool {
            self.available
        }

        fn read(&self, service: &str, username: &str) -> Option<String> {
            self.values
                .lock()
                .ok()?
                .get(&(service.to_owned(), username.to_owned()))
                .cloned()
        }

        fn write(&self, service: &str, username: &str, value: &str) -> bool {
            self.values
                .lock()
                .map(|mut values| {
                    values.insert((service.to_owned(), username.to_owned()), value.to_owned());
                })
                .is_ok()
        }

        fn delete(&self, service: &str, username: &str) -> bool {
            self.values
                .lock()
                .map(|mut values| {
                    values.remove(&(service.to_owned(), username.to_owned()));
                })
                .is_ok()
        }
    }

    #[test]
    fn keyring_secret_store_namespaces_hashed_entries_and_round_trips_values() {
        let backend = Arc::new(FakeCredentialBackend {
            available: true,
            ..FakeCredentialBackend::default()
        });
        let store = KeyringSecretStore::with_backend("workspace-a", backend.clone());

        store.write("provider:openai", "private-token");
        assert_eq!(
            store.read("provider:openai").as_deref(),
            Some("private-token")
        );
        assert!(store.supports_secure_persistence());
        let entries = backend.values.lock().unwrap();
        let ((service, username), value) = entries.iter().next().unwrap();
        assert_ne!(service, "workspace-a");
        assert_ne!(username, "provider:openai");
        assert_eq!(value, "private-token");
        drop(entries);

        store.delete("provider:openai");
        assert_eq!(store.read("provider:openai"), None);
    }

    #[test]
    fn unavailable_keyring_does_not_claim_secure_persistence() {
        let backend = Arc::new(FakeCredentialBackend::default());
        let store = KeyringSecretStore::with_backend("workspace-a", backend);

        store.write("provider:openai", "private-token");

        assert!(!store.supports_secure_persistence());
        assert_eq!(store.read("provider:openai"), None);
    }
}
