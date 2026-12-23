use nomibot_core::{
    Command, CommandEnvelope, ConnectionState, CoreError, LiveFilter, SnapshotQuery,
    CURRENT_COMMAND_SCHEMA_VERSION,
};
use nomibot_remote_client::{
    EventSubscription, LiveSubscription, PairedHostInfo, RemoteClient, SecretStore,
};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Handle;
use tokio::sync::{oneshot, Mutex};

uniffi::setup_scaffolding!();

const BATCH_MAX_ITEMS: usize = 64;
const BATCH_TIMEOUT: Duration = Duration::from_millis(250);

#[uniffi::export(callback_interface)]
pub trait PlatformSecretStore: Send + Sync {
    fn read_secret(&self, key: String) -> Option<String>;
    fn write_secret(&self, key: String, value: String);
    fn delete_secret(&self, key: String);
}

struct SecretStoreAdapter {
    inner: Box<dyn PlatformSecretStore>,
}

impl SecretStore for SecretStoreAdapter {
    fn read(&self, key: &str) -> Option<String> {
        self.inner.read_secret(key.to_owned())
    }

    fn write(&self, key: &str, value: &str) {
        self.inner.write_secret(key.to_owned(), value.to_owned());
    }

    fn delete(&self, key: &str) {
        self.inner.delete_secret(key.to_owned());
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct RemoteConfigFfi {
    pub data_dir: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CommandEnvelopeFfi {
    pub command_id: String,
    pub issued_at_ms: u64,
    pub host_id: Option<String>,
    pub command_json: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CommandOutcomeFfi {
    pub command_id: String,
    pub committed_seq: u64,
    pub result_json: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SnapshotResponseFfi {
    pub as_of_seq: u64,
    pub captured_at_ms: u64,
    pub data_json: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct EventBatchFfi {
    pub payloads_json: Vec<String>,
    pub closed: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct LiveBatchFfi {
    pub payloads_json: Vec<String>,
    pub closed: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PairedHostInfoFfi {
    pub host_url: String,
    pub host_id: String,
    pub host_name: String,
    pub device_id: String,
}

impl From<PairedHostInfo> for PairedHostInfoFfi {
    fn from(info: PairedHostInfo) -> Self {
        Self {
            host_url: info.host_url,
            host_id: info.host_id,
            host_name: info.host_name,
            device_id: info.device_id,
        }
    }
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum RemoteErrorFfi {
    #[error("{reason}")]
    Engine {
        error_type: String,
        reason: String,
        retryable: bool,
    },
}

impl From<CoreError> for RemoteErrorFfi {
    fn from(err: CoreError) -> Self {
        let error_type = match &err {
            CoreError::Validation { .. } => "validation",
            CoreError::NotFound { .. } => "not_found",
            CoreError::PermissionDenied { .. } => "permission_denied",
            CoreError::Conflict { .. } => "conflict",
            CoreError::RateLimited { .. } => "rate_limited",
            CoreError::Transport { .. } => "transport",
            CoreError::Runtime { .. } => "runtime",
            CoreError::Lifecycle { .. } => "lifecycle",
            CoreError::PluginError { .. } => "plugin_error",
        };
        Self::Engine {
            error_type: error_type.to_owned(),
            reason: err.user_message().to_owned(),
            retryable: err.is_retryable(),
        }
    }
}

fn json_error(field: &str, err: serde_json::Error) -> RemoteErrorFfi {
    RemoteErrorFfi::from(CoreError::validation(
        Some(field),
        format!("Invalid {field} payload: {err}"),
    ))
}

fn format_connection_state(state: ConnectionState) -> String {
    match state {
        ConnectionState::Disconnected => "disconnected",
        ConnectionState::Connecting => "connecting",
        ConnectionState::Connected => "connected",
        ConnectionState::Reconnecting => "reconnecting",
        ConnectionState::AuthFailed => "auth_failed",
    }
    .to_owned()
}

async fn run_on_runtime_result<F, T>(handle: Handle, fut: F) -> Result<T, RemoteErrorFfi>
where
    F: Future<Output = Result<T, RemoteErrorFfi>> + Send + 'static,
    T: Send + 'static,
{
    let (tx, rx) = oneshot::channel();
    handle.spawn(async move {
        let _ = tx.send(fut.await);
    });
    rx.await.map_err(|_| RemoteErrorFfi::Engine {
        error_type: "runtime".to_owned(),
        reason: "Remote client runtime stopped unexpectedly.".to_owned(),
        retryable: false,
    })?
}

async fn run_on_runtime<F, T>(handle: Handle, fut: F, fallback: T) -> T
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let (tx, rx) = oneshot::channel();
    handle.spawn(async move {
        let _ = tx.send(fut.await);
    });
    rx.await.unwrap_or(fallback)
}

#[derive(uniffi::Object)]
pub struct EventSubFfi {
    sub: Arc<Mutex<EventSubscription>>,
    handle: Handle,
}

#[uniffi::export]
impl EventSubFfi {
    pub async fn next_batch(&self) -> EventBatchFfi {
        let sub = self.sub.clone();
        run_on_runtime(
            self.handle.clone(),
            async move {
                let mut guard = sub.lock().await;
                let (items, closed) = guard.next_batch(BATCH_MAX_ITEMS, BATCH_TIMEOUT).await;
                let payloads_json = items
                    .into_iter()
                    .filter_map(|item| serde_json::to_string(&item).ok())
                    .collect();
                EventBatchFfi {
                    payloads_json,
                    closed,
                }
            },
            EventBatchFfi {
                payloads_json: Vec::new(),
                closed: true,
            },
        )
        .await
    }
}

#[derive(uniffi::Object)]
pub struct LiveSubFfi {
    sub: Arc<Mutex<LiveSubscription>>,
    handle: Handle,
}

#[uniffi::export]
impl LiveSubFfi {
    pub async fn next_batch(&self) -> LiveBatchFfi {
        let sub = self.sub.clone();
        run_on_runtime(
            self.handle.clone(),
            async move {
                let mut guard = sub.lock().await;
                let (items, closed) = guard.next_batch(BATCH_MAX_ITEMS, BATCH_TIMEOUT).await;
                let payloads_json = items
                    .into_iter()
                    .filter_map(|item| serde_json::to_string(&item).ok())
                    .collect();
                LiveBatchFfi {
                    payloads_json,
                    closed,
                }
            },
            LiveBatchFfi {
                payloads_json: Vec::new(),
                closed: true,
            },
        )
        .await
    }
}

#[derive(uniffi::Object)]
pub struct NomiBotRemoteEngineFfi {
    client: Arc<RemoteClient>,
}

#[uniffi::export]
impl NomiBotRemoteEngineFfi {
    #[uniffi::constructor]
    pub fn new(
        config: RemoteConfigFfi,
        secret_store: Box<dyn PlatformSecretStore>,
    ) -> Result<Arc<Self>, RemoteErrorFfi> {
        let adapter: Arc<dyn SecretStore> = Arc::new(SecretStoreAdapter {
            inner: secret_store,
        });
        let client = RemoteClient::new(&config.data_dir, adapter).map_err(RemoteErrorFfi::from)?;
        Ok(Arc::new(Self {
            client: Arc::new(client),
        }))
    }

    pub async fn pair(
        &self,
        host_url: String,
        pairing_code: String,
        device_name: String,
        platform: String,
    ) -> Result<PairedHostInfoFfi, RemoteErrorFfi> {
        let client = self.client.clone();
        let handle = client.runtime_handle();
        run_on_runtime_result(handle, async move {
            client
                .pair(&host_url, &pairing_code, &device_name, &platform)
                .await
                .map(PairedHostInfoFfi::from)
                .map_err(RemoteErrorFfi::from)
        })
        .await
    }

    pub async fn connect(&self) -> Result<(), RemoteErrorFfi> {
        let client = self.client.clone();
        let handle = client.runtime_handle();
        run_on_runtime_result(handle, async move {
            client.connect().await.map_err(RemoteErrorFfi::from)
        })
        .await
    }

    pub async fn disconnect(&self) {
        let client = self.client.clone();
        let handle = client.runtime_handle();
        run_on_runtime(
            handle,
            async move {
                client.disconnect().await;
            },
            (),
        )
        .await;
    }

    pub async fn unpair(&self) -> Result<(), RemoteErrorFfi> {
        let client = self.client.clone();
        let handle = client.runtime_handle();
        run_on_runtime_result(handle, async move {
            client.unpair().await.map_err(RemoteErrorFfi::from)
        })
        .await
    }

    pub async fn dispatch(
        &self,
        envelope: CommandEnvelopeFfi,
    ) -> Result<CommandOutcomeFfi, RemoteErrorFfi> {
        let command: Command = serde_json::from_str(&envelope.command_json)
            .map_err(|e| json_error("command_json", e))?;
        let env = CommandEnvelope {
            schema_version: CURRENT_COMMAND_SCHEMA_VERSION,
            command_id: envelope.command_id,
            issued_at_ms: envelope.issued_at_ms,
            host_id: envelope.host_id,
            command,
        };
        let client = self.client.clone();
        let handle = client.runtime_handle();
        run_on_runtime_result(handle, async move {
            let outcome = client.dispatch(env).await.map_err(RemoteErrorFfi::from)?;
            let result_json = serde_json::to_string(&outcome.result)
                .map_err(|e| json_error("result_json", e))?;
            Ok(CommandOutcomeFfi {
                command_id: outcome.command_id,
                committed_seq: outcome.committed_seq,
                result_json,
            })
        })
        .await
    }

    pub async fn query(&self, query_json: String) -> Result<SnapshotResponseFfi, RemoteErrorFfi> {
        let query: SnapshotQuery =
            serde_json::from_str(&query_json).map_err(|e| json_error("query_json", e))?;
        let client = self.client.clone();
        let handle = client.runtime_handle();
        run_on_runtime_result(handle, async move {
            let resp = client.query(query).await.map_err(RemoteErrorFfi::from)?;
            let data_json =
                serde_json::to_string(&resp.data).map_err(|e| json_error("data_json", e))?;
            Ok(SnapshotResponseFfi {
                as_of_seq: resp.as_of_seq,
                captured_at_ms: resp.captured_at_ms,
                data_json,
            })
        })
        .await
    }

    pub fn connection_state(&self) -> String {
        format_connection_state(self.client.connection_state())
    }

    pub fn cached_host_info(&self) -> Option<PairedHostInfoFfi> {
        self.client
            .cached_host_info()
            .map(PairedHostInfoFfi::from)
    }

    pub fn subscribe_events(&self, after_seq: u64) -> Arc<EventSubFfi> {
        Arc::new(EventSubFfi {
            sub: Arc::new(Mutex::new(self.client.subscribe_events(after_seq))),
            handle: self.client.runtime_handle(),
        })
    }

    pub fn subscribe_live(&self, conversation_id: Option<String>) -> Arc<LiveSubFfi> {
        let filter = LiveFilter {
            conversation_id,
            include_logs: false,
        };
        Arc::new(LiveSubFfi {
            sub: Arc::new(Mutex::new(self.client.subscribe_live(filter))),
            handle: self.client.runtime_handle(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;
    use std::sync::Mutex as StdMutex;
    use tempfile::TempDir;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[derive(Default)]
    struct TestSecretStore {
        map: StdMutex<HashMap<String, String>>,
    }

    impl PlatformSecretStore for TestSecretStore {
        fn read_secret(&self, key: String) -> Option<String> {
            self.map.lock().unwrap().get(&key).cloned()
        }

        fn write_secret(&self, key: String, value: String) {
            self.map.lock().unwrap().insert(key, value);
        }

        fn delete_secret(&self, key: String) {
            self.map.lock().unwrap().remove(&key);
        }
    }

    fn make_engine(dir: &TempDir) -> Arc<NomiBotRemoteEngineFfi> {
        NomiBotRemoteEngineFfi::new(
            RemoteConfigFfi {
                data_dir: dir.path().to_string_lossy().to_string(),
            },
            Box::new(TestSecretStore::default()),
        )
        .expect("construct FFI engine")
    }

    #[test]
    fn error_mapping_preserves_error_types_messages_and_retryability() {
        let cases = vec![
            (
                CoreError::validation(Some("email"), "bad email"),
                "validation",
                false,
            ),
            (
                CoreError::not_found("agent", "a1", "missing"),
                "not_found",
                false,
            ),
            (
                CoreError::permission_denied("denied"),
                "permission_denied",
                false,
            ),
            (CoreError::conflict("stale rev", Some(2)), "conflict", false),
            (
                CoreError::RateLimited {
                    reason: "slow down".to_owned(),
                    retry_after_secs: Some(5),
                },
                "rate_limited",
                true,
            ),
            (CoreError::transport("offline", true), "transport", true),
            (CoreError::runtime("boom", false), "runtime", false),
            (CoreError::lifecycle("closed"), "lifecycle", false),
            (
                CoreError::plugin("mcp", "bad response"),
                "plugin_error",
                false,
            ),
        ];

        for (err, expected_type, expected_retryable) in cases {
            let expected_msg = err.user_message().to_owned();
            let RemoteErrorFfi::Engine {
                error_type,
                reason,
                retryable,
            } = RemoteErrorFfi::from(err);
            assert_eq!(error_type, expected_type);
            assert_eq!(reason, expected_msg);
            assert_eq!(retryable, expected_retryable);
        }
    }

    #[test]
    fn connection_state_formatting_covers_all_variants() {
        assert_eq!(
            format_connection_state(ConnectionState::Disconnected),
            "disconnected"
        );
        assert_eq!(
            format_connection_state(ConnectionState::Connecting),
            "connecting"
        );
        assert_eq!(
            format_connection_state(ConnectionState::Connected),
            "connected"
        );
        assert_eq!(
            format_connection_state(ConnectionState::Reconnecting),
            "reconnecting"
        );
        assert_eq!(
            format_connection_state(ConnectionState::AuthFailed),
            "auth_failed"
        );
    }

    #[tokio::test]
    async fn ffi_engine_rejects_invalid_query_and_command_json() {
        let dir = TempDir::new().expect("tempdir");
        let engine = make_engine(&dir);

        let q_err = engine
            .query("{not json".to_owned())
            .await
            .expect_err("invalid query must fail");
        match q_err {
            RemoteErrorFfi::Engine {
                error_type,
                reason,
                retryable,
            } => {
                assert_eq!(error_type, "validation");
                assert!(reason.contains("query_json"));
                assert!(!retryable);
            }
        }

        let c_err = engine
            .dispatch(CommandEnvelopeFfi {
                command_id: "c1".to_owned(),
                issued_at_ms: 1,
                host_id: None,
                command_json: r#"{"type":"unknown_command"}"#.to_owned(),
            })
            .await
            .expect_err("invalid command must fail");
        match c_err {
            RemoteErrorFfi::Engine {
                error_type,
                reason,
                retryable,
            } => {
                assert_eq!(error_type, "validation");
                assert!(reason.contains("command_json"));
                assert!(!retryable);
            }
        }
    }

    #[tokio::test]
    async fn ffi_engine_pair_query_dispatch_subscriptions_and_unpair_round_trip() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/pair"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "host_id": "host-ffi",
                "host_name": "Desk Box",
                "device_id": "dev-ffi",
                "token": "tok-ffi"
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/v1/query"))
            .and(header("authorization", "Bearer tok-ffi"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "as_of_seq": 12,
                "captured_at_ms": 5000,
                "data": {
                    "kind": "host_status",
                    "host_id": "host-ffi",
                    "host_name": "Desk Box",
                    "listen_addr": "127.0.0.1:7420",
                    "active_pairing_code": null,
                    "pairing_expires_at_ms": null,
                    "paired_devices": [],
                    "uptime_secs": 99,
                    "version": "0.1.0"
                }
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/v1/command"))
            .and(header("authorization", "Bearer tok-ffi"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "command_id": "cmd-ffi-1",
                "committed_seq": 13,
                "result": { "kind": "ack" }
            })))
            .expect(1)
            .mount(&server)
            .await;

        let dir = TempDir::new().expect("tempdir");
        let engine = make_engine(&dir);
        assert_eq!(engine.connection_state(), "disconnected");
        assert!(engine.cached_host_info().is_none());

        let paired = engine
            .pair(server.uri(), "654321".into(), "Phone".into(), "android".into())
            .await
            .expect("pair");
        assert_eq!(paired.host_id, "host-ffi");
        assert_eq!(paired.host_name, "Desk Box");
        assert_eq!(paired.device_id, "dev-ffi");
        assert_eq!(engine.cached_host_info().unwrap().host_id, "host-ffi");

        let resp = engine
            .query(r#"{"kind":"host_status"}"#.to_owned())
            .await
            .expect("query");
        assert_eq!(resp.as_of_seq, 12);
        assert!(resp.data_json.contains("Desk Box"));

        let outcome = engine
            .dispatch(CommandEnvelopeFfi {
                command_id: "cmd-ffi-1".to_owned(),
                issued_at_ms: 5001,
                host_id: Some("host-ffi".to_owned()),
                command_json: r#"{"type":"delete_agent","agent_id":"a1"}"#.to_owned(),
            })
            .await
            .expect("dispatch");
        assert_eq!(outcome.command_id, "cmd-ffi-1");
        assert_eq!(outcome.committed_seq, 13);
        assert!(outcome.result_json.contains("ack"));

        let ev_sub = engine.subscribe_events(0);
        let ev_batch = ev_sub.next_batch().await;
        assert!(!ev_batch.closed);

        let live_sub = engine.subscribe_live(Some("conv-1".to_owned()));
        let live_batch = live_sub.next_batch().await;
        assert!(!live_batch.closed);

        engine.disconnect().await;
        engine.unpair().await.expect("unpair");
        assert!(engine.cached_host_info().is_none());
        assert_eq!(engine.connection_state(), "disconnected");
    }
}
