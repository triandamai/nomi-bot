//! Bridges the native GPUI desktop app to Foundation's offline-first Rust SDK
//! and the Hybrid local runtime worker (`nomibot-worker`).

use foundation_engine::{Engine, Listener, Options, SecretStore as SdkSecretStore};
use foundation_proto::sync::{event, Event, SyncStatus};
use nomibot_engine::NomiBotEngine;
use nomibot_plugins::SecretStore as NomiSecretStore;
use nomibot_worker::{detect_capabilities, EngineJobExecutor, WorkerConfig, WorkerRunner};
use prost::Message;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use tokio::runtime::Runtime;
use tokio::sync::watch;
use uuid::Uuid;

pub const DEFAULT_SERVER_URL: &str = "http://127.0.0.1:8090";

#[derive(Debug, Clone)]
pub struct FoundationStatus {
    pub server_url: String,
    pub signed_in: bool,
    pub online: bool,
    pub unsent: i32,
    pub problems: i32,
    pub worker_running: bool,
    pub detected_runtimes: usize,
}

struct KeyringBridgeSecrets(Arc<dyn NomiSecretStore>);

impl SdkSecretStore for KeyringBridgeSecrets {
    fn read(&self, key: &str) -> Option<String> {
        self.0.read(&format!("foundation:{key}"))
    }

    fn write(&self, key: &str, value: &str) {
        self.0.write(&format!("foundation:{key}"), value);
    }

    fn delete(&self, key: &str) {
        self.0.delete(&format!("foundation:{key}"));
    }
}

struct BridgeListener {
    status: Arc<Mutex<SyncStatus>>,
}

impl Listener for BridgeListener {
    fn on_event(&self, event: Event) {
        if let Some(event::Kind::Status(status)) = event.kind {
            let mut guard = self.status.lock().unwrap_or_else(PoisonError::into_inner);
            *guard = status;
        }
    }
}

pub struct FoundationBridge {
    pub server_url: String,
    engine: Option<Arc<Engine>>,
    status: Arc<Mutex<SyncStatus>>,
    worker_stop: Mutex<Option<watch::Sender<bool>>>,
    detected_runtimes: usize,
}

impl FoundationBridge {
    pub fn start(
        runtime: &Runtime,
        server_url: String,
        data_dir: PathBuf,
        secrets: Arc<dyn NomiSecretStore>,
    ) -> Self {
        let status = Arc::new(Mutex::new(SyncStatus::default()));
        let sdk_dir = data_dir.join("foundation-sdk");
        let _ = std::fs::create_dir_all(&sdk_dir);

        let engine = {
            let _guard = runtime.enter();
            let opts = Options {
                server_url: server_url.clone(),
                data_folder: sdk_dir,
            };
            foundation_sdk::start_rust_engine(
                opts,
                Box::new(KeyringBridgeSecrets(secrets)),
                Box::new(BridgeListener {
                    status: status.clone(),
                }),
            )
            .map(Arc::new)
            .map_err(|err| {
                tracing::warn!("foundation sdk failed to start: {err}");
                err
            })
            .ok()
        };

        let detected_runtimes = detect_capabilities().iter().filter(|c| c.available).count();

        Self {
            server_url,
            engine,
            status,
            worker_stop: Mutex::new(None),
            detected_runtimes,
        }
    }

    pub fn for_test(server_url: impl Into<String>) -> Self {
        Self {
            server_url: server_url.into(),
            engine: None,
            status: Arc::new(Mutex::new(SyncStatus::default())),
            worker_stop: Mutex::new(None),
            detected_runtimes: 0,
        }
    }

    pub fn status(&self) -> FoundationStatus {
        let s = *self
            .status
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let worker_running = self
            .worker_stop
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some();
        FoundationStatus {
            server_url: self.server_url.clone(),
            signed_in: s.signed_in,
            online: s.online,
            unsent: s.unsent,
            problems: s.problems,
            worker_running,
            detected_runtimes: self.detected_runtimes,
        }
    }

    #[allow(dead_code)]
    pub fn send_proto(&self, feature: &str, method: &str, message: &impl Message) -> Option<String> {
        let engine = self.engine.as_ref()?;
        let id = Uuid::new_v4().to_string();
        engine.send(id.clone(), feature, method, message.encode_to_vec());
        Some(id)
    }

    #[allow(dead_code)]
    pub fn start_local_worker(
        &self,
        runtime: &Runtime,
        access_token: String,
        workspace_id: String,
        worker_name: String,
        local_engine: Arc<NomiBotEngine>,
    ) {
        self.stop_local_worker();
        let (tx, rx) = watch::channel(false);
        let cfg = WorkerConfig::for_local_desktop(
            self.server_url.clone(),
            access_token,
            workspace_id,
            worker_name,
        );
        let runner = WorkerRunner::new(cfg, Arc::new(EngineJobExecutor(local_engine)));
        runtime.spawn(async move {
            runner.run_loop(rx).await;
        });
        let mut guard = self.worker_stop.lock().unwrap_or_else(PoisonError::into_inner);
        *guard = Some(tx);
    }

    #[allow(dead_code)]
    pub fn stop_local_worker(&self) {
        let mut guard = self.worker_stop.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(tx) = guard.take() {
            let _ = tx.send(true);
        }
    }
}

impl Drop for FoundationBridge {
    fn drop(&mut self) {
        self.stop_local_worker();
    }
}
