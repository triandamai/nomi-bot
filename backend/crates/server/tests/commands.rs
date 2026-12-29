//! A command can be sent twice, or twice at once, and runs once.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use foundation_core::{AppError, Feature, RequestContext, once};
use foundation_proto::agents::DeletedAgent as Deleted;
use foundation_test_support::{Person, Setup, TestApp, app_with};
use prost::Message;
use sqlx::PgPool;
use uuid::Uuid;

/// Counts how often it really runs. A payload of `fail` goes wrong the first time.
struct Counter {
    runs: Arc<AtomicUsize>,
    db: PgPool,
}

#[async_trait]
impl Feature for Counter {
    fn name(&self) -> &'static str {
        "counter"
    }

    async fn call(&self, ctx: &RequestContext, _: &str, payload: &[u8]) -> Result<Option<Vec<u8>>, AppError> {
        let request = Deleted::decode(payload)?;
        let answer = once(&self.db, ctx, async |tx| {
            let run = self.runs.fetch_add(1, Ordering::SeqCst) + 1;
            sqlx::query("SELECT 1").execute(&mut *tx).await?;
            tokio::time::sleep(Duration::from_millis(50)).await;
            if request.id == "fail" && run == 1 {
                return Err(AppError::TryAgain);
            }
            Ok(Deleted {
                id: request.id.clone(),
                version: run as i64,
            })
        })
        .await?;
        Ok(Some(answer.encode_to_vec()))
    }
}

async fn counting() -> (TestApp, Arc<AtomicUsize>) {
    let runs = Arc::new(AtomicUsize::new(0));
    let for_feature = runs.clone();
    let extra = move |db: PgPool| vec![Box::new(Counter { runs: for_feature, db }) as Box<dyn Feature>];
    (
        app_with(Setup {
            with_db: Some(Box::new(extra)),
            ..Setup::default()
        })
        .await,
        runs,
    )
}

async fn send(app: &TestApp, who: &Person, id: Uuid, text: &str) -> Result<i64, String> {
    let request = Deleted {
        id: text.into(),
        version: 0,
    };
    app.command::<_, Deleted>("counter/Add", &who.access_token, id, &request)
        .await
        .map(|answer| answer.version)
}

#[tokio::test]
async fn a_repeat_gets_the_first_answer() {
    let (app, runs) = counting().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let id = Uuid::now_v7();
    assert_eq!(send(&app, &ayu, id, "a").await, Ok(1));
    assert_eq!(send(&app, &ayu, id, "a").await, Ok(1));
    assert_eq!(send(&app, &ayu, Uuid::now_v7(), "a").await, Ok(2));
    assert_eq!(runs.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn copies_arriving_together_run_once() {
    let (app, runs) = counting().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let id = Uuid::now_v7();
    let answers = futures::future::join_all((0..8).map(|_| send(&app, &ayu, id, "a"))).await;
    assert!(answers.iter().all(|answer| *answer == Ok(1)), "{answers:?}");
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn one_id_cannot_stand_for_two_commands() {
    let (app, _) = counting().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let id = Uuid::now_v7();
    send(&app, &ayu, id, "a").await.unwrap();
    assert_eq!(send(&app, &ayu, id, "b").await.unwrap_err(), "command_reused");
    let request = Deleted {
        id: "a".into(),
        version: 0,
    };
    let other: Result<Deleted, _> = app.command("counter/Other", &ayu.access_token, id, &request).await;
    assert_eq!(other.unwrap_err(), "command_reused");
}

#[tokio::test]
async fn ids_of_different_people_do_not_meet() {
    let (app, _) = counting().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let budi = Person::sign_up(&app, "budi@example.com").await;
    let id = Uuid::now_v7();
    assert_eq!(send(&app, &ayu, id, "a").await, Ok(1));
    assert_eq!(send(&app, &budi, id, "a").await, Ok(2));
}

#[tokio::test]
async fn a_failure_is_not_remembered() {
    let (app, _) = counting().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let id = Uuid::now_v7();
    assert_eq!(send(&app, &ayu, id, "fail").await.unwrap_err(), "try_again");
    assert_eq!(send(&app, &ayu, id, "fail").await, Ok(2));
}

#[tokio::test]
async fn a_write_without_an_id_is_refused() {
    let (app, runs) = counting().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let payload = Deleted::default().encode_to_vec();
    let answer = app.post("/api/counter/Add", Some(&ayu.access_token), payload).await;
    assert_eq!((answer.status, answer.key().as_str()), (400, "command_id_required"));
    assert_eq!(runs.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn stored_answers_are_removed_after_thirty_days() {
    let (app, _) = counting().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (old, new) = (Uuid::now_v7(), Uuid::now_v7());
    send(&app, &ayu, old, "a").await.unwrap();
    send(&app, &ayu, new, "a").await.unwrap();
    sqlx::query("UPDATE commands SET created_at = now() - interval '31 days' WHERE id = $1")
        .bind(old)
        .execute(&app.db)
        .await
        .unwrap();
    app.clean_up().await;
    let left: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM commands")
        .fetch_all(&app.db)
        .await
        .unwrap();
    assert_eq!(left, [new]);
}
