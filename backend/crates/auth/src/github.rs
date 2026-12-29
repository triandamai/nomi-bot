//! Signing in with GitHub, implementing [`AuthProvider`].

use std::sync::{PoisonError, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use foundation_core::config::GitHub as Settings;
use foundation_core::{AppError, Redis, http_client};
use reqwest::header::{ACCEPT, AUTHORIZATION, USER_AGENT};
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::google::is_challenge;
use crate::provider::{AuthProvider, ExternalIdentity, ProviderKind};

const LIFETIME: Duration = Duration::from_secs(2 * 60);

pub struct GitHub {
    settings: RwLock<Option<Settings>>,
    http: Client,
    redis: Redis,
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: Option<String>,
}

#[derive(Deserialize)]
struct GitHubUser {
    id: u64,
    login: String,
    name: Option<String>,
    email: Option<String>,
}

#[derive(Deserialize)]
struct GitHubEmail {
    email: String,
    primary: bool,
    verified: bool,
}

fn failed() -> AppError {
    AppError::Conflict("github_failed")
}

impl GitHub {
    pub fn new(settings: Option<Settings>, redis: Redis) -> anyhow::Result<Self> {
        let http = http_client(Duration::from_secs(10))?;
        if let Some(settings) = &settings {
            Url::parse(&settings.auth_url)?;
            Url::parse(&settings.token_url)?;
            Url::parse(&settings.api_url)?;
        }
        Ok(Self {
            settings: RwLock::new(settings),
            http,
            redis,
        })
    }

    fn current(&self) -> Result<Settings, AppError> {
        self.settings
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .ok_or(AppError::NotFound)
    }

    fn callback(settings: &Settings) -> String {
        format!("{}/github/callback", settings.website_url)
    }

    fn key(&self, code: &str) -> String {
        self.redis.key(&format!("github:{}", hex::encode(Sha256::digest(code))))
    }
}

#[async_trait]
impl AuthProvider for GitHub {
    fn id(&self) -> &'static str {
        "github"
    }

    fn display_name(&self) -> &'static str {
        "GitHub"
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::OAuth
    }

    fn is_configured(&self) -> bool {
        self.settings
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(|s| !s.client_id.is_empty() && !s.client_secret.is_empty() && !s.website_url.is_empty())
    }

    fn page(&self) -> Option<String> {
        self.current().ok().map(|s| format!("{}/github", s.website_url))
    }

    fn public_config(&self) -> Value {
        match self.current() {
            Ok(s) => json!({
                "client_id": s.client_id,
                "has_client_secret": !s.client_secret.is_empty(),
                "website_url": s.website_url,
                "auth_url": s.auth_url,
                "token_url": s.token_url,
                "api_url": s.api_url,
            }),
            Err(_) => json!({}),
        }
    }

    fn apply_runtime_config(&self, config: &Value) -> Result<(), AppError> {
        let Some(obj) = config.as_object() else {
            return Err(AppError::invalid("invalid_config", "config"));
        };
        if obj.is_empty() {
            return Ok(());
        }
        let mut guard = self.settings.write().unwrap_or_else(PoisonError::into_inner);
        let base = guard.clone().unwrap_or(Settings {
            client_id: String::new(),
            client_secret: String::new(),
            website_url: String::new(),
            auth_url: "https://github.com/login/oauth/authorize".into(),
            token_url: "https://github.com/login/oauth/access_token".into(),
            api_url: "https://api.github.com".into(),
        });
        let pick = |key: &str, fallback: String| {
            obj.get(key)
                .and_then(Value::as_str)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or(fallback)
        };
        let auth_url = pick("auth_url", base.auth_url);
        let token_url = pick("token_url", base.token_url);
        let api_url = pick("api_url", base.api_url).trim_end_matches('/').to_owned();
        Url::parse(&auth_url).map_err(|_| AppError::invalid("invalid_url", "auth_url"))?;
        Url::parse(&token_url).map_err(|_| AppError::invalid("invalid_url", "token_url"))?;
        Url::parse(&api_url).map_err(|_| AppError::invalid("invalid_url", "api_url"))?;
        *guard = Some(Settings {
            client_id: pick("client_id", base.client_id),
            client_secret: pick("client_secret", base.client_secret),
            website_url: pick("website_url", base.website_url).trim_end_matches('/').to_owned(),
            auth_url,
            token_url,
            api_url,
        });
        Ok(())
    }

    fn start_oauth(&self, state: &str, challenge: &str) -> Result<String, AppError> {
        let settings = self.current()?;
        if state.is_empty() || state.len() > 200 || !is_challenge(challenge) {
            return Err(failed());
        }
        let callback = Self::callback(&settings);
        let query = [
            ("client_id", settings.client_id.as_str()),
            ("redirect_uri", &callback),
            ("scope", "read:user user:email"),
            ("state", state),
        ];
        let url = Url::parse_with_params(&settings.auth_url, query);
        Ok(url.map_err(|error| AppError::Internal(error.into()))?.into())
    }

    async fn identify_oauth(&self, code: &str, _verifier: &str) -> Result<ExternalIdentity, AppError> {
        let settings = self.current()?;
        let callback = Self::callback(&settings);
        let unreachable = |error: reqwest::Error| {
            tracing::error!(error = %error.without_url(), "GitHub can't be reached");
            AppError::TryAgain
        };
        let form = [
            ("client_id", settings.client_id.as_str()),
            ("client_secret", settings.client_secret.as_str()),
            ("code", code),
            ("redirect_uri", &callback),
        ];
        let answer = self
            .http
            .post(&settings.token_url)
            .header(ACCEPT, "application/json")
            .form(&form)
            .send()
            .await
            .map_err(unreachable)?;
        if answer.status().is_server_error() {
            return Err(AppError::TryAgain);
        }
        if !answer.status().is_success() {
            return Err(failed());
        }
        let token_reply: TokenReply = answer.json().await.map_err(|_| failed())?;
        let access_token = token_reply.access_token.filter(|t| !t.is_empty()).ok_or_else(failed)?;
        let bearer = format!("Bearer {access_token}");

        let user_resp = self
            .http
            .get(format!("{}/user", settings.api_url))
            .header(AUTHORIZATION, &bearer)
            .header(USER_AGENT, "app-foundation")
            .header(ACCEPT, "application/vnd.github+json")
            .send()
            .await
            .map_err(unreachable)?;
        if user_resp.status().is_server_error() {
            return Err(AppError::TryAgain);
        }
        if !user_resp.status().is_success() {
            return Err(failed());
        }
        let gh_user: GitHubUser = user_resp.json().await.map_err(|_| failed())?;

        // Fetch verified primary email from /user/emails so we only trust verified addresses.
        let emails_resp = self
            .http
            .get(format!("{}/user/emails", settings.api_url))
            .header(AUTHORIZATION, &bearer)
            .header(USER_AGENT, "app-foundation")
            .header(ACCEPT, "application/vnd.github+json")
            .send()
            .await
            .map_err(unreachable)?;
        let verified_email = if emails_resp.status().is_success() {
            let emails: Vec<GitHubEmail> = emails_resp.json().await.unwrap_or_default();
            emails
                .iter()
                .find(|e| e.primary && e.verified)
                .or_else(|| emails.iter().find(|e| e.verified))
                .map(|e| e.email.to_lowercase())
        } else {
            gh_user.email.map(|e| e.to_lowercase())
        };

        Ok(ExternalIdentity {
            provider: "github",
            subject: gh_user.id.to_string(),
            name: gh_user.name.filter(|n| !n.trim().is_empty()).or(Some(gh_user.login)),
            email: verified_email,
        })
    }

    async fn confirm_oauth(&self, user_id: Uuid, challenge: &str) -> Result<String, AppError> {
        let code = hex::encode(rand::random::<[u8; 32]>());
        let (key, value) = (self.key(&code), format!("{user_id} {challenge}"));
        self.redis
            .run(async |redis| {
                redis::cmd("SET")
                    .arg(&key)
                    .arg(&value)
                    .arg("EX")
                    .arg(LIFETIME.as_secs())
                    .query_async::<()>(redis)
                    .await
            })
            .await?;
        Ok(code)
    }

    async fn take_oauth(&self, code: &str, verifier: &str) -> Result<Uuid, AppError> {
        let key = self.key(code);
        let found: Option<String> = self
            .redis
            .run(async |redis| redis::cmd("GETDEL").arg(&key).query_async(redis).await)
            .await?;
        let found = found.ok_or_else(failed)?;
        let (user_id, challenge) = found.split_once(' ').ok_or_else(failed)?;
        if URL_SAFE_NO_PAD.encode(Sha256::digest(verifier)) != challenge {
            return Err(failed());
        }
        user_id.parse().map_err(|_| failed())
    }
}
