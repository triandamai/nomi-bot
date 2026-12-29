//! Devices and their refresh tokens.
//!
//! A refresh token is swapped for a new one each time. If an answer gets lost, the old token
//! still works for a minute. Used later than that, two parties hold it, so the device is signed
//! out and both have to sign in again.

use foundation_core::{AppError, SignedIn, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::tokens;

const LIFETIME_DAYS: i32 = 30;
const GRACE_SECONDS: f64 = 60.0;

pub async fn add_device(
    tx: &mut PgConnection,
    user_id: Uuid,
    name: &str,
    platform: &str,
) -> Result<(SignedIn, String), AppError> {
    let device_id = Uuid::now_v7();
    sqlx::query("INSERT INTO devices (id, user_id, name, platform) VALUES ($1, $2, $3, $4)")
        .bind(device_id)
        .bind(user_id)
        .bind(name)
        .bind(platform)
        .execute(&mut *tx)
        .await?;
    let token = add_token(tx, device_id).await?;
    Ok((SignedIn { user_id, device_id }, token))
}

async fn add_token(tx: &mut PgConnection, device_id: Uuid) -> Result<String, AppError> {
    let token = tokens::new_refresh_token();
    sqlx::query(
        "INSERT INTO refresh_tokens (token_hash, device_id, expires_at) VALUES ($1, $2, now() + make_interval(days => $3))",
    )
    .bind(tokens::hash(&token))
    .bind(device_id)
    .bind(LIFETIME_DAYS)
    .execute(tx)
    .await?;
    Ok(token)
}

pub async fn refresh(db: &PgPool, token: &str) -> Result<(SignedIn, String), AppError> {
    let hash = tokens::hash(token);
    let mut tx = db.begin().await?;
    // Holding the device makes simultaneous refreshes take turns.
    let device: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT id, user_id FROM devices
         WHERE id = (SELECT device_id FROM refresh_tokens WHERE token_hash = $1) AND signed_out_at IS NULL
         FOR UPDATE",
    )
    .bind(&hash)
    .fetch_optional(&mut *tx)
    .await?;
    let (device_id, user_id) = device.ok_or(AppError::SignedOut)?;

    // Read after the wait, so it shows what an earlier refresh did. clock_timestamp() because
    // now() is when the transaction began, before the wait.
    let state: Option<(bool, bool)> = sqlx::query_as(
        "SELECT replaced_at IS NOT NULL,
                coalesce(replaced_at < clock_timestamp() - make_interval(secs => $2), false)
         FROM refresh_tokens WHERE token_hash = $1 AND expires_at > now()",
    )
    .bind(&hash)
    .bind(GRACE_SECONDS)
    .fetch_optional(&mut *tx)
    .await?;
    let (replaced, too_late) = state.ok_or(AppError::SignedOut)?;
    if too_late {
        sign_out_device(&mut tx, user_id, device_id).await?;
        tx.commit().await?;
        tracing::warn!(%device_id, "an old refresh token was used, so the device was signed out");
        return Err(AppError::SignedOut);
    }
    if !replaced {
        // Also any twin handed out in a retry: the device has shown which one it kept.
        sqlx::query(
            "UPDATE refresh_tokens SET replaced_at = clock_timestamp() WHERE device_id = $1 AND replaced_at IS NULL",
        )
        .bind(device_id)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("DELETE FROM refresh_tokens WHERE device_id = $1 AND expires_at <= now()")
        .bind(device_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE devices SET last_seen_at = now() WHERE id = $1")
        .bind(device_id)
        .execute(&mut *tx)
        .await?;
    let token = add_token(&mut tx, device_id).await?;
    tx.commit().await?;
    Ok((SignedIn { user_id, device_id }, token))
}

/// Ends a device's tokens. `not_found` when it isn't this person's, or was signed out already.
pub async fn sign_out_device(tx: &mut PgConnection, user_id: Uuid, device_id: Uuid) -> Result<(), AppError> {
    let ended = sqlx::query(
        "UPDATE devices SET signed_out_at = now(), push_token = NULL
         WHERE id = $1 AND user_id = $2 AND signed_out_at IS NULL",
    )
    .bind(device_id)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    if ended.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    sqlx::query("DELETE FROM refresh_tokens WHERE device_id = $1")
        .bind(device_id)
        .execute(&mut *tx)
        .await?;
    outbox::disconnect_device(tx, device_id).await
}

pub async fn sign_out_everywhere(tx: &mut PgConnection, user_id: Uuid) -> Result<(), AppError> {
    let devices: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM devices WHERE user_id = $1 AND signed_out_at IS NULL ORDER BY id FOR UPDATE",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    for device_id in devices {
        sign_out_device(tx, user_id, device_id).await?;
    }
    Ok(())
}
