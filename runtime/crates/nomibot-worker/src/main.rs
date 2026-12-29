use nomibot_engine::{EngineConfig, NomiBotEngine};
use nomibot_plugins::KeyringSecretStore;
use nomibot_worker::{EngineJobExecutor, WorkerConfig, WorkerRunner};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("info".parse().expect("log directive")),
        )
        .init();

    let server_url =
        std::env::var("NOMIBOT_SERVER_URL").unwrap_or_else(|_| "http://127.0.0.1:8090".into());
    let access_token = std::env::var("NOMIBOT_WORKER_TOKEN").unwrap_or_default();
    let workspace_id = std::env::var("NOMIBOT_WORKSPACE_ID").unwrap_or_default();
    let data_dir = std::env::var("NOMIBOT_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| EngineConfig::default_desktop().data_dir);
    let name = std::env::var("NOMIBOT_WORKER_NAME").unwrap_or_else(|_| "NomiBot Worker".into());

    if access_token.is_empty() || workspace_id.is_empty() {
        eprintln!("Set NOMIBOT_WORKER_TOKEN and NOMIBOT_WORKSPACE_ID before starting nomibot-worker.");
        std::process::exit(2);
    }

    let mut cfg = EngineConfig::default_desktop();
    cfg.data_dir = data_dir;
    let secrets = KeyringSecretStore::for_data_dir(&cfg.data_dir);
    let engine = NomiBotEngine::open(cfg, secrets).expect("open NomiBot runtime engine");
    let worker_cfg = WorkerConfig {
        server_url,
        access_token,
        workspace_id,
        worker_id: uuid::Uuid::new_v4().to_string(),
        device_id: format!("worker-{}", std::env::consts::OS),
        name,
        platform: std::env::consts::OS.to_string(),
        lease_ms: 60_000,
        poll_interval: Duration::from_secs(2),
    };
    let runner = WorkerRunner::new(worker_cfg, Arc::new(EngineJobExecutor(engine)));
    let (tx, rx) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        let _ = tx.send(true);
    });
    tracing::info!("nomibot-worker started");
    runner.run_loop(rx).await;
}
