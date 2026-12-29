//! A whole server for a test, with its own database and its own corner of Redis.
//! Needs the services from `infra/compose.yml`.

pub mod google;

mod database;
mod line;
mod mailbox;
mod people;
mod served;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Request};
use foundation_core::config::{self, Broker, Google};
use foundation_core::{Feature, Redis};
use foundation_proto::common::ErrorBody;
use foundation_server::{AppState, REQUEST_TIMEOUT, Services, router};
use foundation_storage::Storage;
use prost::Message;
use sqlx::PgPool;
use tokio::sync::OnceCell;
use tokio::task::JoinHandle;
use tower::ServiceExt;
use uuid::Uuid;

use database::TestDatabase;
pub use line::StorageLine;
pub use mailbox::Mailbox;
pub use people::{Person, new_device};
pub use served::{Network, Served};

pub const TOKEN_SECRET: &str = "a-secret-that-only-the-tests-use";

fn setting(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_owned())
}

/// Redis with a prefix nobody else uses.
pub fn redis() -> Redis {
    let url = setting("TEST_REDIS_URL", "redis://127.0.0.1:6389");
    Redis::new(&url, format!("test:{}", Uuid::now_v7())).expect("a valid Redis address")
}

pub fn redis_that_is_down() -> Redis {
    Redis::new("redis://127.0.0.1:1", "down").expect("a valid Redis address")
}

/// The one from `infra/compose.yml`, with a bucket for tests and small limits.
pub fn storage_settings() -> config::Storage {
    config::Storage {
        endpoint: "http://127.0.0.1:9010".into(),
        region: "auto".into(),
        bucket: "foundation-test".into(),
        access_key: "development-only-storage".into(),
        secret_key: "development-only-storage-secret".into(),
        largest_file: 20 * 1024 * 1024,
        largest_workspace: 40 * 1024 * 1024,
    }
}

type WithDb = Box<dyn FnOnce(PgPool) -> Vec<Box<dyn Feature>> + Send>;

pub struct Setup {
    /// Added to the features the real server has.
    pub features: Vec<Box<dyn Feature>>,
    /// The same, for features that need the database.
    pub with_db: Option<WithDb>,
    /// Passes changes on to the broker.
    pub live: bool,
    pub timeout: Duration,
    pub redis_down: bool,
    pub migrated: bool,
    /// Signing in with Google is set up, with the stand-in from `infra/google`.
    pub google: bool,
    pub github: Option<config::GitHub>,
    pub storage: Option<config::Storage>,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            features: vec![],
            with_db: None,
            live: false,
            timeout: REQUEST_TIMEOUT,
            redis_down: false,
            migrated: true,
            google: true,
            github: None,
            storage: Some(storage_settings()),
        }
    }
}

pub struct TestApp {
    pub db: PgPool,
    pub redis: Redis,
    pub mailbox: Mailbox,
    router: Router,
    state: AppState,
    workers: Mutex<Vec<JoinHandle<()>>>,
    _database: TestDatabase,
}

pub async fn app() -> TestApp {
    app_with(Setup::default()).await
}

pub async fn app_with(setup: Setup) -> TestApp {
    let database = TestDatabase::create(setup.migrated).await;
    let db = database.connect().await;
    let redis = if setup.redis_down {
        redis_that_is_down()
    } else {
        redis()
    };
    if setup.storage.is_some() {
        // Once for each program with tests is enough.
        static BUCKET: OnceCell<()> = OnceCell::const_new();
        BUCKET
            .get_or_init(async || {
                let storage = Storage::new(&storage_settings()).expect("valid settings");
                storage.make_bucket().await.expect("storage from infra/compose.yml");
            })
            .await;
    }
    let mailbox = Mailbox::default();
    let services = Services {
        db: db.clone(),
        redis: redis.clone(),
        mailer: Arc::new(mailbox.clone()),
        token_secret: TOKEN_SECRET.into(),
        broker: Broker {
            url: "mqtt://127.0.0.1:1893".into(),
            web_url: "ws://127.0.0.1:8093/mqtt".into(),
            api_url: "http://127.0.0.1:6093".into(),
            api_token: "development-only-broker-api-token-change-me".into(),
            token_secret: "development-only-broker-secret-change-me".into(),
        },
        google: setup.google.then(|| Google {
            client_id: "development-only-client".into(),
            client_secret: "development-only-client-secret".into(),
            website_url: "https://example.com".into(),
            auth_url: "http://127.0.0.1:8096/auth".into(),
            token_url: "http://127.0.0.1:8096/token".into(),
        }),
        github: setup.github,
        storage: setup.storage,
    };
    let mut features = setup.features;
    if let Some(more) = setup.with_db {
        features.extend(more(db.clone()));
    }
    let mut state = AppState::new(services, features).expect("a server");
    state.timeout = setup.timeout;
    let app = TestApp {
        db,
        redis,
        mailbox,
        router: router(state.clone()),
        state,
        workers: Mutex::default(),
        _database: database,
    };
    if setup.live {
        app.start_worker();
    }
    app
}

pub struct Answer {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn error(&self) -> ErrorBody {
        ErrorBody::decode(self.body.as_slice()).expect("an error body")
    }

    pub fn key(&self) -> String {
        self.error().key
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).expect("a JSON body")
    }
}

impl TestApp {
    pub async fn get(&self, path: &str) -> Answer {
        self.send(Request::get(path).body(Body::empty())).await
    }

    pub async fn json_request(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<serde_json::Value>,
    ) -> Answer {
        let mut req = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            req = req.header("authorization", format!("Bearer {token}"));
        }
        let body = match body {
            Some(val) => {
                req = req.header("content-type", "application/json");
                Body::from(serde_json::to_vec(&val).expect("json"))
            }
            None => Body::empty(),
        };
        self.send(req.body(body)).await
    }

    pub async fn make_admin(&self, user_id: &str, role: &str) {
        let id: Uuid = user_id.parse().expect("valid user id");
        sqlx::query(
            "INSERT INTO admin_staff (user_id, role) VALUES ($1, $2::admin_role)
             ON CONFLICT (user_id) DO UPDATE SET role = excluded.role",
        )
        .bind(id)
        .bind(role)
        .execute(&self.db)
        .await
        .expect("assign admin staff");
    }

    pub async fn bootstrap_super_admin(&self, email: &str) -> bool {
        self.state
            .admin
            .bootstrap_super_admin(email)
            .await
            .expect("bootstrap super admin")
    }

    pub async fn post(&self, path: &str, token: Option<&str>, body: Vec<u8>) -> Answer {
        self.post_with_id(path, token, None, body).await
    }

    async fn post_with_id(&self, path: &str, token: Option<&str>, id: Option<Uuid>, body: Vec<u8>) -> Answer {
        let mut request = Request::post(path);
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        if let Some(id) = id {
            request = request.header("x-command-id", id.to_string());
        }
        self.send(request.body(Body::from(body))).await
    }

    /// Calls `feature/Method` with a new command id, as the apps do. A refusal gives its key.
    pub async fn call<Request: Message, Answer: Message + Default>(
        &self,
        method: &str,
        token: Option<&str>,
        request: &Request,
    ) -> Result<Answer, String> {
        self.call_with_id(method, token, Uuid::now_v7(), request).await
    }

    /// The same with a command id of your choice, to try sending something twice.
    pub async fn command<Request: Message, Answer: Message + Default>(
        &self,
        method: &str,
        token: &str,
        id: Uuid,
        request: &Request,
    ) -> Result<Answer, String> {
        self.call_with_id(method, Some(token), id, request).await
    }

    async fn call_with_id<Request: Message, Answer: Message + Default>(
        &self,
        method: &str,
        token: Option<&str>,
        id: Uuid,
        request: &Request,
    ) -> Result<Answer, String> {
        let path = format!("/api/{method}");
        let answer = self.post_with_id(&path, token, Some(id), request.encode_to_vec()).await;
        if answer.status != 200 {
            return Err(answer.key());
        }
        Ok(Answer::decode(answer.body.as_slice()).expect("the expected message"))
    }

    /// Runs SQL as it is, for data that a test only needs to be there.
    pub async fn execute(&self, statement: &str) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(statement.to_owned()))
            .execute(&self.db)
            .await
            .expect("working SQL");
    }

    /// What the server does every hour.
    pub async fn clean_up(&self) {
        self.state.clean_up().await;
    }

    pub fn start_worker(&self) {
        self.workers
            .lock()
            .expect("the workers")
            .push(tokio::spawn(self.state.deliver()));
    }

    /// Waits until the broker knows everything.
    pub async fn outbox_empty(&self) {
        for _ in 0..200 {
            let left: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox")
                .fetch_one(&self.db)
                .await
                .expect("a number");
            if left == 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("the outbox is stuck");
    }

    async fn send(&self, request: Result<Request<Body>, axum::http::Error>) -> Answer {
        let response = self
            .router
            .clone()
            .oneshot(request.expect("a valid request"))
            .await
            .expect("an answer");
        let (parts, body) = response.into_parts();
        let body = to_bytes(body, usize::MAX).await.expect("a whole answer").to_vec();
        Answer {
            status: parts.status.as_u16(),
            headers: parts.headers,
            body,
        }
    }
}

impl Drop for TestApp {
    fn drop(&mut self) {
        for worker in self.workers.lock().expect("the workers").drain(..) {
            worker.abort();
        }
    }
}
