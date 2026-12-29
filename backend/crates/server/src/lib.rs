//! The HTTP side of the server. One route serves every feature.

mod http;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use foundation_admin::{Admin, AdminFeature};
use foundation_agents::Agents;
use foundation_approvals::Approvals;
use foundation_auth::Accounts;
use foundation_channels::Channels;
use foundation_core::config::Config;
use foundation_core::{Authenticate, Feature, Redis};
use foundation_deliverables::Deliverables;
use foundation_files::Files;
use foundation_mail::{ConsoleMailer, Mailer, SmtpMailer};
use foundation_messages::Messages;
use foundation_plugins::Plugins;
use foundation_projects::Projects;
use foundation_realtime::{Addresses, Broker, BrokerTokens, Realtime, deliver_forever};
use foundation_runtimes::Runtimes;
use foundation_scout::Scout;
use foundation_storage::Storage;
use foundation_tasks::Tasks;
use foundation_threads::Threads;
use foundation_workspaces::Workspaces;
use sqlx::PgPool;

pub use http::router;

/// The features whose records can have files. Each has a table of the same name, with `workspace_id`
/// and `deleted_at`.
const WITH_FILES: &[&str] = &["messages", "projects", "deliverables"];

pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub auth: Arc<dyn Authenticate>,
    pub admin: Admin,
    pub features: Arc<HashMap<&'static str, Box<dyn Feature>>>,
    pub timeout: Duration,
    broker: Broker,
}

/// What the features are built from.
pub struct Services {
    pub db: PgPool,
    pub redis: Redis,
    pub mailer: Arc<dyn Mailer>,
    pub token_secret: String,
    pub broker: foundation_core::config::Broker,
    pub google: Option<foundation_core::config::Google>,
    pub github: Option<foundation_core::config::GitHub>,
    pub storage: Option<foundation_core::config::Storage>,
}

impl Services {
    pub fn new(config: &Config, db: PgPool) -> anyhow::Result<Self> {
        let mailer: Arc<dyn Mailer> = match &config.smtp {
            Some(smtp) => Arc::new(SmtpMailer::new(smtp)?),
            None => Arc::new(ConsoleMailer),
        };
        let redis = Redis::new(&config.redis_url, "foundation").context("REDIS_URL isn't valid")?;
        Ok(Self {
            db,
            redis,
            mailer,
            token_secret: config.token_secret.clone(),
            broker: config.broker.clone(),
            google: config.google.clone(),
            github: config.github.clone(),
            storage: config.storage.clone(),
        })
    }
}

impl AppState {
    /// Every feature the server has. `extra` is for tests.
    pub fn new(services: Services, extra: Vec<Box<dyn Feature>>) -> anyhow::Result<Self> {
        let Services {
            db,
            redis,
            mailer,
            token_secret,
            broker,
            google,
            github,
            storage,
        } = services;
        // Validate initial storage settings at startup if provided.
        if let Some(settings) = &storage {
            let _ = Storage::new(settings)?;
        }
        let accounts = Accounts::new(db.clone(), redis.clone(), mailer.clone(), &token_secret, google, github)?;
        let admin = Admin::new(db.clone(), accounts.registry(), storage);
        let accounts = Arc::new(accounts);
        let files = Files::with_shared_storage(db.clone(), admin.storage_handle(), WITH_FILES);
        let mut features: Vec<Box<dyn Feature>> = vec![
            Box::new((*accounts).clone()),
            Box::new(AdminFeature::new(admin.clone(), accounts.clone())),
            Box::new(Workspaces::new(db.clone(), redis, mailer)),
            Box::new(Realtime::new(
                db.clone(),
                BrokerTokens::new(&broker.token_secret)?,
                Addresses {
                    app: broker.url,
                    web: broker.web_url,
                },
            )),
            Box::new(files),
            Box::new(Agents::new(db.clone())),
            Box::new(Channels::new(db.clone())),
            Box::new(Threads::new(db.clone())),
            Box::new(Messages::new(db.clone())),
            Box::new(Approvals::new(db.clone())),
            Box::new(Projects::new(db.clone())),
            Box::new(Tasks::new(db.clone())),
            Box::new(Deliverables::new(db.clone())),
            Box::new(Scout::new(db.clone())),
            Box::new(Plugins::new(db.clone())),
            Box::new(Runtimes::new(db.clone())),
        ];
        features.extend(extra);

        let mut by_name = HashMap::new();
        for feature in features {
            let name = feature.name();
            anyhow::ensure!(
                by_name.insert(name, feature).is_none(),
                "two features are called {name}"
            );
        }
        Ok(Self {
            db,
            auth: accounts,
            admin,
            features: Arc::new(by_name),
            timeout: REQUEST_TIMEOUT,
            broker: Broker::new(&broker.api_url, &broker.api_token)?,
        })
    }

    /// Tells the broker about changes. Never ends, so give it a task of its own.
    pub fn deliver(&self) -> impl Future<Output = ()> + Send + use<> {
        deliver_forever(self.db.clone(), self.broker.clone())
    }

    /// Removes what is old. One feature's problem doesn't stop the others.
    pub async fn clean_up(&self) {
        for (feature, handler) in self.features.iter() {
            if let Err(error) = handler.clean_up().await {
                tracing::error!(%feature, %error, "cleaning up failed");
            }
        }
    }
}

/// Brings the database up to date. Safe when several servers start together: sqlx holds a lock.
pub async fn migrate(db: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    sqlx::migrate!("../../migrations").run(db).await
}
