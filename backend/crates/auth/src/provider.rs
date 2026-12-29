//! Dynamic authentication provider trait and registry.
//!
//! Every sign-in method (email+password, email code, Google, GitHub, or any future provider)
//! implements [`AuthProvider`] and registers in [`AuthRegistry`]. Admins can enable/disable
//! any registered provider or update its runtime configuration without restarting the server.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use foundation_core::{AppError, Limiter};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::codes::Codes;
use crate::passwords;

const WRONG_PASSWORDS: u32 = 10;
const WRONG_PASSWORD_WINDOW: Duration = Duration::from_secs(15 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Credentials,
    OAuth,
}

#[derive(Clone, Debug)]
pub struct ExternalIdentity {
    pub provider: &'static str,
    pub subject: String,
    pub name: Option<String>,
    pub email: Option<String>,
}

pub enum Credentials<'a> {
    EmailPassword { email: &'a str, password: &'a str },
    EmailCode { email: &'a str, code: &'a str },
}

pub struct ProviderContext<'a> {
    pub db: &'a PgPool,
    pub limiter: &'a Limiter,
    pub codes: &'a Codes,
}

/// Outcome of credential authentication. `EmailCode` returns a consumed code token that
/// the caller marks used inside the sign-in transaction.
pub struct AuthOutcome {
    pub user_id: Uuid,
    pub used_code: Option<crate::codes::RightCode>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProviderSummary {
    pub id: &'static str,
    pub display_name: &'static str,
    pub kind: ProviderKind,
    pub configured: bool,
    pub enabled: bool,
    pub page: Option<String>,
    pub config: Value,
}

#[async_trait]
pub trait AuthProvider: Send + Sync {
    /// Stable unique identifier, e.g. `"email_password"`, `"email_code"`, `"google"`, `"github"`.
    fn id(&self) -> &'static str;

    fn display_name(&self) -> &'static str;

    fn kind(&self) -> ProviderKind;

    /// Whether the provider has the settings/credentials it needs to run.
    fn is_configured(&self) -> bool {
        true
    }

    /// Public sign-in entry page for OAuth providers (e.g. `https://app.example.com/google`).
    fn page(&self) -> Option<String> {
        None
    }

    /// Redacted configuration safe to display in the admin panel. Never include secrets.
    fn public_config(&self) -> Value {
        json!({})
    }

    /// Applies configuration persisted by an admin at runtime.
    fn apply_runtime_config(&self, _config: &Value) -> Result<(), AppError> {
        Ok(())
    }

    /// Direct credential authentication (email+password, email code, etc.).
    async fn authenticate(
        &self,
        _ctx: &ProviderContext<'_>,
        _credentials: Credentials<'_>,
    ) -> Result<AuthOutcome, AppError> {
        Err(AppError::NotFound)
    }

    /// Step 1 of OAuth: build the external authorization URL.
    fn start_oauth(&self, _state: &str, _challenge: &str) -> Result<String, AppError> {
        Err(AppError::NotFound)
    }

    /// Step 2 of OAuth: exchange the external authorization code for a verified identity.
    async fn identify_oauth(&self, _code: &str, _verifier: &str) -> Result<ExternalIdentity, AppError> {
        Err(AppError::NotFound)
    }

    /// Step 3 of OAuth: issue a short-lived one-time code tied to the client's PKCE challenge.
    async fn confirm_oauth(&self, _user_id: Uuid, _challenge: &str) -> Result<String, AppError> {
        Err(AppError::NotFound)
    }

    /// Step 4 of OAuth: consume the one-time code with the PKCE verifier and return the user id.
    async fn take_oauth(&self, _code: &str, _verifier: &str) -> Result<Uuid, AppError> {
        Err(AppError::NotFound)
    }
}

/// Built-in email + password provider.
pub struct EmailPasswordProvider;

#[async_trait]
impl AuthProvider for EmailPasswordProvider {
    fn id(&self) -> &'static str {
        "email_password"
    }

    fn display_name(&self) -> &'static str {
        "Email & Password"
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::Credentials
    }

    async fn authenticate(
        &self,
        ctx: &ProviderContext<'_>,
        credentials: Credentials<'_>,
    ) -> Result<AuthOutcome, AppError> {
        let Credentials::EmailPassword { email, password } = credentials else {
            return Err(AppError::invalid("invalid_credentials", "password"));
        };
        let limit = format!("password:{}", hex::encode(Sha256::digest(email)));
        match ctx.limiter.hit(&limit, WRONG_PASSWORDS, WRONG_PASSWORD_WINDOW).await {
            // Without Redis people can still sign in; hashing is slow enough to hold back guessing.
            Ok(()) | Err(AppError::TryAgain) => {}
            Err(error) => return Err(error),
        }
        let found: Option<(Uuid, Option<String>)> =
            sqlx::query_as("SELECT id, password_hash FROM users WHERE email = $1")
                .bind(email)
                .fetch_optional(ctx.db)
                .await?;
        let (user_id, hash) = found.map_or((None, None), |(id, hash)| (Some(id), hash));
        let right = passwords::verify(password, hash).await?;
        let (true, Some(user_id)) = (right, user_id) else {
            return Err(AppError::invalid("wrong_credentials", "password"));
        };
        let _ = ctx.limiter.forget(&limit).await;
        Ok(AuthOutcome {
            user_id,
            used_code: None,
        })
    }
}

/// Built-in emailed one-time sign-in code provider.
pub struct EmailCodeProvider;

#[async_trait]
impl AuthProvider for EmailCodeProvider {
    fn id(&self) -> &'static str {
        "email_code"
    }

    fn display_name(&self) -> &'static str {
        "Email Code"
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::Credentials
    }

    async fn authenticate(
        &self,
        ctx: &ProviderContext<'_>,
        credentials: Credentials<'_>,
    ) -> Result<AuthOutcome, AppError> {
        let Credentials::EmailCode { email, code } = credentials else {
            return Err(AppError::invalid("invalid_credentials", "code"));
        };
        let valid = ctx.codes.check(email, code).await?;
        let user_id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
            .bind(email)
            .fetch_optional(ctx.db)
            .await?;
        let user_id = user_id.ok_or(AppError::Conflict("no_account"))?;
        Ok(AuthOutcome {
            user_id,
            used_code: Some(valid),
        })
    }
}

/// Holds every registered [`AuthProvider`] and coordinates live DB-backed enable/disable + config.
#[derive(Default)]
pub struct AuthRegistry {
    order: Vec<&'static str>,
    providers: HashMap<&'static str, Arc<dyn AuthProvider>>,
}

impl AuthRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, provider: Arc<dyn AuthProvider>) {
        let id = provider.id();
        if !self.providers.contains_key(id) {
            self.order.push(id);
        }
        self.providers.insert(id, provider);
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn AuthProvider>> {
        self.providers.get(id).cloned()
    }

    /// Loads any admin-saved provider configs from Postgres into the registered providers.
    pub async fn sync_from_db(&self, db: &PgPool) -> Result<(), AppError> {
        let rows: Vec<(String, Value)> =
            sqlx::query_as("SELECT provider, config FROM auth_provider_configs WHERE config != '{}'::jsonb")
                .fetch_all(db)
                .await?;
        for (id, config) in rows {
            if let Some(provider) = self.providers.get(id.as_str()) {
                let _ = provider.apply_runtime_config(&config);
            }
        }
        Ok(())
    }

    pub async fn is_enabled(&self, db: &PgPool, id: &str) -> Result<bool, AppError> {
        let row: Option<bool> = sqlx::query_scalar("SELECT enabled FROM auth_provider_configs WHERE provider = $1")
            .bind(id)
            .fetch_optional(db)
            .await?;
        Ok(row.unwrap_or(true))
    }

    /// Ensures the provider exists, is enabled in Postgres, and is configured.
    pub async fn require_enabled(&self, db: &PgPool, id: &str) -> Result<Arc<dyn AuthProvider>, AppError> {
        let provider = self.providers.get(id).cloned().ok_or(AppError::NotFound)?;
        let row: Option<(bool, Value)> =
            sqlx::query_as("SELECT enabled, config FROM auth_provider_configs WHERE provider = $1")
                .bind(id)
                .fetch_optional(db)
                .await?;
        if let Some((enabled, config)) = row {
            if !enabled {
                return Err(AppError::Conflict("provider_disabled"));
            }
            if config.as_object().is_some_and(|map| !map.is_empty()) {
                provider.apply_runtime_config(&config)?;
            }
        }
        if !provider.is_configured() {
            return Err(AppError::NotFound);
        }
        Ok(provider)
    }

    pub async fn list(&self, db: &PgPool) -> Result<Vec<ProviderSummary>, AppError> {
        let rows: Vec<(String, bool, Value)> =
            sqlx::query_as("SELECT provider, enabled, config FROM auth_provider_configs")
                .fetch_all(db)
                .await?;
        let by_id: HashMap<String, (bool, Value)> = rows.into_iter().map(|(p, e, c)| (p, (e, c))).collect();
        let mut out = Vec::with_capacity(self.order.len());
        for &id in &self.order {
            let provider = &self.providers[id];
            let enabled = match by_id.get(id) {
                Some((enabled, config)) => {
                    if config.as_object().is_some_and(|map| !map.is_empty()) {
                        let _ = provider.apply_runtime_config(config);
                    }
                    *enabled
                }
                None => true,
            };
            out.push(ProviderSummary {
                id: provider.id(),
                display_name: provider.display_name(),
                kind: provider.kind(),
                configured: provider.is_configured(),
                enabled,
                page: if enabled && provider.is_configured() {
                    provider.page()
                } else {
                    None
                },
                config: provider.public_config(),
            });
        }
        Ok(out)
    }

    pub async fn update_provider(
        &self,
        db: &PgPool,
        id: &str,
        enabled: bool,
        config: Option<Value>,
        updated_by: Uuid,
    ) -> Result<ProviderSummary, AppError> {
        let provider = self.providers.get(id).cloned().ok_or(AppError::NotFound)?;
        let merged_config = match config {
            Some(new_cfg) => {
                if !new_cfg.is_object() {
                    return Err(AppError::invalid("invalid_config", "config"));
                }
                provider.apply_runtime_config(&new_cfg)?;
                new_cfg
            }
            None => {
                let existing: Option<Value> =
                    sqlx::query_scalar("SELECT config FROM auth_provider_configs WHERE provider = $1")
                        .bind(id)
                        .fetch_optional(db)
                        .await?;
                existing.unwrap_or_else(|| json!({}))
            }
        };
        sqlx::query(
            "INSERT INTO auth_provider_configs (provider, enabled, config, updated_at, updated_by)
             VALUES ($1, $2, $3, now(), $4)
             ON CONFLICT (provider) DO UPDATE
             SET enabled = excluded.enabled,
                 config = excluded.config,
                 updated_at = now(),
                 updated_by = excluded.updated_by",
        )
        .bind(id)
        .bind(enabled)
        .bind(&merged_config)
        .bind(updated_by)
        .execute(db)
        .await?;
        Ok(ProviderSummary {
            id: provider.id(),
            display_name: provider.display_name(),
            kind: provider.kind(),
            configured: provider.is_configured(),
            enabled,
            page: if enabled && provider.is_configured() {
                provider.page()
            } else {
                None
            },
            config: provider.public_config(),
        })
    }
}
