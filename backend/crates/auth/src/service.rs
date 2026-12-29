use std::sync::Arc;

use async_trait::async_trait;
use foundation_core::{AppError, Authenticate, Feature, Limiter, Redis, RequestContext, SignedIn, parse_id};
use foundation_mail::{Mailer, clean_address};
use foundation_proto::accounts::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::access::create_workspace;
use crate::codes::{self, Codes};
use crate::github::GitHub;
use crate::google::{self, Google};
use crate::provider::{
    AuthRegistry, Credentials, EmailCodeProvider, EmailPasswordProvider, ExternalIdentity, ProviderContext,
    ProviderSummary,
};
use crate::tokens::AccessTokens;
use crate::{email, passwords, sessions};

const PLATFORMS: &[&str] = &["android", "ios", "macos", "windows", "linux", "web"];
const LONGEST_NAME: usize = 80;

#[derive(Clone)]
pub struct Accounts {
    db: PgPool,
    limiter: Limiter,
    codes: Codes,
    tokens: AccessTokens,
    mailer: Arc<dyn Mailer>,
    registry: Arc<AuthRegistry>,
}

type UserRow = (Uuid, String, String, bool);
const USER: &str = "id, email, name, password_hash IS NOT NULL";

fn user((id, email, name, has_password): UserRow) -> User {
    User {
        id: id.to_string(),
        email,
        name,
        has_password,
    }
}

fn address(input: &str) -> Result<String, AppError> {
    clean_address(input).ok_or(AppError::invalid("invalid_email", "email"))
}

fn person_name(input: &str) -> Result<String, AppError> {
    let name = input.trim();
    match name.chars().count() {
        0 => Err(AppError::invalid("name_required", "name")),
        1..=LONGEST_NAME => Ok(name.to_owned()),
        _ => Err(AppError::invalid("name_too_long", "name")),
    }
}

fn device(input: Option<NewDevice>) -> Result<NewDevice, AppError> {
    let device = input.ok_or(AppError::invalid("invalid_device", "device"))?;
    if !PLATFORMS.contains(&device.platform.as_str()) {
        return Err(AppError::invalid("invalid_device", "device"));
    }
    let name: String = device.name.trim().chars().take(LONGEST_NAME).collect();
    Ok(NewDevice {
        name: if name.is_empty() { device.platform.clone() } else { name },
        ..device
    })
}

impl Accounts {
    pub fn new(
        db: PgPool,
        redis: Redis,
        mailer: Arc<dyn Mailer>,
        token_secret: &str,
        google: Option<foundation_core::config::Google>,
        github: Option<foundation_core::config::GitHub>,
    ) -> anyhow::Result<Self> {
        let mut registry = AuthRegistry::new();
        registry.register(Arc::new(EmailPasswordProvider));
        registry.register(Arc::new(EmailCodeProvider));
        registry.register(Arc::new(Google::new(google, redis.clone())?));
        registry.register(Arc::new(GitHub::new(github, redis.clone())?));
        Self::with_registry(db, redis, mailer, token_secret, Arc::new(registry))
    }

    pub fn with_registry(
        db: PgPool,
        redis: Redis,
        mailer: Arc<dyn Mailer>,
        token_secret: &str,
        registry: Arc<AuthRegistry>,
    ) -> anyhow::Result<Self> {
        let limiter = Limiter::new(redis.clone());
        let codes = Codes::new(redis, limiter.clone(), token_secret.to_owned());
        Ok(Self {
            db,
            limiter,
            codes,
            tokens: AccessTokens::new(token_secret)?,
            mailer,
            registry,
        })
    }

    pub fn registry(&self) -> Arc<AuthRegistry> {
        self.registry.clone()
    }

    fn provider_ctx(&self) -> ProviderContext<'_> {
        ProviderContext {
            db: &self.db,
            limiter: &self.limiter,
            codes: &self.codes,
        }
    }

    /// Lists all registered auth providers with their live enabled/configured state.
    pub async fn list_providers(&self) -> Result<Vec<ProviderSummary>, AppError> {
        self.registry.list(&self.db).await
    }

    /// Generic OAuth start for any registered OAuth provider (`"google"`, `"github"`, etc.).
    pub async fn start_oauth(&self, provider_id: &str, state: &str, challenge: &str) -> Result<String, AppError> {
        let provider = self.registry.require_enabled(&self.db, provider_id).await?;
        provider.start_oauth(state, challenge)
    }

    /// Generic OAuth callback confirmation for any registered OAuth provider.
    pub async fn confirm_oauth(
        &self,
        provider_id: &str,
        oauth_code: &str,
        oauth_verifier: &str,
        challenge: &str,
    ) -> Result<String, AppError> {
        let provider = self.registry.require_enabled(&self.db, provider_id).await?;
        google::check_challenge(challenge)?;
        let identity = provider.identify_oauth(oauth_code, oauth_verifier).await?;
        let mut tx = self.db.begin().await?;
        let user_id = user_of(&mut tx, identity).await?;
        tx.commit().await?;
        provider.confirm_oauth(user_id, challenge).await
    }

    /// Generic OAuth session exchange for any registered OAuth provider.
    pub async fn sign_in_with_oauth(
        &self,
        provider_id: &str,
        code: &str,
        verifier: &str,
        dev: Option<NewDevice>,
    ) -> Result<Session, AppError> {
        let provider = self.registry.require_enabled(&self.db, provider_id).await?;
        let device = device(dev)?;
        let user_id = provider.take_oauth(code, verifier).await?;
        let mut tx = self.db.begin().await?;
        let session = self.start(&mut tx, user_id, &device).await?;
        tx.commit().await?;
        Ok(session)
    }

    async fn find_user(&self, id: Uuid) -> Result<User, AppError> {
        let sql = sqlx::AssertSqlSafe(format!("SELECT {USER} FROM users WHERE id = $1"));
        let row: UserRow = sqlx::query_as(sql).bind(id).fetch_one(&self.db).await?;
        Ok(user(row))
    }

    /// Adds the device and reads the person back, as part of the caller's transaction.
    async fn start(&self, tx: &mut PgConnection, user_id: Uuid, device: &NewDevice) -> Result<Session, AppError> {
        let suspended: bool = sqlx::query_scalar("SELECT suspended_at IS NOT NULL FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;
        if suspended {
            return Err(AppError::Conflict("account_suspended"));
        }
        let (person, refresh_token) = sessions::add_device(&mut *tx, user_id, &device.name, &device.platform).await?;
        let sql = sqlx::AssertSqlSafe(format!("SELECT {USER} FROM users WHERE id = $1"));
        let row: UserRow = sqlx::query_as(sql).bind(user_id).fetch_one(tx).await?;
        self.session(person, refresh_token, user(row))
    }

    fn session(&self, person: SignedIn, refresh_token: String, user: User) -> Result<Session, AppError> {
        let (access_token, access_expires_at_ms) = self.tokens.create(person)?;
        let device_id = person.device_id.to_string();
        Ok(Session {
            access_token,
            refresh_token,
            user: Some(user),
            device_id,
            access_expires_at_ms,
        })
    }
}

/// Resolves or creates a user from any external OAuth identity (`google`, `github`, etc.).
async fn user_of(tx: &mut PgConnection, identity: ExternalIdentity) -> Result<Uuid, AppError> {
    let ExternalIdentity {
        provider,
        subject,
        name,
        email,
    } = identity;
    let known: Option<Uuid> =
        sqlx::query_scalar("SELECT user_id FROM auth_identities WHERE provider = $1 AND subject = $2")
            .bind(provider)
            .bind(&subject)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some(user_id) = known {
        return Ok(user_id);
    }
    let email = email.and_then(|email| clean_address(&email));
    let unsure_key = if provider == "google" {
        "google_unsure"
    } else {
        "provider_unsure"
    };
    let email = email.ok_or(AppError::Conflict(unsure_key))?;
    let before_at = email.split('@').next().unwrap_or_default();
    let name = name.as_deref().map(str::trim).filter(|name| !name.is_empty());
    let name: String = name.unwrap_or(before_at).chars().take(LONGEST_NAME).collect();
    let added: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO users (id, email, name) VALUES ($1, $2, $3) ON CONFLICT (email) DO NOTHING RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(&email)
    .bind(&name)
    .fetch_optional(&mut *tx)
    .await?;
    let user_id = match added {
        Some(user_id) => {
            create_workspace(&mut *tx, Uuid::now_v7(), user_id, &name, true).await?;
            user_id
        }
        None => user_with(&mut *tx, &email).await?,
    };
    sqlx::query("INSERT INTO auth_identities (provider, subject, user_id) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING")
        .bind(provider)
        .bind(&subject)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    if provider == "google" {
        sqlx::query("INSERT INTO google_accounts (google_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
            .bind(&subject)
            .bind(user_id)
            .execute(tx)
            .await?;
    }
    Ok(user_id)
}

async fn user_with(tx: &mut PgConnection, email: &str) -> Result<Uuid, AppError> {
    let id = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_optional(tx)
        .await?;
    id.ok_or(AppError::Conflict("no_account"))
}

impl AccountsHandler for Accounts {
    type Context = RequestContext;
    type Error = AppError;

    /// Never looks up whether there is an account, so the answer can't give it away.
    async fn send_code(&self, _: &RequestContext, request: SendCodeRequest) -> Result<CodeSent, AppError> {
        let _ = self.registry.require_enabled(&self.db, "email_code").await?;
        let address = address(&request.email)?;
        let code = self.codes.create(&address).await?;
        if let Err(error) = self
            .mailer
            .send(email::sign_in_code(&address, &code, &request.language))
            .await
        {
            tracing::error!(%error, "a code couldn't be emailed");
            self.codes.not_sent(&address).await;
            return Err(AppError::TryAgain);
        }
        Ok(CodeSent {
            expires_in_seconds: codes::LIFETIME.as_secs() as i32,
            next_code_in_seconds: codes::WAIT.as_secs() as i32,
        })
    }

    async fn sign_up(&self, _: &RequestContext, request: SignUpRequest) -> Result<Session, AppError> {
        let _ = self.registry.require_enabled(&self.db, "email_code").await?;
        if request.password.is_some() {
            let _ = self.registry.require_enabled(&self.db, "email_password").await?;
        }
        let (address, name) = (address(&request.email)?, person_name(&request.name)?);
        let device = device(request.device)?;
        if let Some(password) = &request.password {
            passwords::check(password)?;
        }
        let code = self.codes.check(&address, &request.code).await?;
        let password_hash = match &request.password {
            Some(password) => Some(passwords::hash(password).await?),
            None => None,
        };

        let mut tx = self.db.begin().await?;
        let user_id: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO users (id, email, name, password_hash) VALUES ($1, $2, $3, $4)
             ON CONFLICT (email) DO NOTHING RETURNING id",
        )
        .bind(Uuid::now_v7())
        .bind(&address)
        .bind(&name)
        .bind(password_hash)
        .fetch_optional(&mut *tx)
        .await?;
        let user_id = user_id.ok_or(AppError::Conflict("account_exists"))?;
        create_workspace(&mut tx, Uuid::now_v7(), user_id, &name, true).await?;
        let session = self.start(&mut tx, user_id, &device).await?;
        self.codes.use_up(code).await?;
        tx.commit().await?;
        Ok(session)
    }

    async fn sign_in_with_code(&self, _: &RequestContext, request: SignInWithCodeRequest) -> Result<Session, AppError> {
        let provider = self.registry.require_enabled(&self.db, "email_code").await?;
        let (address, device) = (address(&request.email)?, device(request.device)?);
        let outcome = provider
            .authenticate(
                &self.provider_ctx(),
                Credentials::EmailCode {
                    email: &address,
                    code: &request.code,
                },
            )
            .await?;
        let mut tx = self.db.begin().await?;
        let session = self.start(&mut tx, outcome.user_id, &device).await?;
        if let Some(code) = outcome.used_code {
            self.codes.use_up(code).await?;
        }
        tx.commit().await?;
        Ok(session)
    }

    async fn sign_in_with_password(
        &self,
        _: &RequestContext,
        request: SignInWithPasswordRequest,
    ) -> Result<Session, AppError> {
        let provider = self.registry.require_enabled(&self.db, "email_password").await?;
        let (address, device) = (address(&request.email)?, device(request.device)?);
        let outcome = provider
            .authenticate(
                &self.provider_ctx(),
                Credentials::EmailPassword {
                    email: &address,
                    password: &request.password,
                },
            )
            .await?;
        let mut tx = self.db.begin().await?;
        let session = self.start(&mut tx, outcome.user_id, &device).await?;
        tx.commit().await?;
        Ok(session)
    }

    async fn reset_password(&self, _: &RequestContext, request: ResetPasswordRequest) -> Result<Session, AppError> {
        let _ = self.registry.require_enabled(&self.db, "email_password").await?;
        let (address, device) = (address(&request.email)?, device(request.device)?);
        passwords::check(&request.new_password)?;
        let code = self.codes.check(&address, &request.code).await?;
        let hash = passwords::hash(&request.new_password).await?;
        let mut tx = self.db.begin().await?;
        let user_id = user_with(&mut tx, &address).await?;
        sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
            .bind(user_id)
            .bind(hash)
            .execute(&mut *tx)
            .await?;
        sessions::sign_out_everywhere(&mut tx, user_id).await?;
        let session = self.start(&mut tx, user_id, &device).await?;
        self.codes.use_up(code).await?;
        tx.commit().await?;
        Ok(session)
    }

    async fn options(&self, _: &RequestContext, _: OptionsRequest) -> Result<SignInOptions, AppError> {
        let google_page = match self.registry.require_enabled(&self.db, "google").await {
            Ok(provider) => provider.page().unwrap_or_default(),
            Err(_) => String::new(),
        };
        Ok(SignInOptions { google_page })
    }

    async fn start_google(&self, _: &RequestContext, request: StartGoogleRequest) -> Result<GooglePage, AppError> {
        Ok(GooglePage {
            url: self
                .start_oauth("google", &request.state, &request.code_challenge)
                .await?,
        })
    }

    async fn confirm_google(
        &self,
        _: &RequestContext,
        request: ConfirmGoogleRequest,
    ) -> Result<GoogleConfirmed, AppError> {
        Ok(GoogleConfirmed {
            code: self
                .confirm_oauth(
                    "google",
                    &request.google_code,
                    &request.google_verifier,
                    &request.challenge,
                )
                .await?,
        })
    }

    async fn sign_in_with_google(
        &self,
        _: &RequestContext,
        request: SignInWithGoogleRequest,
    ) -> Result<Session, AppError> {
        self.sign_in_with_oauth("google", &request.code, &request.verifier, request.device)
            .await
    }

    async fn refresh(&self, _: &RequestContext, request: RefreshRequest) -> Result<Session, AppError> {
        let (person, token) = sessions::refresh(&self.db, &request.refresh_token).await?;
        let suspended: bool = sqlx::query_scalar("SELECT suspended_at IS NOT NULL FROM users WHERE id = $1")
            .bind(person.user_id)
            .fetch_one(&self.db)
            .await?;
        if suspended {
            return Err(AppError::SignedOut);
        }
        let user = self.find_user(person.user_id).await?;
        self.session(person, token, user)
    }

    async fn sign_out(&self, ctx: &RequestContext, _: SignOutRequest) -> Result<Done, AppError> {
        let me = ctx.user()?;
        let mut tx = self.db.begin().await?;
        sessions::sign_out_device(&mut tx, me.user_id, me.device_id).await?;
        tx.commit().await?;
        Ok(Done {})
    }

    async fn me(&self, ctx: &RequestContext, _: MeRequest) -> Result<User, AppError> {
        self.find_user(ctx.user()?.user_id).await
    }

    async fn update_me(&self, ctx: &RequestContext, request: UpdateMeRequest) -> Result<User, AppError> {
        let me = ctx.user()?;
        if let Some(name) = &request.name {
            sqlx::query("UPDATE users SET name = $2 WHERE id = $1")
                .bind(me.user_id)
                .bind(person_name(name)?)
                .execute(&self.db)
                .await?;
        }
        self.find_user(me.user_id).await
    }

    async fn list_devices(&self, ctx: &RequestContext, _: ListDevicesRequest) -> Result<DeviceList, AppError> {
        let me = ctx.user()?;
        let rows: Vec<(Uuid, String, String, i64)> = sqlx::query_as(
            "SELECT id, name, platform, (extract(epoch FROM last_seen_at) * 1000)::bigint
             FROM devices WHERE user_id = $1 AND signed_out_at IS NULL ORDER BY last_seen_at DESC, id DESC",
        )
        .bind(me.user_id)
        .fetch_all(&self.db)
        .await?;
        let items = rows.into_iter().map(|(id, name, platform, last_seen_at_ms)| Device {
            id: id.to_string(),
            name,
            platform,
            last_seen_at_ms,
            current: id == me.device_id,
        });
        Ok(DeviceList { items: items.collect() })
    }

    async fn sign_out_device(&self, ctx: &RequestContext, request: SignOutDeviceRequest) -> Result<Done, AppError> {
        let me = ctx.user()?;
        let mut tx = self.db.begin().await?;
        sessions::sign_out_device(&mut tx, me.user_id, parse_id(&request.id)?).await?;
        tx.commit().await?;
        Ok(Done {})
    }
}

#[async_trait]
impl Feature for Accounts {
    fn name(&self) -> &'static str {
        "accounts"
    }

    async fn call(&self, ctx: &RequestContext, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>, AppError> {
        self.dispatch(ctx, method, payload).await
    }
}

#[async_trait]
impl Authenticate for Accounts {
    async fn authenticate(&self, access_token: &str) -> Result<Option<SignedIn>, AppError> {
        let Some(person) = self.tokens.read(access_token) else {
            return Ok(None);
        };
        let signed_in: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                 SELECT 1 FROM devices d
                 JOIN users u ON u.id = d.user_id
                 WHERE d.id = $1 AND d.user_id = $2 AND d.signed_out_at IS NULL AND u.suspended_at IS NULL
             )",
        )
        .bind(person.device_id)
        .bind(person.user_id)
        .fetch_one(&self.db)
        .await?;
        Ok(signed_in.then_some(person))
    }
}
