use std::time::Duration;

use anyhow::ensure;
use base64::{Engine, prelude::BASE64_STANDARD};
use foundation_core::http_client;
use reqwest::{Client, StatusCode};
use serde_json::json;
use uuid::Uuid;

/// The broker's own API. Only the server can reach it, and it is the only way to publish.
#[derive(Clone)]
pub struct Broker {
    http: Client,
    url: String,
    token: String,
}

impl Broker {
    pub fn new(url: &str, token: &str) -> anyhow::Result<Self> {
        Ok(Self {
            http: http_client(Duration::from_secs(5))?,
            url: url.trim_end_matches('/').to_owned(),
            token: token.to_owned(),
        })
    }

    pub async fn publish(&self, topic: &str, payload: &[u8]) -> anyhow::Result<()> {
        let message = json!({
            "topic": topic,
            "clientid": "server",
            "payload": BASE64_STANDARD.encode(payload),
            "encoding": "base64",
            "qos": 1,
        });
        let request = self
            .http
            .post(format!("{}/api/v1/mqtt/publish", self.url))
            .json(&message);
        let status = request.bearer_auth(&self.token).send().await?.status();
        ensure!(status.is_success(), "the broker answered {status}");
        Ok(())
    }

    /// Fine if the device isn't connected.
    pub async fn disconnect(&self, client_id: Uuid) -> anyhow::Result<()> {
        let request = self.http.delete(format!("{}/api/v1/clients/{client_id}", self.url));
        let status = request.bearer_auth(&self.token).send().await?.status();
        ensure!(
            status.is_success() || status == StatusCode::NOT_FOUND,
            "the broker answered {status}"
        );
        Ok(())
    }
}
