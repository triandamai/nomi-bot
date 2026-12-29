//! What the broker has to be told, saved together with the change it is about. The worker in
//! `foundation-realtime` passes it on, so nothing gets lost while the broker is away.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{AppError, topics};

/// The worker listens to this Postgres channel.
pub const CHANNEL: &str = "outbox";

const WAKE: &str = "SELECT pg_notify('outbox', '')";

pub(crate) async fn signal(tx: &mut PgConnection, topic: &str, seq: i64) -> Result<(), AppError> {
    sqlx::query("INSERT INTO outbox (topic, seq) VALUES ($1, $2)")
        .bind(topic)
        .bind(seq)
        .execute(&mut *tx)
        .await?;
    sqlx::query(WAKE).execute(tx).await?;
    Ok(())
}

/// Tells someone's devices to look at their workspaces again.
pub async fn signal_user(tx: &mut PgConnection, user_id: Uuid) -> Result<(), AppError> {
    signal(tx, &topics::user(user_id), 0).await
}

/// The same, for everyone in a workspace.
pub async fn signal_members(tx: &mut PgConnection, workspace_id: Uuid) -> Result<(), AppError> {
    let members: Vec<Uuid> = sqlx::query_scalar("SELECT user_id FROM memberships WHERE workspace_id = $1")
        .bind(workspace_id)
        .fetch_all(&mut *tx)
        .await?;
    for user_id in members {
        signal_user(tx, user_id).await?;
    }
    Ok(())
}

/// Ends a device's connection. It can only come back with a new token.
pub async fn disconnect_device(tx: &mut PgConnection, device_id: Uuid) -> Result<(), AppError> {
    sqlx::query("INSERT INTO outbox (device_id) VALUES ($1)")
        .bind(device_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(WAKE).execute(tx).await?;
    Ok(())
}

/// Ends the connections of all of someone's devices, so they return with new permissions.
pub async fn disconnect_user(tx: &mut PgConnection, user_id: Uuid) -> Result<(), AppError> {
    sqlx::query("INSERT INTO outbox (device_id) SELECT id FROM devices WHERE user_id = $1 AND signed_out_at IS NULL")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(WAKE).execute(tx).await?;
    Ok(())
}
