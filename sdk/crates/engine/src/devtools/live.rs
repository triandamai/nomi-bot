//! How the connection to the broker is, for whoever watches live updates.

use std::sync::PoisonError;
use std::time::Duration;

use rumqttc::ConnectionError;
use serde::Serialize;

use super::DevTools;
use crate::now_ms;

#[derive(Clone, Debug, Serialize)]
pub struct LiveConnection {
    /// `off`, `connecting`, `online` or `waiting`.
    pub state: &'static str,
    /// The host and port of the broker.
    pub address: String,
    pub topics: Vec<String>,
    pub since_ms: i64,
    pub renews_at_ms: i64,
    /// When it is tried again. 0 unless it waits for that.
    pub retry_at_ms: i64,
    /// Why it waits: `timeout`, `unreachable`, `refused`, `insecure`, `closed` or `no_server`.
    pub reason: &'static str,
}

impl Default for LiveConnection {
    fn default() -> Self {
        Self {
            state: "off",
            address: String::new(),
            topics: Vec::new(),
            since_ms: 0,
            renews_at_ms: 0,
            retry_at_ms: 0,
            reason: "",
        }
    }
}

impl DevTools {
    fn change_live(&self, change: impl FnOnce(&mut LiveConnection)) {
        change(&mut self.live.lock().unwrap_or_else(PoisonError::into_inner));
    }

    pub fn live_connecting(&self, address: &str, topics: &[String], renews_at_ms: i64) {
        self.change_live(|live| {
            *live = LiveConnection {
                state: "connecting",
                address: address.into(),
                topics: topics.to_vec(),
                renews_at_ms,
                ..LiveConnection::default()
            };
        });
        let summary = format!("Connecting to {address} ({} topics)", topics.len());
        self.record_realtime("connecting", &topics.join(", "), &summary, &[]);
    }

    pub fn live_online(&self) {
        let mut topics = Vec::new();
        self.change_live(|live| {
            live.state = "online";
            live.since_ms = now_ms();
            topics.clone_from(&live.topics);
        });
        let summary = format!("Subscribed ({} topics)", topics.len());
        self.record_realtime("connected", &topics.join(", "), &summary, &[]);
    }

    pub fn live_lost(&self, reason: &'static str, summary: &str) {
        self.change_live(|live| live.reason = reason);
        self.record("error", "", summary, &[], reason);
    }

    pub fn live_off(&self, summary: &str) {
        self.change_live(|live| *live = LiveConnection::default());
        self.record_realtime("disconnected", "", summary, &[]);
    }

    pub(super) fn live_waiting(&self, pause: Duration) {
        self.change_live(|live| {
            live.state = "waiting";
            live.since_ms = 0;
            live.retry_at_ms = now_ms() + i64::try_from(pause.as_millis()).unwrap_or(i64::MAX / 2);
            if live.reason.is_empty() {
                // It didn't even get as far as the broker.
                live.reason = "no_server";
            }
        });
        self.notify();
    }

    /// Waits before the next try, or until someone asks for it now.
    pub async fn live_wait(&self, pause: Duration) {
        let asked = self.retry.notified();
        tokio::pin!(asked);
        asked.as_mut().enable();
        self.live_waiting(pause);
        tokio::select! {
            () = tokio::time::sleep(pause) => {}
            () = asked => {}
        }
        self.change_live(|live| {
            live.state = "connecting";
            live.reason = "";
            live.retry_at_ms = 0;
        });
        self.notify();
    }
}

pub fn live_reason(error: &ConnectionError) -> &'static str {
    use std::io::ErrorKind;
    match error {
        ConnectionError::NetworkTimeout | ConnectionError::FlushTimeout => "timeout",
        ConnectionError::Io(error) => match error.kind() {
            ErrorKind::TimedOut => "timeout",
            ErrorKind::ConnectionRefused | ErrorKind::HostUnreachable | ErrorKind::NetworkUnreachable => "unreachable",
            _ => "closed",
        },
        ConnectionError::Tls(_) => "insecure",
        ConnectionError::ConnectionRefused(_) => "refused",
        _ => "closed",
    }
}
