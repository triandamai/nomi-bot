//! Authenticated HTTP + WebSocket remote control gateway for mobile pairing,
//! incoming scoped MCP server (`/mcp`), and strict anti-DNS-rebinding local automation API.

use async_trait::async_trait;
use axum::extract::ws::{Message as WsMessage, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use nomibot_core::*;
use nomibot_plugins::IncomingMcpServer;
use nomibot_storage::{now_ms, Storage};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::sync::broadcast;
use tower_http::cors::{Any, CorsLayer};

#[async_trait]
pub trait GatewayEnginePort: Send + Sync {
    fn host_id(&self) -> String;
    fn host_name(&self) -> String;
    async fn dispatch(&self, env: CommandEnvelope) -> Result<CommandOutcome, CoreError>;
    async fn query(&self, query: SnapshotQuery) -> Result<SnapshotResponse, CoreError>;
    fn subscribe_events(&self) -> broadcast::Receiver<DomainEventEnvelope>;
    fn subscribe_live(&self) -> broadcast::Receiver<LiveNotification>;
    fn events_after(&self, after_seq: u64, limit: u32) -> Vec<DomainEventEnvelope>;
}

#[derive(Clone)]
pub struct GatewayState {
    pub storage: Storage,
    pub engine: Arc<dyn GatewayEnginePort>,
    pub mcp_server: Arc<IncomingMcpServer>,
}

#[derive(Debug, Deserialize)]
pub struct PairRequest {
    pub pairing_code: String,
    pub device_name: String,
    pub platform: String,
}

#[derive(Debug, Serialize)]
pub struct PairResponse {
    pub host_id: String,
    pub host_name: String,
    pub device_id: String,
    pub token: String,
}

#[derive(Debug, Deserialize)]
pub struct EventsWsQuery {
    pub after_seq: Option<u64>,
    pub token: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LiveWsQuery {
    pub conversation_id: Option<String>,
    pub token: Option<String>,
}

pub fn build_gateway_router(state: GatewayState) -> Router {
    let cors = CorsLayer::new().allow_origin(Any).allow_methods(Any).allow_headers(Any);
    Router::new()
        .route("/v1/health", get(health))
        .route("/v1/pair", post(pair_device))
        .route("/v1/command", post(handle_command))
        .route("/v1/query", post(handle_query))
        .route("/v1/events/ws", get(handle_events_ws))
        .route("/v1/live/ws", get(handle_live_ws))
        .route("/mcp", post(handle_incoming_mcp))
        .layer(cors)
        .with_state(state)
}

/// Builds the strict `127.0.0.1` loopback automation router that rejects any `Origin` header
/// or non-loopback `Host` header with `403 Forbidden` (anti-DNS-rebinding).
pub fn build_local_automation_router(state: GatewayState, expected_token: String) -> Router {
    let tok = Arc::new(expected_token);
    Router::new()
        .route("/v1/command", post(move |headers: HeaderMap, State(s): State<GatewayState>, Json(env): Json<CommandEnvelope>| {
            let tok = tok.clone();
            async move {
                if !is_loopback_request_allowed(&headers) {
                    return (StatusCode::FORBIDDEN, Json(json!({"error": "Cross-origin or non-loopback host rejected."}))).into_response();
                }
                if extract_bearer(&headers).as_deref() != Some(tok.as_str()) {
                    return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Invalid local automation token."}))).into_response();
                }
                match s.engine.dispatch(env).await {
                    Ok(out) => (StatusCode::OK, Json(out)).into_response(),
                    Err(err) => error_response(err),
                }
            }
        }))
        .with_state(state)
}

pub fn is_loopback_request_allowed(headers: &HeaderMap) -> bool {
    if headers.contains_key("origin") {
        return false;
    }
    let host = headers.get("host").and_then(|v| v.to_str().ok()).unwrap_or("");
    let host_only = host.split(':').next().unwrap_or("");
    matches!(host_only, "127.0.0.1" | "localhost" | "")
}

async fn health(State(state): State<GatewayState>) -> Json<Value> {
    Json(json!({
        "ok": true,
        "host_id": state.engine.host_id(),
        "host_name": state.engine.host_name(),
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

async fn pair_device(State(state): State<GatewayState>, Json(req): Json<PairRequest>) -> Response {
    let ok = state
        .storage
        .consume_pairing_code(&req.pairing_code, now_ms())
        .unwrap_or(false);
    if !ok {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "Pairing code is invalid or expired."})),
        )
            .into_response();
    }
    let device_id = uuid::Uuid::new_v4().to_string();
    let token = format!("nbd_{}_{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    if let Err(err) = state
        .storage
        .insert_paired_device(&device_id, &req.device_name, &req.platform, &token)
    {
        return error_response(err);
    }
    let _ = state.storage.append_event(DomainEvent::PairingChanged, now_ms());
    (
        StatusCode::OK,
        Json(PairResponse {
            host_id: state.engine.host_id(),
            host_name: state.engine.host_name(),
            device_id,
            token,
        }),
    )
        .into_response()
}

fn verify_bearer(state: &GatewayState, headers: &HeaderMap, query_token: Option<&str>) -> Option<String> {
    let tok = extract_bearer(headers).or_else(|| query_token.map(str::to_owned))?;
    state.storage.verify_device_token(&tok).ok().flatten()
}

fn extract_bearer(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get("authorization")?.to_str().ok()?;
    raw.strip_prefix("Bearer ").or_else(|| raw.strip_prefix("bearer ")).map(str::trim).map(str::to_owned)
}

async fn handle_command(
    State(state): State<GatewayState>,
    headers: HeaderMap,
    Json(env): Json<CommandEnvelope>,
) -> Response {
    if verify_bearer(&state, &headers, None).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Device is not authorized."}))).into_response();
    }
    match state.engine.dispatch(env).await {
        Ok(outcome) => (StatusCode::OK, Json(outcome)).into_response(),
        Err(err) => error_response(err),
    }
}

async fn handle_query(
    State(state): State<GatewayState>,
    headers: HeaderMap,
    Json(query): Json<SnapshotQuery>,
) -> Response {
    if verify_bearer(&state, &headers, None).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Device is not authorized."}))).into_response();
    }
    match state.engine.query(query).await {
        Ok(snap) => (StatusCode::OK, Json(snap)).into_response(),
        Err(err) => error_response(err),
    }
}

async fn handle_events_ws(
    State(state): State<GatewayState>,
    headers: HeaderMap,
    Query(q): Query<EventsWsQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    if verify_bearer(&state, &headers, q.token.as_deref()).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized WebSocket."}))).into_response();
    }
    let after = q.after_seq.unwrap_or(0);
    ws.on_upgrade(move |socket| serve_events_ws(socket, state, after))
}

async fn serve_events_ws(socket: WebSocket, state: GatewayState, after_seq: u64) {
    let (mut sender, mut receiver) = socket.split();
    for env in state.engine.events_after(after_seq, 250) {
        if let Ok(txt) = serde_json::to_string(&env) {
            if sender.send(WsMessage::Text(txt.into())).await.is_err() {
                return;
            }
        }
    }
    let mut rx = state.engine.subscribe_events();
    loop {
        tokio::select! {
            evt = rx.recv() => match evt {
                Ok(env) => {
                    if let Ok(txt) = serde_json::to_string(&env) {
                        if sender.send(WsMessage::Text(txt.into())).await.is_err() {
                            break;
                        }
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let resync = DomainEventEnvelope {
                        schema_version: CURRENT_EVENT_SCHEMA_VERSION,
                        event_id: None,
                        correlation_id: None,
                        causation_id: None,
                        seq: state.storage.latest_seq().unwrap_or(0),
                        timestamp_ms: now_ms(),
                        event: DomainEvent::ResyncRequired { reason: "Event stream lagged.".into() },
                    };
                    if let Ok(txt) = serde_json::to_string(&resync) {
                        let _ = sender.send(WsMessage::Text(txt.into())).await;
                    }
                }
                Err(broadcast::error::RecvError::Closed) => break,
            },
            incoming = receiver.next() => {
                match incoming {
                    Some(Ok(WsMessage::Close(_))) | None => break,
                    Some(Ok(WsMessage::Ping(p))) => { let _ = sender.send(WsMessage::Pong(p)).await; }
                    _ => {}
                }
            }
        }
    }
}

async fn handle_live_ws(
    State(state): State<GatewayState>,
    headers: HeaderMap,
    Query(q): Query<LiveWsQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    if verify_bearer(&state, &headers, q.token.as_deref()).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Unauthorized WebSocket."}))).into_response();
    }
    let filter_conv = q.conversation_id;
    ws.on_upgrade(move |socket| serve_live_ws(socket, state, filter_conv))
}

async fn serve_live_ws(socket: WebSocket, state: GatewayState, filter_conv: Option<String>) {
    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.engine.subscribe_live();
    loop {
        tokio::select! {
            evt = rx.recv() => match evt {
                Ok(note) => {
                    if let Some(ref target) = filter_conv {
                        let matches = match &note {
                            LiveNotification::AgentPhaseChanged { conversation_id, .. }
                            | LiveNotification::TextDelta { conversation_id, .. }
                            | LiveNotification::ThinkingDelta { conversation_id, .. }
                            | LiveNotification::SubagentUpdated { conversation_id, .. } => conversation_id == target,
                            _ => true,
                        };
                        if !matches {
                            continue;
                        }
                    }
                    if let Ok(txt) = serde_json::to_string(&note) {
                        if sender.send(WsMessage::Text(txt.into())).await.is_err() {
                            break;
                        }
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            },
            incoming = receiver.next() => {
                match incoming {
                    Some(Ok(WsMessage::Close(_))) | None => break,
                    Some(Ok(WsMessage::Ping(p))) => { let _ = sender.send(WsMessage::Pong(p)).await; }
                    _ => {}
                }
            }
        }
    }
}

async fn handle_incoming_mcp(
    State(state): State<GatewayState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let Some(token) = extract_bearer(&headers) else {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Missing MCP grant token."}))).into_response();
    };
    let Some(grant) = state.mcp_server.authenticate_grant(&token) else {
        return (StatusCode::FORBIDDEN, Json(json!({"error": "MCP grant is invalid, revoked, or over quota."}))).into_response();
    };
    let reply = state.mcp_server.handle_json_rpc(&grant, &body);
    (StatusCode::OK, Json(reply)).into_response()
}

fn error_response(err: CoreError) -> Response {
    let status = match err {
        CoreError::Validation { .. } => StatusCode::BAD_REQUEST,
        CoreError::NotFound { .. } => StatusCode::NOT_FOUND,
        CoreError::PermissionDenied { .. } => StatusCode::FORBIDDEN,
        CoreError::Conflict { .. } => StatusCode::CONFLICT,
        CoreError::RateLimited { .. } => StatusCode::TOO_MANY_REQUESTS,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (status, Json(err)).into_response()
}
