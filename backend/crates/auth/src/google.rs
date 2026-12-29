//! Signing in with Google, through the website for every kind of device.
//!
//! 1. The website sends someone to Google and gets a code back. A cookie ties the two together.
//! 2. The server swaps that code for who it is, and gives a code of its own.
//! 3. The device swaps ours for a session, with a verifier that never left it. So the code is
//!    worthless to whoever sees it, and a link someone else made can't sign them in.

use std::sync::{PoisonError, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use foundation_core::config::Google as Settings;
use foundation_core::{AppError, Redis, http_client};
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::provider::{AuthProvider, ExternalIdentity, ProviderKind};

const LIFETIME: Duration = Duration::from_secs(2 * 60);
const ISSUERS: &[&str] = &["https://accounts.google.com", "accounts.google.com"];
/// Base64url of a SHA-256.
const CHALLENGE_LENGTH: usize = 43;

pub struct Google {
    settings: RwLock<Option<Settings>>,
    http: Client,
    redis: Redis,
}

#[derive(Deserialize)]
struct Tokens {
    id_token: String,
}

#[derive(Deserialize)]
struct Claims {
    iss: String,
    aud: String,
    exp: i64,
    sub: String,
    email: Option<String>,
    #[serde(default)]
    email_verified: bool,
    /// The organisation that runs the address, when Google hosts it.
    hd: Option<String>,
    name: Option<String>,
}

pub struct Identity {
    pub google_id: String,
    pub name: Option<String>,
    /// Only when it is certain to be theirs today. For an address at another provider, Google only
    /// knows that they could read its mail once.
    pub email: Option<String>,
}

fn failed() -> AppError {
    AppError::Conflict("google_failed")
}

pub(crate) fn is_challenge(text: &str) -> bool {
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
    text.len() == CHALLENGE_LENGTH && text.bytes().all(allowed)
}

fn read(id_token: &str, client_id: &str, now: i64) -> Option<Identity> {
    let claims = URL_SAFE_NO_PAD.decode(id_token.split('.').nth(1)?).ok()?;
    let claims: Claims = serde_json::from_slice(&claims).ok()?;
    let ours = ISSUERS.contains(&claims.iss.as_str()) && claims.aud == client_id && claims.exp > now;
    if !ours || claims.sub.is_empty() {
        return None;
    }
    let certain = |email: &String| claims.email_verified && (claims.hd.is_some() || email.ends_with("@gmail.com"));
    Some(Identity {
        google_id: claims.sub,
        name: claims.name,
        email: claims.email.map(|email| email.to_lowercase()).filter(certain),
    })
}

impl Google {
    pub fn new(settings: Option<Settings>, redis: Redis) -> anyhow::Result<Self> {
        let http = http_client(Duration::from_secs(10))?;
        if let Some(settings) = &settings {
            Url::parse(&settings.auth_url)?;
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
        format!("{}/google/callback", settings.website_url)
    }

    fn key(&self, code: &str) -> String {
        self.redis.key(&format!("google:{}", hex::encode(Sha256::digest(code))))
    }
}

#[async_trait]
impl AuthProvider for Google {
    fn id(&self) -> &'static str {
        "google"
    }

    fn display_name(&self) -> &'static str {
        "Google"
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
        self.current().ok().map(|s| format!("{}/google", s.website_url))
    }

    fn public_config(&self) -> Value {
        match self.current() {
            Ok(s) => json!({
                "client_id": s.client_id,
                "has_client_secret": !s.client_secret.is_empty(),
                "website_url": s.website_url,
                "auth_url": s.auth_url,
                "token_url": s.token_url,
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
            auth_url: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token_url: "https://oauth2.googleapis.com/token".into(),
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
        Url::parse(&auth_url).map_err(|_| AppError::invalid("invalid_url", "auth_url"))?;
        Url::parse(&token_url).map_err(|_| AppError::invalid("invalid_url", "token_url"))?;
        *guard = Some(Settings {
            client_id: pick("client_id", base.client_id),
            client_secret: pick("client_secret", base.client_secret),
            website_url: pick("website_url", base.website_url).trim_end_matches('/').to_owned(),
            auth_url,
            token_url,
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
            ("response_type", "code"),
            ("scope", "openid email profile"),
            ("prompt", "select_account"),
            ("state", state),
            ("code_challenge", challenge),
            ("code_challenge_method", "S256"),
        ];
        let url = Url::parse_with_params(&settings.auth_url, query);
        Ok(url.map_err(|error| AppError::Internal(error.into()))?.into())
    }

    async fn identify_oauth(&self, code: &str, verifier: &str) -> Result<ExternalIdentity, AppError> {
        let settings = self.current()?;
        let callback = Self::callback(&settings);
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", verifier),
            ("client_id", &settings.client_id),
            ("client_secret", &settings.client_secret),
            ("redirect_uri", &callback),
        ];
        let unreachable = |error: reqwest::Error| {
            tracing::error!(error = %error.without_url(), "Google can't be reached");
            AppError::TryAgain
        };
        let answer = self
            .http
            .post(&settings.token_url)
            .form(&form)
            .send()
            .await
            .map_err(unreachable)?;
        let status = answer.status();
        if status.is_server_error() {
            tracing::error!(%status, "Google has a problem");
            return Err(AppError::TryAgain);
        }
        if !status.is_success() {
            // A wrong key looks the same as an old code, so this is worth a look when it repeats.
            tracing::warn!(%status, "Google refused a code");
            return Err(failed());
        }
        let body = answer.bytes().await.map_err(unreachable)?;
        // Its signature needs no check: the token came straight from Google, over TLS.
        let tokens: Tokens = serde_json::from_slice(&body).map_err(|error| AppError::Internal(error.into()))?;
        let now = jsonwebtoken::get_current_timestamp() as i64;
        let identity = read(&tokens.id_token, &settings.client_id, now).ok_or_else(failed)?;
        Ok(ExternalIdentity {
            provider: "google",
            subject: identity.google_id,
            name: identity.name,
            email: identity.email,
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

/// Refuses what isn't a challenge before anything else happens.
pub fn check_challenge(challenge: &str) -> Result<(), AppError> {
    if is_challenge(challenge) { Ok(()) } else { Err(failed()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn token(change: Value) -> String {
        let mut claims = json!({
            "iss": "https://accounts.google.com", "aud": "us", "exp": 1_000, "sub": "7",
            "email": "Ayu@Gmail.com", "email_verified": true, "name": "Ayu",
        });
        let changes = change.as_object().unwrap().clone();
        claims.as_object_mut().unwrap().extend(changes);
        format!("e30.{}.signature", URL_SAFE_NO_PAD.encode(claims.to_string()))
    }

    #[test]
    fn only_a_token_for_us_from_google_that_has_not_ended_counts() {
        let identity = read(&token(json!({})), "us", 999).unwrap();
        assert_eq!(identity.google_id, "7");
        assert_eq!(identity.email.unwrap(), "ayu@gmail.com");
        assert!(read(&token(json!({})), "us", 1_000).is_none());
        for wrong in [
            json!({"aud": "them"}),
            json!({"iss": "https://evil.example"}),
            json!({"sub": ""}),
        ] {
            assert!(read(&token(wrong.clone()), "us", 999).is_none(), "{wrong}");
        }
        assert!(read("nonsense", "us", 999).is_none());
    }

    #[test]
    fn an_address_counts_only_when_google_runs_it() {
        let email = |change| read(&token(change), "us", 999).unwrap().email;
        assert!(email(json!({"email": "ayu@toko.example", "hd": "toko.example"})).is_some());
        assert!(email(json!({"email": "ayu@toko.example"})).is_none());
        assert!(email(json!({"email_verified": false})).is_none());
        assert!(email(json!({"email": null})).is_none());
    }
}
