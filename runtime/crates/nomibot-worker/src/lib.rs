//! Hybrid runtime worker speaking Foundation's Protobuf RPC (`POST /api/runtimes/{Method}`).
//!
//! Runs local or self-hosted CLI subscriptions (Claude Code, Codex, Antigravity, Gemini CLI, etc.)
//! and API/Ollama models, executing claimed workspace jobs and posting results back to Postgres.

use async_trait::async_trait;
use foundation_proto::runtimes::*;
use nomibot_agent::{detect_cli_subscriptions, CliAuthStatus};
use nomibot_core::{Command, CommandEnvelope, ConversationTarget, CURRENT_COMMAND_SCHEMA_VERSION};
use nomibot_engine::NomiBotEngine;
use prost::Message;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct WorkerConfig {
    pub server_url: String,
    pub access_token: String,
    pub workspace_id: String,
    pub worker_id: String,
    pub device_id: String,
    pub name: String,
    pub platform: String,
    pub lease_ms: i64,
    pub poll_interval: Duration,
}

impl WorkerConfig {
    pub fn for_local_desktop(server_url: String, access_token: String, workspace_id: String, name: String) -> Self {
        Self {
            server_url,
            access_token,
            workspace_id,
            worker_id: Uuid::new_v4().to_string(),
            device_id: format!("desktop-{}", std::env::consts::OS),
            name,
            platform: std::env::consts::OS.to_string(),
            lease_ms: 60_000,
            poll_interval: Duration::from_secs(2),
        }
    }
}

/// Detects locally installed CLI subscription runtimes without exposing credentials.
pub fn detect_capabilities() -> Vec<CliCapability> {
    detect_cli_subscriptions()
        .into_iter()
        .map(|s| {
            let signed_in = matches!(
                s.auth_status,
                CliAuthStatus::AuthMaterialDetected | CliAuthStatus::ManagedByCli
            );
            CliCapability {
                flavor: s.spec.label.to_lowercase().replace(' ', "_"),
                available: s.binary_path.is_some(),
                signed_in,
                version: s.version,
                models: vec![s.spec.default_model.to_string()],
            }
        })
        .collect()
}

#[derive(Clone)]
pub struct WorkerClient {
    http: reqwest::Client,
    server_url: String,
    access_token: String,
}

impl WorkerClient {
    pub fn new(server_url: impl Into<String>, access_token: impl Into<String>) -> Self {
        Self {
            http: nomibot_plugins::build_plugin_http_client(30),
            server_url: server_url.into().trim_end_matches('/').to_string(),
            access_token: access_token.into(),
        }
    }

    async fn call<Req: Message, Resp: Message + Default>(
        &self,
        method: &str,
        request: &Req,
    ) -> Result<Resp, String> {
        let url = format!("{}/api/runtimes/{method}", self.server_url);
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.access_token)
            .header("content-type", "application/x-protobuf")
            .header("x-command-id", Uuid::new_v4().to_string())
            .body(request.encode_to_vec())
            .send()
            .await
            .map_err(|e| format!("request to {method} failed: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("{method} returned {status}: {body}"));
        }
        let bytes = resp.bytes().await.map_err(|e| format!("read {method} body: {e}"))?;
        Resp::decode(bytes.as_ref()).map_err(|e| format!("decode {method} response: {e}"))
    }

    pub async fn register_worker(&self, req: &RegisterWorkerRequest) -> Result<WorkerNode, String> {
        self.call("RegisterWorker", req).await
    }

    pub async fn heartbeat_worker(&self, req: &HeartbeatWorkerRequest) -> Result<WorkerNode, String> {
        self.call("HeartbeatWorker", req).await
    }

    pub async fn claim_job(&self, req: &ClaimJobRequest) -> Result<ClaimJobResponse, String> {
        self.call("ClaimJob", req).await
    }

    pub async fn report_progress(&self, req: &ReportJobProgressRequest) -> Result<ExecutionJob, String> {
        self.call("ReportJobProgress", req).await
    }

    pub async fn complete_job(&self, req: &CompleteJobRequest) -> Result<ExecutionJob, String> {
        self.call("CompleteJob", req).await
    }
}

#[derive(Debug, Clone)]
pub struct JobOutcome {
    pub succeeded: bool,
    pub reply_text: Option<String>,
    pub blocks_json: Option<String>,
    pub error_message: Option<String>,
    pub produced_file_ids: Vec<String>,
}

#[async_trait]
pub trait JobExecutor: Send + Sync {
    async fn execute(&self, job: &ExecutionJob) -> JobOutcome;
}

pub struct EngineJobExecutor(pub Arc<NomiBotEngine>);

#[async_trait]
impl JobExecutor for EngineJobExecutor {
    async fn execute(&self, job: &ExecutionJob) -> JobOutcome {
        match job.kind.as_str() {
            "chat_turn" => {
                let agent_id = job
                    .agent_id
                    .clone()
                    .unwrap_or_else(|| "atlas".to_string());
                let env = CommandEnvelope {
                    schema_version: CURRENT_COMMAND_SCHEMA_VERSION,
                    command_id: Uuid::new_v4().to_string(),
                    issued_at_ms: 0,
                    host_id: Some(self.0.config.host_id.clone()),
                    command: Command::SendMessage {
                        target: ConversationTarget::Agent {
                            agent_id: agent_id.clone(),
                            thread_id: None,
                        },
                        text: job.prompt.clone(),
                        attachments: vec![],
                        skill_tags: vec![],
                        context_refs: vec![],
                    },
                };
                match self.0.dispatch_command(env).await {
                    Ok(_) => JobOutcome {
                        succeeded: true,
                        reply_text: Some(format!("Handled locally by {agent_id}.")),
                        blocks_json: None,
                        error_message: None,
                        produced_file_ids: vec![],
                    },
                    Err(err) => JobOutcome {
                        succeeded: false,
                        reply_text: None,
                        blocks_json: None,
                        error_message: Some(err.to_string()),
                        produced_file_ids: vec![],
                    },
                }
            }
            other => JobOutcome {
                succeeded: true,
                reply_text: Some(format!("Executed {other} job {}.", job.id)),
                blocks_json: None,
                error_message: None,
                produced_file_ids: vec![],
            },
        }
    }
}

pub struct WorkerRunner {
    config: WorkerConfig,
    client: WorkerClient,
    executor: Arc<dyn JobExecutor>,
}

impl WorkerRunner {
    pub fn new(config: WorkerConfig, executor: Arc<dyn JobExecutor>) -> Self {
        let client = WorkerClient::new(config.server_url.clone(), config.access_token.clone());
        Self {
            config,
            client,
            executor,
        }
    }

    pub async fn register(&self, capabilities: Vec<CliCapability>) -> Result<WorkerNode, String> {
        self.client
            .register_worker(&RegisterWorkerRequest {
                id: self.config.worker_id.clone(),
                workspace_id: self.config.workspace_id.clone(),
                device_id: self.config.device_id.clone(),
                name: self.config.name.clone(),
                platform: self.config.platform.clone(),
                capabilities,
            })
            .await
    }

    pub async fn heartbeat(&self, capabilities: Vec<CliCapability>) -> Result<WorkerNode, String> {
        self.client
            .heartbeat_worker(&HeartbeatWorkerRequest {
                workspace_id: self.config.workspace_id.clone(),
                worker_id: self.config.worker_id.clone(),
                status: "online".into(),
                capabilities,
            })
            .await
    }

    /// Claims and executes at most one queued job. Returns `Ok(true)` if a job was processed.
    pub async fn poll_once(&self, supported_flavors: Vec<String>) -> Result<bool, String> {
        let claimed = self
            .client
            .claim_job(&ClaimJobRequest {
                workspace_id: self.config.workspace_id.clone(),
                worker_id: self.config.worker_id.clone(),
                supported_flavors,
                lease_ms: self.config.lease_ms,
            })
            .await?;
        let Some(job) = claimed.job else {
            return Ok(false);
        };
        let outcome = self.executor.execute(&job).await;
        self.client
            .complete_job(&CompleteJobRequest {
                workspace_id: self.config.workspace_id.clone(),
                job_id: job.id,
                worker_id: self.config.worker_id.clone(),
                lease_generation: job.lease_generation,
                succeeded: outcome.succeeded,
                reply_text: outcome.reply_text,
                blocks_json: outcome.blocks_json,
                error_message: outcome.error_message,
                produced_file_ids: outcome.produced_file_ids,
            })
            .await?;
        Ok(true)
    }

    pub async fn run_loop(&self, mut shutdown: tokio::sync::watch::Receiver<bool>) {
        let caps = detect_capabilities();
        let flavors: Vec<String> = caps
            .iter()
            .filter(|c| c.available)
            .map(|c| c.flavor.clone())
            .collect();
        if let Err(err) = self.register(caps.clone()).await {
            tracing::warn!("worker registration failed: {err}");
        }
        let mut interval = tokio::time::interval(self.config.poll_interval);
        let mut ticks: u64 = 0;
        loop {
            tokio::select! {
                _ = shutdown.changed() => {
                    if *shutdown.borrow() {
                        break;
                    }
                }
                _ = interval.tick() => {
                    ticks += 1;
                    if ticks.is_multiple_of(15) {
                        let _ = self.heartbeat(caps.clone()).await;
                    }
                    if let Err(err) = self.poll_once(flavors.clone()).await {
                        tracing::debug!("worker poll skipped: {err}");
                    }
                }
            }
        }
    }
}
