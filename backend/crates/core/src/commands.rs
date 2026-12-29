use prost::Message;
use sqlx::{PgConnection, PgPool};

use crate::{AppError, RequestContext};

/// Runs a command in a transaction, once per command id. A repeat gets the first answer, and
/// copies that arrive together take turns. If `work` fails, nothing is kept and a retry runs it
/// again.
///
/// The answer is stored for 30 days, so it must not contain tokens or passwords. Sending an email
/// belongs outside: `work` may be rolled back.
pub async fn once<Answer: Message + Default>(
    db: &PgPool,
    ctx: &RequestContext,
    work: impl AsyncFnOnce(&mut PgConnection) -> Result<Answer, AppError>,
) -> Result<Answer, AppError> {
    let user_id = ctx.user()?.user_id;
    let command = ctx.command.as_ref().ok_or(AppError::Invalid {
        key: "command_id_required",
        field: None,
    })?;
    let mut tx = db.begin().await?;
    // Waits here while a copy of this command is running.
    let first =
        sqlx::query("INSERT INTO commands (user_id, id, payload_hash) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING")
            .bind(user_id)
            .bind(command.id)
            .bind(&command.hash[..])
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 1;
    if !first {
        let (hash, answer): (Vec<u8>, Vec<u8>) =
            sqlx::query_as("SELECT payload_hash, coalesce(answer, '') FROM commands WHERE user_id = $1 AND id = $2")
                .bind(user_id)
                .bind(command.id)
                .fetch_one(&mut *tx)
                .await?;
        if hash != command.hash {
            return Err(AppError::Conflict("command_reused"));
        }
        return Answer::decode(answer.as_slice()).map_err(|error| AppError::Internal(error.into()));
    }
    let answer = work(&mut tx).await?;
    sqlx::query("UPDATE commands SET answer = $3 WHERE user_id = $1 AND id = $2")
        .bind(user_id)
        .bind(command.id)
        .bind(answer.encode_to_vec())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(answer)
}
