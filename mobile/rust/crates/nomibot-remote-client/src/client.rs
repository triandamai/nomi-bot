use crate::auth::{SecretStore, SECRET_DEVICE_ID, SECRET_DEVICE_TOKEN, SECRET_HOST_URL};
use crate::store::RemoteCacheStore;
use futures_util::{SinkExt, StreamExt};
use nomibot_core::{
    CommandEnvelope, CommandOutcome, ConnectionState, CoreError, DomainEvent, DomainEventEnvelope,
    LiveFilter, LiveNotification, SnapshotQuery, SnapshotResponse,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::runtime::{Handle, Runtime};
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::header::{HeaderValue, AUTHORIZATION};
use tokio_tungstenite::tungstenite::protocol::Message;
use tokio_tungstenite::tungstenite::Error as WsError;
use tokio_tungstenite::Connector;

pub const META_LAST_SEQ: &str = "last_seq";
pub const META_HOST_URL: &str = "host_url";
pub const META_HOST_ID: &str = "host_id";
pub const META_HOST_NAME: &str = "host_name";
pub const META_DEVICE_ID: &str = "device_id";

const PING_INTERVAL: Duration = Duration::from_secs(25);
const WATCHDOG_TIMEOUT: Duration = Duration::from_secs(60);
const EVENT_CHANNEL_CAPACITY: usize = 512;
const LIVE_CHANNEL_CAPACITY: usize = 1024;
const HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const HTTP_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedHostInfo {
    pub host_url: String,
    pub host_id: String,
    pub host_name: String,
    pub device_id: String,
}

#[derive(Debug, Serialize)]
struct PairRequest<'a> {
    pairing_code: &'a str,
    device_name: &'a str,
    platform: &'a str,
}

#[derive(Debug, Deserialize)]
struct PairResponse {
    host_id: String,
    host_name: String,
    device_id: String,
    token: String,
}

pub struct EventSubscription {
    rx: broadcast::Receiver<DomainEventEnvelope>,
    after_seq: u64,
    closed: bool,
}

impl EventSubscription {
    pub async fn recv(&mut self) -> Option<DomainEventEnvelope> {
        if self.closed {
            return None;
        }
        loop {
            match self.rx.recv().await {
                Ok(env) => {
                    if env.seq > self.after_seq {
                        self.after_seq = env.seq;
                        return Some(env);
                    }
                }
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    return Some(DomainEventEnvelope {
                        schema_version: nomibot_core::CURRENT_EVENT_SCHEMA_VERSION,
                        event_id: None,
                        correlation_id: None,
                        causation_id: None,
                        seq: self.after_seq,
                        timestamp_ms: now_ms(),
                        event: DomainEvent::ResyncRequired {
                            reason: format!(
                                "Event stream fell behind ({skipped} events skipped). Refreshing state."
                            ),
                        },
                    });
                }
                Err(broadcast::error::RecvError::Closed) => {
                    self.closed = true;
                    return None;
                }
            }
        }
    }

    pub async fn next_batch(
        &mut self,
        max_items: usize,
        timeout: Duration,
    ) -> (Vec<DomainEventEnvelope>, bool) {
        if self.closed {
            return (Vec::new(), true);
        }
        let max_items = max_items.max(1);
        let mut batch = Vec::new();
        let first = tokio::time::timeout(timeout, self.recv()).await;
        match first {
            Ok(Some(env)) => batch.push(env),
            Ok(None) => return (batch, true),
            Err(_) => return (batch, false),
        }
        while batch.len() < max_items {
            match self.rx.try_recv() {
                Ok(env) => {
                    if env.seq > self.after_seq {
                        self.after_seq = env.seq;
                        batch.push(env);
                    }
                }
                Err(broadcast::error::TryRecvError::Lagged(skipped)) => {
                    batch.push(DomainEventEnvelope {
                        schema_version: nomibot_core::CURRENT_EVENT_SCHEMA_VERSION,
                        event_id: None,
                        correlation_id: None,
                        causation_id: None,
                        seq: self.after_seq,
                        timestamp_ms: now_ms(),
                        event: DomainEvent::ResyncRequired {
                            reason: format!(
                                "Event stream fell behind ({skipped} events skipped). Refreshing state."
                            ),
                        },
                    });
                }
                Err(broadcast::error::TryRecvError::Empty) => break,
                Err(broadcast::error::TryRecvError::Closed) => {
                    self.closed = true;
                    return (batch, true);
                }
            }
        }
        (batch, false)
    }
}

pub struct LiveSubscription {
    rx: broadcast::Receiver<LiveNotification>,
    filter: LiveFilter,
    closed: bool,
}

impl LiveSubscription {
    pub async fn recv(&mut self) -> Option<LiveNotification> {
        if self.closed {
            return None;
        }
        loop {
            match self.rx.recv().await {
                Ok(notif) => {
                    if matches_live_filter(&notif, &self.filter) {
                        return Some(notif);
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => {
                    self.closed = true;
                    return None;
                }
            }
        }
    }

    pub async fn next_batch(
        &mut self,
        max_items: usize,
        timeout: Duration,
    ) -> (Vec<LiveNotification>, bool) {
        if self.closed {
            return (Vec::new(), true);
        }
        let max_items = max_items.max(1);
        let mut batch = Vec::new();
        let first = tokio::time::timeout(timeout, self.recv()).await;
        match first {
            Ok(Some(notif)) => batch.push(notif),
            Ok(None) => return (batch, true),
            Err(_) => return (batch, false),
        }
        while batch.len() < max_items {
            match self.rx.try_recv() {
                Ok(notif) => {
                    if matches_live_filter(&notif, &self.filter) {
                        batch.push(notif);
                    }
                }
                Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
                Err(broadcast::error::TryRecvError::Empty) => break,
                Err(broadcast::error::TryRecvError::Closed) => {
                    self.closed = true;
                    return (batch, true);
                }
            }
        }
        (batch, false)
    }
}

fn matches_live_filter(notif: &LiveNotification, filter: &LiveFilter) -> bool {
    match notif {
        LiveNotification::Log { .. } => filter.include_logs,
        LiveNotification::AgentPhaseChanged {
            conversation_id, ..
        }
        | LiveNotification::TextDelta {
            conversation_id, ..
        }
        | LiveNotification::ThinkingDelta {
            conversation_id, ..
        }
        | LiveNotification::SubagentUpdated {
            conversation_id, ..
        } => match &filter.conversation_id {
            Some(target) => conversation_id == target,
            None => true,
        },
        LiveNotification::ContextUsageUpdated { .. }
        | LiveNotification::FollowUpAlert { .. }
        | LiveNotification::ConnectionChanged { .. } => true,
    }
}

struct WsTaskSet {
    shutdown_tx: watch::Sender<bool>,
    handles: Vec<JoinHandle<()>>,
}

#[derive(Clone)]
struct ClientCore {
    store: Arc<RemoteCacheStore>,
    secret_store: Arc<dyn SecretStore>,
    http: reqwest::Client,
    tls_config: Arc<rustls::ClientConfig>,
    event_tx: broadcast::Sender<DomainEventEnvelope>,
    live_tx: broadcast::Sender<LiveNotification>,
    state_tx: watch::Sender<ConnectionState>,
}

pub struct RemoteClient {
    core: ClientCore,
    runtime: Option<Arc<Runtime>>,
    external_handle: Option<Handle>,
    ws_tasks: Mutex<Option<WsTaskSet>>,
}

impl RemoteClient {
    pub fn new(
        data_dir: impl AsRef<Path>,
        secret_store: Arc<dyn SecretStore>,
    ) -> Result<Self, CoreError> {
        let store = Arc::new(RemoteCacheStore::open(data_dir.as_ref())?);
        Self::with_store(store, secret_store)
    }

    pub fn with_store(
        store: Arc<RemoteCacheStore>,
        secret_store: Arc<dyn SecretStore>,
    ) -> Result<Self, CoreError> {
        let tls_config = build_tls_config();
        let http = reqwest::Client::builder()
            .use_preconfigured_tls((*tls_config).clone())
            .connect_timeout(HTTP_CONNECT_TIMEOUT)
            .timeout(HTTP_REQUEST_TIMEOUT)
            .build()
            .map_err(|e| CoreError::runtime(format!("Failed to build HTTP client: {e}"), false))?;

        let (runtime, external_handle) = match Handle::try_current() {
            Ok(handle) => (None, Some(handle)),
            Err(_) => {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .thread_name("nomibot-remote")
                    .build()
                    .map_err(|e| {
                        CoreError::runtime(format!("Failed to start async runtime: {e}"), false)
                    })?;
                (Some(Arc::new(rt)), None)
            }
        };

        let (event_tx, _) = broadcast::channel(EVENT_CHANNEL_CAPACITY);
        let (live_tx, _) = broadcast::channel(LIVE_CHANNEL_CAPACITY);
        let (state_tx, _) = watch::channel(ConnectionState::Disconnected);

        Ok(Self {
            core: ClientCore {
                store,
                secret_store,
                http,
                tls_config,
                event_tx,
                live_tx,
                state_tx,
            },
            runtime,
            external_handle,
            ws_tasks: Mutex::new(None),
        })
    }

    pub fn runtime_handle(&self) -> Handle {
        if let Some(rt) = &self.runtime {
            rt.handle().clone()
        } else if let Some(handle) = &self.external_handle {
            handle.clone()
        } else {
            Handle::current()
        }
    }

    pub fn owned_runtime(&self) -> Option<Arc<Runtime>> {
        self.runtime.clone()
    }

    pub fn store(&self) -> &Arc<RemoteCacheStore> {
        &self.core.store
    }

    pub fn connection_state(&self) -> ConnectionState {
        *self.core.state_tx.borrow()
    }

    pub fn cached_host_info(&self) -> Option<PairedHostInfo> {
        let host_url = self.core.secret_store.read(SECRET_HOST_URL)?;
        let _token = self.core.secret_store.read(SECRET_DEVICE_TOKEN)?;
        let device_id = self.core.secret_store.read(SECRET_DEVICE_ID)?;
        let host_id = self
            .core
            .store
            .get_meta(META_HOST_ID)
            .ok()
            .flatten()
            .unwrap_or_default();
        let host_name = self
            .core
            .store
            .get_meta(META_HOST_NAME)
            .ok()
            .flatten()
            .unwrap_or_else(|| host_url.clone());

        Some(PairedHostInfo {
            host_url,
            host_id,
            host_name,
            device_id,
        })
    }

    pub fn subscribe_events(&self, after_seq: u64) -> EventSubscription {
        EventSubscription {
            rx: self.core.event_tx.subscribe(),
            after_seq,
            closed: false,
        }
    }

    pub fn subscribe_live(&self, filter: LiveFilter) -> LiveSubscription {
        LiveSubscription {
            rx: self.core.live_tx.subscribe(),
            filter,
            closed: false,
        }
    }

    pub async fn pair(
        &self,
        host_url: &str,
        pairing_code: &str,
        device_name: &str,
        platform: &str,
    ) -> Result<PairedHostInfo, CoreError> {
        let normalized_url = normalize_host_url(host_url)?;
        if pairing_code.trim().is_empty() {
            return Err(CoreError::validation(
                Some("pairing_code"),
                "Pairing code is required.",
            ));
        }
        if device_name.trim().is_empty() {
            return Err(CoreError::validation(
                Some("device_name"),
                "Device name is required.",
            ));
        }
        if platform.trim().is_empty() {
            return Err(CoreError::validation(
                Some("platform"),
                "Platform is required.",
            ));
        }

        let endpoint = format!("{normalized_url}/v1/pair");
        let resp = self
            .core
            .http
            .post(&endpoint)
            .json(&PairRequest {
                pairing_code: pairing_code.trim(),
                device_name: device_name.trim(),
                platform: platform.trim(),
            })
            .send()
            .await
            .map_err(|e| map_reqwest_error("Could not reach the host to pair.", e))?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(map_http_error(status, &body, "Pairing failed."));
        }

        let paired: PairResponse = resp.json().await.map_err(|e| {
            CoreError::transport(format!("Invalid pairing response from host: {e}"), false)
        })?;

        let previous_host_id = self.core.store.get_meta(META_HOST_ID).ok().flatten();
        if previous_host_id.as_deref() != Some(&paired.host_id) {
            self.core.store.clear_all()?;
            self.core.store.set_meta(META_LAST_SEQ, "0")?;
        }

        self.core
            .secret_store
            .write(SECRET_HOST_URL, &normalized_url);
        self.core
            .secret_store
            .write(SECRET_DEVICE_TOKEN, &paired.token);
        self.core
            .secret_store
            .write(SECRET_DEVICE_ID, &paired.device_id);

        self.core.store.set_meta(META_HOST_URL, &normalized_url)?;
        self.core.store.set_meta(META_HOST_ID, &paired.host_id)?;
        self.core
            .store
            .set_meta(META_HOST_NAME, &paired.host_name)?;
        self.core
            .store
            .set_meta(META_DEVICE_ID, &paired.device_id)?;
        if self.core.store.get_meta(META_LAST_SEQ)?.is_none() {
            self.core.store.set_meta(META_LAST_SEQ, "0")?;
        }

        Ok(PairedHostInfo {
            host_url: normalized_url,
            host_id: paired.host_id,
            host_name: paired.host_name,
            device_id: paired.device_id,
        })
    }

    pub async fn connect(&self) -> Result<(), CoreError> {
        let (host_url, token) = self.core.load_credentials()?;
        self.stop_ws_tasks();

        self.core.set_state(ConnectionState::Connecting, None);

        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let handle = self.runtime_handle();

        let events_core = self.core.clone();
        let events_host = host_url.clone();
        let events_token = token.clone();
        let events_shutdown = shutdown_rx.clone();
        let events_handle = handle.spawn(async move {
            run_events_loop(events_core, events_host, events_token, events_shutdown).await;
        });

        let live_core = self.core.clone();
        let live_host = host_url;
        let live_token = token;
        let live_shutdown = shutdown_rx;
        let live_handle = handle.spawn(async move {
            run_live_loop(live_core, live_host, live_token, live_shutdown).await;
        });

        if let Ok(mut guard) = self.ws_tasks.lock() {
            *guard = Some(WsTaskSet {
                shutdown_tx,
                handles: vec![events_handle, live_handle],
            });
        }
        Ok(())
    }

    pub async fn disconnect(&self) {
        self.stop_ws_tasks();
        self.core.set_state(ConnectionState::Disconnected, None);
    }

    pub async fn unpair(&self) -> Result<(), CoreError> {
        self.disconnect().await;
        self.core.secret_store.delete(SECRET_HOST_URL);
        self.core.secret_store.delete(SECRET_DEVICE_TOKEN);
        self.core.secret_store.delete(SECRET_DEVICE_ID);
        self.core.store.clear_all()?;
        self.core.set_state(ConnectionState::Disconnected, None);
        Ok(())
    }

    pub async fn dispatch(&self, envelope: CommandEnvelope) -> Result<CommandOutcome, CoreError> {
        envelope.validate()?;
        let (host_url, token) = self.core.load_credentials()?;

        match self.core.send_command(&host_url, &token, &envelope).await {
            Ok(outcome) => {
                self.core.advance_last_seq(outcome.committed_seq);
                Ok(outcome)
            }
            Err(err) if err.is_retryable() => {
                let cmd_json = serde_json::to_string(&envelope).map_err(|e| {
                    CoreError::runtime(format!("Failed to serialize command: {e}"), false)
                })?;
                self.core
                    .store
                    .enqueue_outbox(&envelope.command_id, &cmd_json, envelope.issued_at_ms)?;
                Err(CoreError::transport(
                    "Host unreachable. Command saved to the offline queue and will send on reconnect.",
                    true,
                ))
            }
            Err(err) => Err(err),
        }
    }

    pub async fn dispatch_or_queue(
        &self,
        envelope: CommandEnvelope,
    ) -> Result<Option<CommandOutcome>, CoreError> {
        match self.dispatch(envelope).await {
            Ok(outcome) => Ok(Some(outcome)),
            Err(err) if err.is_retryable() => Ok(None),
            Err(err) => Err(err),
        }
    }

    pub async fn query(&self, query: SnapshotQuery) -> Result<SnapshotResponse, CoreError> {
        let (host_url, token) = self.core.load_credentials()?;
        let query_key = serde_json::to_string(&query).map_err(|e| {
            CoreError::runtime(format!("Failed to serialize snapshot query: {e}"), false)
        })?;
        let endpoint = format!("{host_url}/v1/query");

        let result = self
            .core
            .http
            .post(&endpoint)
            .bearer_auth(&token)
            .json(&query)
            .send()
            .await;

        let resp = match result {
            Ok(r) => r,
            Err(err) => {
                if let Some(cached) = self.load_cached_snapshot(&query_key) {
                    return Ok(cached);
                }
                return Err(map_reqwest_error(
                    "Could not reach the host to load data.",
                    err,
                ));
            }
        };

        let status = resp.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            self.core.set_state(
                ConnectionState::AuthFailed,
                Some("Device authentication failed. Pair this device again.".to_owned()),
            );
            return Err(CoreError::permission_denied(
                "Device authentication failed. Pair this device again.",
            ));
        }
        if !status.is_success() {
            if status.is_server_error() {
                if let Some(cached) = self.load_cached_snapshot(&query_key) {
                    return Ok(cached);
                }
            }
            let body = resp.text().await.unwrap_or_default();
            return Err(map_http_error(status, &body, "Could not load host data."));
        }

        let snapshot: SnapshotResponse = resp.json().await.map_err(|e| {
            CoreError::transport(format!("Invalid snapshot response from host: {e}"), false)
        })?;

        if let Ok(payload_json) = serde_json::to_string(&snapshot) {
            let _ = self
                .core
                .store
                .save_snapshot(&query_key, &payload_json, snapshot.as_of_seq, now_ms());
        }
        self.core.advance_last_seq(snapshot.as_of_seq);
        Ok(snapshot)
    }

    pub async fn replay_outbox(&self) -> usize {
        let Ok((host_url, token)) = self.core.load_credentials() else {
            return 0;
        };
        self.core.replay_outbox(&host_url, &token).await
    }

    fn load_cached_snapshot(&self, query_key: &str) -> Option<SnapshotResponse> {
        let cached = self.core.store.load_snapshot(query_key).ok()??;
        serde_json::from_str::<SnapshotResponse>(&cached.payload_json).ok()
    }

    fn stop_ws_tasks(&self) {
        let existing = self.ws_tasks.lock().ok().and_then(|mut g| g.take());
        if let Some(tasks) = existing {
            let _ = tasks.shutdown_tx.send(true);
            for handle in tasks.handles {
                handle.abort();
            }
        }
    }
}

impl Drop for RemoteClient {
    fn drop(&mut self) {
        self.stop_ws_tasks();
    }
}

impl ClientCore {
    fn load_credentials(&self) -> Result<(String, String), CoreError> {
        let host_url = self
            .secret_store
            .read(SECRET_HOST_URL)
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CoreError::lifecycle("Not paired with a host."))?;
        let token = self
            .secret_store
            .read(SECRET_DEVICE_TOKEN)
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CoreError::lifecycle("Device token missing. Pair this device again."))?;
        Ok((normalize_host_url(&host_url)?, token))
    }

    fn set_state(&self, state: ConnectionState, error: Option<String>) {
        let prev = self.state_tx.send_replace(state);
        if prev != state || error.is_some() {
            let _ = self
                .live_tx
                .send(LiveNotification::ConnectionChanged { state, error });
        }
    }

    fn last_seq(&self) -> u64 {
        self.store
            .get_meta(META_LAST_SEQ)
            .ok()
            .flatten()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0)
    }

    fn advance_last_seq(&self, seq: u64) {
        if seq > self.last_seq() {
            let _ = self.store.set_meta(META_LAST_SEQ, &seq.to_string());
        }
    }

    async fn send_command(
        &self,
        host_url: &str,
        token: &str,
        envelope: &CommandEnvelope,
    ) -> Result<CommandOutcome, CoreError> {
        let endpoint = format!("{host_url}/v1/command");
        let resp = self
            .http
            .post(&endpoint)
            .bearer_auth(token)
            .json(envelope)
            .send()
            .await
            .map_err(|e| map_reqwest_error("Could not reach the host.", e))?;

        let status = resp.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            self.set_state(
                ConnectionState::AuthFailed,
                Some("Device authentication failed. Pair this device again.".to_owned()),
            );
            return Err(CoreError::permission_denied(
                "Device authentication failed. Pair this device again.",
            ));
        }
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(map_http_error(status, &body, "Command failed."));
        }

        resp.json::<CommandOutcome>().await.map_err(|e| {
            CoreError::transport(format!("Invalid command response from host: {e}"), false)
        })
    }

    async fn replay_outbox(&self, host_url: &str, token: &str) -> usize {
        let entries = match self.store.list_pending_outbox() {
            Ok(list) => list,
            Err(_) => return 0,
        };
        let mut sent = 0;
        for entry in entries {
            let envelope: CommandEnvelope = match serde_json::from_str(&entry.command_json) {
                Ok(env) => env,
                Err(e) => {
                    let _ = self
                        .store
                        .mark_outbox_permanent_failure(&entry.id, &format!("Invalid payload: {e}"));
                    continue;
                }
            };
            match self.send_command(host_url, token, &envelope).await {
                Ok(outcome) => {
                    let _ = self.store.mark_outbox_sent(&entry.id);
                    self.advance_last_seq(outcome.committed_seq);
                    sent += 1;
                }
                Err(CoreError::PermissionDenied { .. }) => {
                    break;
                }
                Err(err) if err.is_retryable() => {
                    let _ = self
                        .store
                        .mark_outbox_failed(&entry.id, err.user_message());
                    break;
                }
                Err(err) => {
                    let _ = self
                        .store
                        .mark_outbox_permanent_failure(&entry.id, err.user_message());
                }
            }
        }
        sent
    }
}

async fn run_events_loop(
    core: ClientCore,
    host_url: String,
    token: String,
    mut shutdown: watch::Receiver<bool>,
) {
    let mut attempt: u32 = 0;
    loop {
        if *shutdown.borrow() {
            break;
        }
        let after_seq = core.last_seq();
        let ws_url = match to_ws_url(&host_url, &format!("/v1/events/ws?after_seq={after_seq}")) {
            Ok(u) => u,
            Err(e) => {
                core.set_state(ConnectionState::Disconnected, Some(e.to_string()));
                break;
            }
        };

        let request = match build_ws_request(&ws_url, &token) {
            Ok(r) => r,
            Err(e) => {
                core.set_state(ConnectionState::Disconnected, Some(e.to_string()));
                break;
            }
        };

        match tokio_tungstenite::connect_async_tls_with_config(
            request,
            None,
            false,
            Some(Connector::Rustls(core.tls_config.clone())),
        )
        .await
        {
            Ok((stream, _)) => {
                attempt = 0;
                core.set_state(ConnectionState::Connected, None);

                let replay_core = core.clone();
                let replay_host = host_url.clone();
                let replay_token = token.clone();
                tokio::spawn(async move {
                    replay_core.replay_outbox(&replay_host, &replay_token).await;
                });

                let (mut sink, mut source) = stream.split();
                let mut ping_interval = tokio::time::interval(PING_INTERVAL);
                ping_interval.tick().await;
                let mut last_inbound = Instant::now();

                loop {
                    let watchdog_deadline = last_inbound + WATCHDOG_TIMEOUT;
                    tokio::select! {
                        _ = shutdown.changed() => {
                            if *shutdown.borrow() {
                                let _ = sink.close().await;
                                return;
                            }
                        }
                        _ = ping_interval.tick() => {
                            if sink.send(Message::Ping(Vec::new().into())).await.is_err() {
                                break;
                            }
                        }
                        _ = tokio::time::sleep_until(watchdog_deadline) => {
                            tracing::warn!("events websocket watchdog expired, reconnecting");
                            let _ = sink.close().await;
                            break;
                        }
                        msg = source.next() => {
                            match msg {
                                Some(Ok(Message::Text(text))) => {
                                    last_inbound = Instant::now();
                                    if let Ok(env) = serde_json::from_str::<DomainEventEnvelope>(text.as_ref()) {
                                        core.advance_last_seq(env.seq);
                                        let _ = core.event_tx.send(env);
                                    }
                                }
                                Some(Ok(Message::Ping(payload))) => {
                                    last_inbound = Instant::now();
                                    if sink.send(Message::Pong(payload)).await.is_err() {
                                        break;
                                    }
                                }
                                Some(Ok(Message::Pong(_))) | Some(Ok(Message::Binary(_))) => {
                                    last_inbound = Instant::now();
                                }
                                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => {
                                    break;
                                }
                                Some(Ok(_)) => {
                                    last_inbound = Instant::now();
                                }
                            }
                        }
                    }
                }
            }
            Err(WsError::Http(resp)) if is_auth_status(resp.status().as_u16()) => {
                core.set_state(
                    ConnectionState::AuthFailed,
                    Some("Device authentication failed. Pair this device again.".to_owned()),
                );
                return;
            }
            Err(err) => {
                tracing::debug!(error = %err, "events websocket connection failed");
            }
        }

        if *shutdown.borrow() {
            break;
        }
        core.set_state(ConnectionState::Reconnecting, None);
        let delay = Duration::from_millis(full_jitter_backoff_ms(attempt));
        attempt = attempt.saturating_add(1);
        tokio::select! {
            _ = tokio::time::sleep(delay) => {}
            _ = shutdown.changed() => {
                if *shutdown.borrow() {
                    break;
                }
            }
        }
    }
}

async fn run_live_loop(
    core: ClientCore,
    host_url: String,
    token: String,
    mut shutdown: watch::Receiver<bool>,
) {
    let mut attempt: u32 = 0;
    loop {
        if *shutdown.borrow() {
            break;
        }
        let ws_url = match to_ws_url(&host_url, "/v1/live/ws") {
            Ok(u) => u,
            Err(_) => break,
        };
        let request = match build_ws_request(&ws_url, &token) {
            Ok(r) => r,
            Err(_) => break,
        };

        match tokio_tungstenite::connect_async_tls_with_config(
            request,
            None,
            false,
            Some(Connector::Rustls(core.tls_config.clone())),
        )
        .await
        {
            Ok((stream, _)) => {
                attempt = 0;
                let (mut sink, mut source) = stream.split();
                let mut ping_interval = tokio::time::interval(PING_INTERVAL);
                ping_interval.tick().await;
                let mut last_inbound = Instant::now();

                loop {
                    let watchdog_deadline = last_inbound + WATCHDOG_TIMEOUT;
                    tokio::select! {
                        _ = shutdown.changed() => {
                            if *shutdown.borrow() {
                                let _ = sink.close().await;
                                return;
                            }
                        }
                        _ = ping_interval.tick() => {
                            if sink.send(Message::Ping(Vec::new().into())).await.is_err() {
                                break;
                            }
                        }
                        _ = tokio::time::sleep_until(watchdog_deadline) => {
                            tracing::warn!("live websocket watchdog expired, reconnecting");
                            let _ = sink.close().await;
                            break;
                        }
                        msg = source.next() => {
                            match msg {
                                Some(Ok(Message::Text(text))) => {
                                    last_inbound = Instant::now();
                                    if let Ok(notif) = serde_json::from_str::<LiveNotification>(text.as_ref()) {
                                        let _ = core.live_tx.send(notif);
                                    }
                                }
                                Some(Ok(Message::Ping(payload))) => {
                                    last_inbound = Instant::now();
                                    if sink.send(Message::Pong(payload)).await.is_err() {
                                        break;
                                    }
                                }
                                Some(Ok(Message::Pong(_))) | Some(Ok(Message::Binary(_))) => {
                                    last_inbound = Instant::now();
                                }
                                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => {
                                    break;
                                }
                                Some(Ok(_)) => {
                                    last_inbound = Instant::now();
                                }
                            }
                        }
                    }
                }
            }
            Err(WsError::Http(resp)) if is_auth_status(resp.status().as_u16()) => {
                core.set_state(
                    ConnectionState::AuthFailed,
                    Some("Device authentication failed. Pair this device again.".to_owned()),
                );
                return;
            }
            Err(err) => {
                tracing::debug!(error = %err, "live websocket connection failed");
            }
        }

        if *shutdown.borrow() {
            break;
        }
        let delay = Duration::from_millis(full_jitter_backoff_ms(attempt));
        attempt = attempt.saturating_add(1);
        tokio::select! {
            _ = tokio::time::sleep(delay) => {}
            _ = shutdown.changed() => {
                if *shutdown.borrow() {
                    break;
                }
            }
        }
    }
}

pub fn full_jitter_backoff_ms(attempt: u32) -> u64 {
    let base_ms: f64 = 500.0;
    let max_ms: f64 = 30_000.0;
    let exp = base_ms * 2.0_f64.powi(attempt.min(10) as i32);
    let cap = exp.min(max_ms);
    let jitter = fastrand::f64();
    (cap * jitter).max(50.0) as u64
}

pub fn normalize_host_url(raw: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim().trim_end_matches('/');
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| {
            CoreError::validation(
                Some("host_url"),
                "Host URL must start with http:// or https://.",
            )
        })?;
    if rest.is_empty() || rest.starts_with('/') {
        return Err(CoreError::validation(
            Some("host_url"),
            "Host URL must include a hostname or address.",
        ));
    }
    Ok(trimmed.to_owned())
}

pub fn to_ws_url(host_url: &str, path_and_query: &str) -> Result<String, CoreError> {
    let normalized = normalize_host_url(host_url)?;
    if let Some(rest) = normalized.strip_prefix("https://") {
        Ok(format!("wss://{rest}{path_and_query}"))
    } else if let Some(rest) = normalized.strip_prefix("http://") {
        Ok(format!("ws://{rest}{path_and_query}"))
    } else {
        Err(CoreError::validation(
            Some("host_url"),
            "Host URL must start with http:// or https://.",
        ))
    }
}

fn build_ws_request(
    ws_url: &str,
    token: &str,
) -> Result<tokio_tungstenite::tungstenite::http::Request<()>, CoreError> {
    let mut request = ws_url
        .into_client_request()
        .map_err(|e| CoreError::validation(Some("host_url"), format!("Invalid WebSocket URL: {e}")))?;
    let auth_val = HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|_| CoreError::validation(Some("token"), "Invalid authentication token format."))?;
    request.headers_mut().insert(AUTHORIZATION, auth_val);
    Ok(request)
}

#[allow(deprecated)]
fn build_tls_config() -> Arc<rustls::ClientConfig> {
    let mut root_store = rustls::RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    Arc::new(
        rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .expect("safe TLS versions")
        .with_root_certificates(root_store)
        .with_no_client_auth(),
    )
}

fn is_auth_status(code: u16) -> bool {
    code == 401 || code == 403
}

fn map_reqwest_error(context: &str, err: reqwest::Error) -> CoreError {
    if err.is_timeout() {
        CoreError::transport(format!("{context} The request timed out."), true)
    } else if err.is_connect() {
        CoreError::transport(format!("{context} Host is unreachable."), true)
    } else {
        CoreError::transport(format!("{context} Network error occurred."), true)
    }
}

fn map_http_error(status: reqwest::StatusCode, body: &str, fallback: &str) -> CoreError {
    if let Ok(core_err) = serde_json::from_str::<CoreError>(body) {
        return core_err;
    }
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return CoreError::permission_denied(
            "Device authentication failed. Pair this device again.",
        );
    }
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return CoreError::RateLimited {
            reason: "Too many requests. Please try again shortly.".to_owned(),
            retry_after_secs: None,
        };
    }
    if status.is_server_error() {
        return CoreError::transport(
            format!("{fallback} The host is temporarily unavailable."),
            true,
        );
    }
    CoreError::validation(None, fallback)
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
