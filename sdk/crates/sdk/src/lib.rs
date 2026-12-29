//! The SDK as Kotlin sees it: commands go in, and everything comes back as events.

use std::collections::HashMap;
use std::sync::Arc;

use foundation_client_agents::Agents;
use foundation_client_approvals::Approvals;
use foundation_client_channels::Channels;
use foundation_client_deliverables::Deliverables;
use foundation_client_files::{FileTransfers, Files};
use foundation_client_messages::{ChatDrafts, Messages};
use foundation_client_plugins::Plugins;
use foundation_client_projects::Projects;
use foundation_client_scout::Scout;
use foundation_client_tasks::Tasks;
use foundation_client_threads::Threads;
use foundation_engine::{Engine, Feature, Listener, Options, SdkError, Service};
use tokio::runtime::{Builder, Runtime};

uniffi::setup_scaffolding!();

/// Every feature the device has. The others go to the server.
pub fn features() -> Vec<Box<dyn Feature>> {
    vec![
        Box::new(Agents),
        Box::new(Approvals),
        Box::new(Channels),
        Box::new(Deliverables),
        Box::new(Files),
        Box::new(Messages),
        Box::new(Plugins),
        Box::new(Projects),
        Box::new(Scout),
        Box::new(Tasks),
        Box::new(Threads),
    ]
}

/// What is only on the device.
pub fn services() -> Vec<Arc<dyn Service>> {
    vec![Arc::new(FileTransfers::default()), Arc::new(ChatDrafts)]
}

/// Starts the SDK engine directly for Rust consumers such as the native GPUI desktop app.
pub fn start_rust_engine(
    options: Options,
    secrets: Box<dyn foundation_engine::SecretStore>,
    listener: Box<dyn Listener>,
) -> Result<Engine, SdkError> {
    Engine::start(options, features(), services(), secrets, listener)
}

/// Where the platform keeps secrets, such as the Keychain. It may take a moment, but not long.
#[uniffi::export(callback_interface)]
pub trait SecretStore: Send + Sync {
    fn read(&self, key: String) -> Option<String>;
    fn write(&self, key: String, value: String);
    fn remove(&self, key: String);
}

/// Gets an encoded `foundation.sync.v1.Event`, on one of the SDK's threads. Hand it on, and don't
/// call the SDK from here.
#[uniffi::export(callback_interface)]
pub trait EventListener: Send + Sync {
    fn on_event(&self, event: Vec<u8>);
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum SdkFailure {
    #[error("{key}")]
    Refused {
        key: String,
        details: HashMap<String, String>,
    },
}

impl From<SdkError> for SdkFailure {
    fn from(error: SdkError) -> Self {
        Self::Refused {
            key: error.key,
            details: error.details,
        }
    }
}

struct Secrets(Box<dyn SecretStore>);

impl foundation_engine::SecretStore for Secrets {
    fn read(&self, key: &str) -> Option<String> {
        self.0.read(key.into())
    }

    fn write(&self, key: &str, value: &str) {
        self.0.write(key.into(), value.into());
    }

    fn delete(&self, key: &str) {
        self.0.remove(key.into());
    }
}

struct Events(Box<dyn EventListener>);

impl Listener for Events {
    fn on_event(&self, event: foundation_proto::sync::Event) {
        self.0.on_event(prost::Message::encode_to_vec(&event));
    }
}

#[derive(uniffi::Object)]
pub struct Sdk {
    engine: Engine,
    runtime: Option<Runtime>,
}

#[uniffi::export]
impl Sdk {
    #[uniffi::constructor]
    pub fn new(
        server_url: String,
        data_folder: String,
        secrets: Box<dyn SecretStore>,
        listener: Box<dyn EventListener>,
    ) -> Result<Arc<Self>, SdkFailure> {
        let failed = |_| SdkFailure::from(SdkError::new("internal"));
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(failed)?;
        let engine = {
            let _inside = runtime.enter();
            let options = Options {
                server_url,
                data_folder: data_folder.into(),
            };
            Engine::start(
                options,
                features(),
                services(),
                Box::new(Secrets(secrets)),
                Box::new(Events(listener)),
            )?
        };
        Ok(Arc::new(Self {
            engine,
            runtime: Some(runtime),
        }))
    }

    /// Runs `feature/method` with an encoded request, and returns at once. `id` is a new UUID. What
    /// becomes of the command is told in events with that id.
    pub fn send(&self, id: String, feature: String, method: String, payload: Vec<u8>) {
        self.engine.send(id, &feature, &method, payload);
    }

    /// Tells the answer to a read in events with this id, now and whenever it changes.
    pub fn watch(&self, id: String, feature: String, method: String, payload: Vec<u8>) {
        self.engine.watch(id, &feature, &method, payload);
    }

    pub fn unwatch(&self, id: String) {
        self.engine.unwatch(&id);
    }

    /// Tell it when the app goes to the background and comes back.
    pub fn set_active(&self, active: bool) {
        self.engine.set_active(active);
    }
}

impl Drop for Sdk {
    fn drop(&mut self) {
        // Doesn't wait, since this can run on the app's main thread.
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}
