//! What every request gets, whatever the feature.

use std::time::Duration;

use async_trait::async_trait;
use foundation_core::{AppError, Feature, RequestContext};
use foundation_test_support::{Setup, TestApp, app, app_with};

/// A feature that goes wrong on request.
struct Probe;

#[async_trait]
impl Feature for Probe {
    fn name(&self) -> &'static str {
        "probe"
    }

    async fn call(&self, ctx: &RequestContext, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>, AppError> {
        match method {
            "Echo" => Ok(Some(payload.to_vec())),
            "Decode" => {
                let _: foundation_proto::agents::Agent = prost::Message::decode(payload)?;
                Ok(Some(vec![]))
            }
            "Panic" => panic!("secret detail"),
            "Database" => Err(sqlx::Error::Protocol("secret detail".into()).into()),
            "Busy" => Err(sqlx::Error::PoolTimedOut.into()),
            "Slow" => {
                tokio::time::sleep(Duration::from_secs(60)).await;
                Ok(Some(vec![]))
            }
            "Limited" => Err(AppError::Limited {
                retry_after: Duration::from_millis(1_200),
            }),
            "Private" => ctx.user().map(|_| Some(vec![])),
            _ => Ok(None),
        }
    }
}

async fn probe() -> TestApp {
    app_with(Setup {
        features: vec![Box::new(Probe)],
        timeout: Duration::from_millis(300),
        ..Setup::default()
    })
    .await
}

#[tokio::test]
async fn health_needs_postgres_but_not_redis() {
    assert_eq!(app().await.get("/healthz").await.status, 200);

    let without_redis = app_with(Setup {
        redis_down: true,
        ..Setup::default()
    })
    .await;
    assert_eq!(without_redis.get("/healthz").await.status, 200);

    without_redis.db.close().await;
    assert_eq!(without_redis.get("/healthz").await.status, 503);
}

#[tokio::test]
async fn a_request_reaches_its_feature() {
    let answer = probe().await.post("/api/probe/Echo", None, b"hello".to_vec()).await;
    assert_eq!((answer.status, answer.body.as_slice()), (200, b"hello".as_slice()));
    assert_eq!(answer.headers["content-type"], "application/x-protobuf");
    assert!(answer.headers.contains_key("x-request-id"));
}

#[tokio::test]
async fn unknown_features_methods_and_pages_are_not_found() {
    let app = probe().await;
    for path in ["/api/nothing/List", "/api/probe/Nothing", "/api/probe", "/anything"] {
        let answer = app.post(path, None, vec![]).await;
        assert_eq!((answer.status, answer.key().as_str()), (404, "not_found"), "{path}");
    }
}

#[tokio::test]
async fn problems_answer_with_a_stable_key_and_no_details() {
    let app = probe().await;
    for (method, status, key) in [
        ("Decode", 400, "invalid_request"),
        ("Panic", 500, "internal"),
        ("Database", 500, "internal"),
        ("Busy", 503, "try_again"),
        ("Slow", 503, "try_again"),
        ("Limited", 429, "limited"),
        ("Private", 401, "signed_out"),
    ] {
        let answer = app.post(&format!("/api/probe/{method}"), None, vec![0xff; 3]).await;
        assert_eq!((answer.status, answer.key().as_str()), (status, key), "{method}");
        assert!(!String::from_utf8_lossy(&answer.body).contains("secret"), "{method}");
        assert!(answer.headers.contains_key("x-request-id"), "{method}");
    }
}

#[tokio::test]
async fn waiting_times_are_rounded_up_to_whole_seconds() {
    let answer = probe().await.post("/api/probe/Limited", None, vec![]).await;
    assert_eq!(answer.headers["retry-after"], "2");
    assert_eq!(answer.error().details["retry_after_seconds"], "2");
}

#[tokio::test]
async fn a_body_over_one_mebibyte_is_refused() {
    let app = probe().await;
    assert_eq!(
        app.post("/api/probe/Echo", None, vec![0; 1024 * 1024]).await.status,
        200
    );
    let answer = app.post("/api/probe/Echo", None, vec![0; 1024 * 1024 + 1]).await;
    assert_eq!((answer.status, answer.key().as_str()), (413, "too_large"));
}

#[tokio::test]
async fn two_servers_can_start_on_one_new_database() {
    let app = app_with(Setup {
        migrated: false,
        ..Setup::default()
    })
    .await;
    let (first, second) = tokio::join!(foundation_server::migrate(&app.db), foundation_server::migrate(&app.db));
    first.unwrap();
    second.unwrap();
}
