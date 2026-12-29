use axum::Router;
use axum::body::{Bytes, to_bytes};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use foundation_core::{AppError, Command, RequestContext};
use tower_http::catch_panic::CatchPanicLayer;
use tracing::Instrument;
use uuid::Uuid;

use crate::AppState;

const LARGEST_BODY: usize = 1024 * 1024;

#[derive(Clone, Copy)]
struct RequestId(Uuid);

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(health))
        .route("/api/{feature}/{method}", post(call))
        .with_state(state)
        .fallback(async || AppError::NotFound)
        .method_not_allowed_fallback(async || AppError::NotFound)
        .layer(CatchPanicLayer::custom(|_: Box<dyn std::any::Any + Send>| {
            AppError::Internal(anyhow::anyhow!("a request panicked")).into_response()
        }))
        .layer(middleware::from_fn(identify))
}

/// Gives each request an id that is in its log lines and its answer.
async fn identify(mut request: Request, next: Next) -> Response {
    let id = Uuid::now_v7();
    request.extensions_mut().insert(RequestId(id));
    let span = tracing::info_span!("request", %id, path = request.uri().path());
    let mut response = next.run(request).instrument(span).await;
    if let Ok(value) = HeaderValue::from_str(&id.to_string()) {
        response.headers_mut().insert("x-request-id", value);
    }
    response
}

/// Redis is left out on purpose: the server still works without it.
async fn health(State(state): State<AppState>) -> StatusCode {
    let check = sqlx::query("SELECT 1").execute(&state.db);
    match tokio::time::timeout(std::time::Duration::from_secs(2), check).await {
        Ok(Ok(_)) => StatusCode::OK,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    }
}

async fn call(
    State(state): State<AppState>,
    Path((feature, method)): Path<(String, String)>,
    request: Request,
) -> Result<Response, AppError> {
    let work = async {
        let handler = state.features.get(feature.as_str()).ok_or(AppError::NotFound)?;
        let request_id = request
            .extensions()
            .get::<RequestId>()
            .map_or_else(Uuid::now_v7, |id| id.0);
        let signed_in = match bearer(request.headers()) {
            Some(token) => state.auth.authenticate(token).await?,
            None => None,
        };
        let bypass_maintenance = matches!(
            (feature.as_str(), method.as_str()),
            (
                "admin",
                "Status" | "ListPublicProviders" | "StartOAuth" | "ConfirmOAuth" | "SignInWithOAuth"
            )
        );
        if !bypass_maintenance {
            let maintenance = state.admin.maintenance_public().await?;
            if maintenance.enabled {
                let allowed = match signed_in {
                    Some(person) if feature == "admin" || maintenance.allow_admins => {
                        foundation_auth::is_admin(&state.db, person.user_id).await?
                    }
                    _ => false,
                };
                if !allowed {
                    return Err(AppError::Maintenance(maintenance.message));
                }
            }
        }
        let command_id = command_id(request.headers())?;
        let payload = read(request).await?;
        let command = command_id.map(|id| Command::new(id, &format!("{feature}/{method}"), &payload));
        let ctx = RequestContext {
            request_id,
            signed_in,
            command,
        };
        handler.call(&ctx, &method, &payload).await?.ok_or(AppError::NotFound)
    };
    // Dropping the work rolls back whatever it had open in Postgres.
    let answer = tokio::time::timeout(state.timeout, work).await.unwrap_or_else(|_| {
        tracing::warn!("a request took too long");
        Err(AppError::TryAgain)
    })?;
    Ok(([(header::CONTENT_TYPE, "application/x-protobuf")], answer).into_response())
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}

fn command_id(headers: &HeaderMap) -> Result<Option<Uuid>, AppError> {
    let Some(id) = headers.get("x-command-id") else {
        return Ok(None);
    };
    let id = id.to_str().ok().and_then(|id| id.parse().ok());
    id.map(Some).ok_or(AppError::Invalid {
        key: "invalid_command_id",
        field: None,
    })
}

async fn read(request: Request) -> Result<Bytes, AppError> {
    // The only ways this fails are a body that is too long and a connection that broke off.
    to_bytes(request.into_body(), LARGEST_BODY)
        .await
        .map_err(|_| AppError::TooLarge)
}
