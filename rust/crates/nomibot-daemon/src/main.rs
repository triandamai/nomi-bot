use nomibot_core::{Command, CommandEnvelope, CommandResult};
use nomibot_engine::{EngineConfig, EngineGatewayAdapter, NomiBotEngine};
use nomibot_host_gateway::{build_gateway_router, GatewayState};
use nomibot_plugins::KeyringSecretStore;
use std::path::PathBuf;
use std::sync::Arc;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env().add_directive("info".parse().unwrap()))
        .init();

    let mut cfg = EngineConfig::default_desktop();
    let mut print_code = false;
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => {
                if let Some(v) = args.get(i + 1) {
                    cfg.data_dir = PathBuf::from(v);
                    i += 1;
                }
            }
            "--bind" => {
                if let Some(v) = args.get(i + 1) {
                    cfg.listen_addr = v.clone();
                    i += 1;
                }
            }
            "--host-name" => {
                if let Some(v) = args.get(i + 1) {
                    cfg.host_name = v.clone();
                    i += 1;
                }
            }
            "--print-pairing-code" => print_code = true,
            _ => {}
        }
        i += 1;
    }

    let secrets = KeyringSecretStore::for_data_dir(&cfg.data_dir);
    let engine = NomiBotEngine::open(cfg.clone(), secrets).expect("failed to start NomiBot engine");

    if print_code {
        let out = engine
            .dispatch_command(CommandEnvelope {
                schema_version: 1,
                command_id: "boot-pair".into(),
                issued_at_ms: 0,
                host_id: None,
                command: Command::GeneratePairingToken { label: Some("CLI".into()) },
            })
            .await
            .expect("failed to generate pairing code");
        if let CommandResult::PairingCode { code, .. } = out.result {
            println!("Pairing code (valid 10m): {code}");
        }
    }

    engine.start_background_work(2);

    let state = GatewayState {
        storage: engine.storage.clone(),
        engine: Arc::new(EngineGatewayAdapter(engine.clone())),
        mcp_server: engine.mcp_server.clone(),
    };
    let app = build_gateway_router(state);
    let listener = tokio::net::TcpListener::bind(&cfg.listen_addr)
        .await
        .expect("failed to bind gateway port");
    tracing::info!("nomibot-daemon listening on http://{}", cfg.listen_addr);
    axum::serve(listener, app).await.expect("server error");
}
