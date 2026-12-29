use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, ConnectOptions, Connection, PgConnection, PgPool};
use tokio::sync::OnceCell;
use uuid::Uuid;

/// Migrated once per test program, then copied for each test, which is much quicker.
static TEMPLATE: OnceCell<TestDatabase> = OnceCell::const_new();

/// A database of its own, removed when the test ends.
pub struct TestDatabase {
    name: String,
}

fn server() -> PgConnectOptions {
    let url = crate::setting(
        "TEST_DATABASE_URL",
        "postgres://foundation:foundation@127.0.0.1:5442/foundation",
    );
    url.parse().expect("a valid Postgres address")
}

async fn admin() -> PgConnection {
    server()
        .connect()
        .await
        .expect("Postgres isn't running. Start it: docker compose -f infra/compose.yml up -d")
}

async fn run(connection: &mut PgConnection, sql: String) {
    // The only thing put into the text is a name made in this file.
    sqlx::query(AssertSqlSafe(sql))
        .execute(connection)
        .await
        .expect("a test database");
}

impl TestDatabase {
    pub async fn create(migrated: bool) -> Self {
        if !migrated {
            return Self::copy_of("template0").await;
        }
        let template = TEMPLATE.get_or_init(Self::template).await;
        Self::copy_of(&template.name).await
    }

    async fn template() -> Self {
        let mut admin = admin().await;
        // A template outlives its test program, so clear out the ones from earlier runs.
        let old: Vec<String> = sqlx::query_scalar(
            "SELECT datname FROM pg_database WHERE datname LIKE 'test_template_%'
             AND (pg_stat_file('base/' || oid || '/PG_VERSION')).modification < now() - interval '1 hour'",
        )
        .fetch_all(&mut admin)
        .await
        .expect("a list of databases");
        for name in old {
            let _ = sqlx::query(AssertSqlSafe(format!("DROP DATABASE IF EXISTS {name}")))
                .execute(&mut admin)
                .await;
        }
        let database = Self {
            name: format!("test_template_{}", Uuid::now_v7().simple()),
        };
        run(
            &mut admin,
            format!("CREATE DATABASE {} TEMPLATE template0", database.name),
        )
        .await;
        let db = PgPoolOptions::new()
            .max_connections(1)
            .connect_with(server().database(&database.name))
            .await;
        let db = db.expect("the template database");
        foundation_server::migrate(&db).await.expect("migrations that run");
        db.close().await;
        database
    }

    async fn copy_of(template: &str) -> Self {
        let name = format!("test_{}", Uuid::now_v7().simple());
        let mut admin = admin().await;
        run(
            &mut admin,
            format!("CREATE DATABASE {name} TEMPLATE {template} STRATEGY FILE_COPY"),
        )
        .await;
        let _ = admin.close().await;
        Self { name }
    }

    pub async fn connect(&self) -> PgPool {
        let options = PgPoolOptions::new().max_connections(12);
        options
            .connect_with(server().database(&self.name))
            .await
            .expect("the test database")
    }
}

impl Drop for TestDatabase {
    /// On a thread of its own, because the test's runtime may already be shutting down.
    fn drop(&mut self) {
        let sql = format!("DROP DATABASE IF EXISTS {} WITH (FORCE)", self.name);
        let removal = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a runtime");
            runtime.block_on(async {
                let _ = sqlx::query(AssertSqlSafe(sql)).execute(&mut admin().await).await;
            });
        });
        let _ = removal.join();
    }
}
