use std::collections::BTreeMap;
use std::time::Duration;

use foundation_core::outbox::CHANNEL;
use foundation_proto::realtime::Signal;
use futures::future::try_join_all;
use prost::Message;
use sqlx::postgres::PgListener;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::Broker;

const BATCH: i64 = 200;
const PAUSE_AFTER_A_PROBLEM: Duration = Duration::from_secs(1);
/// Postgres says when there is something new. This is in case that message gets lost.
const LOOK_ANYWAY: Duration = Duration::from_secs(5);

#[derive(FromRow)]
struct Row {
    id: i64,
    topic: Option<String>,
    seq: i64,
    device_id: Option<Uuid>,
}

/// Passes the outbox on to the broker for as long as the server runs. Several servers can do this
/// at the same time.
pub async fn deliver_forever(db: PgPool, broker: Broker) {
    loop {
        if let Err(error) = deliver(&db, &broker).await {
            tracing::warn!(error = format!("{error:#}"), "signals are waiting");
        }
        tokio::time::sleep(PAUSE_AFTER_A_PROBLEM).await;
    }
}

async fn deliver(db: &PgPool, broker: &Broker) -> anyhow::Result<()> {
    let mut news = PgListener::connect_with(db).await?;
    news.listen(CHANNEL).await?;
    loop {
        while deliver_batch(db, broker).await? == BATCH as usize {}
        if let Ok(problem) = tokio::time::timeout(LOOK_ANYWAY, news.recv()).await {
            problem?;
        }
    }
}

/// If this breaks off halfway, some signals are sent again, which does no harm.
async fn deliver_batch(db: &PgPool, broker: &Broker) -> anyhow::Result<usize> {
    let mut tx = db.begin().await?;
    let rows: Vec<Row> =
        sqlx::query_as("SELECT id, topic, seq, device_id FROM outbox ORDER BY id LIMIT $1 FOR UPDATE SKIP LOCKED")
            .bind(BATCH)
            .fetch_all(&mut *tx)
            .await?;
    if rows.is_empty() {
        return Ok(0);
    }
    // Only the newest number matters, so a busy workspace gets one signal per batch.
    let mut signals = BTreeMap::new();
    for row in &rows {
        if let Some(topic) = &row.topic {
            let newest = signals.entry(topic).or_insert(row.seq);
            *newest = row.seq.max(*newest);
        }
    }
    try_join_all(
        signals
            .into_iter()
            .map(async |(topic, seq)| broker.publish(topic, &Signal { seq }.encode_to_vec()).await),
    )
    .await?;
    try_join_all(
        rows.iter()
            .filter_map(|row| row.device_id)
            .map(|device| broker.disconnect(device)),
    )
    .await?;

    let ids: Vec<i64> = rows.iter().map(|row| row.id).collect();
    sqlx::query("DELETE FROM outbox WHERE id = ANY($1)")
        .bind(ids)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(rows.len())
}
