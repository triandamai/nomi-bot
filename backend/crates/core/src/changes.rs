use sqlx::PgConnection;
use uuid::Uuid;

use crate::{AppError, outbox, topics};

/// One record that was saved or deleted.
pub struct Change {
    pub workspace_id: Uuid,
    /// The feature's name.
    pub feature: &'static str,
    pub entity_id: Uuid,
    pub version: i64,
    pub deleted: bool,
}

/// Adds a change to the workspace's log and tells its devices. Call it in the transaction that
/// makes the change, as the last step: other writers in the workspace wait from here to the commit.
pub async fn record(tx: &mut PgConnection, change: Change) -> Result<(), AppError> {
    let seq: i64 = sqlx::query_scalar(
        "WITH next AS (UPDATE workspaces SET change_seq = change_seq + 1 WHERE id = $1 RETURNING change_seq)
         INSERT INTO changes (workspace_id, seq, feature, entity_id, version, deleted)
         SELECT $1, change_seq, $2, $3, $4, $5 FROM next RETURNING seq",
    )
    .bind(change.workspace_id)
    .bind(change.feature)
    .bind(change.entity_id)
    .bind(change.version)
    .bind(change.deleted)
    .fetch_one(&mut *tx)
    .await?;
    outbox::signal(tx, &topics::workspace(change.workspace_id), seq).await
}
