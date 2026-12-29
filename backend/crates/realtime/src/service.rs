use async_trait::async_trait;
use foundation_auth::{Role, require_member};
use foundation_core::{AppError, Feature, RequestContext, parse_id, topics};
use foundation_proto::realtime::*;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{BrokerTokens, TOKEN_LIFETIME};

const PAGE: i64 = 500;
/// The broker allows 200 topics for each connection.
const MOST_WORKSPACES: i64 = 199;

/// Where devices find the broker.
#[derive(Clone)]
pub struct Addresses {
    pub app: String,
    pub web: String,
}

pub struct Realtime {
    db: PgPool,
    tokens: BrokerTokens,
    addresses: Addresses,
}

#[derive(FromRow)]
struct ChangeRow {
    seq: i64,
    feature: String,
    entity_id: Uuid,
    deleted: bool,
    version: i64,
}

impl Realtime {
    pub fn new(db: PgPool, tokens: BrokerTokens, addresses: Addresses) -> Self {
        Self { db, tokens, addresses }
    }
}

impl RealtimeHandler for Realtime {
    type Context = RequestContext;
    type Error = AppError;

    async fn token(&self, ctx: &RequestContext, _: TokenRequest) -> Result<BrokerToken, AppError> {
        let me = ctx.user()?;
        let workspaces: Vec<Uuid> = sqlx::query_scalar(
            "SELECT workspace_id FROM memberships WHERE user_id = $1 ORDER BY joined_at DESC, workspace_id LIMIT $2",
        )
        .bind(me.user_id)
        .bind(MOST_WORKSPACES)
        .fetch_all(&self.db)
        .await?;
        let mut topics = vec![topics::user(me.user_id)];
        topics.extend(workspaces.into_iter().map(topics::workspace));
        let client_id = me.device_id.to_string();
        let (token, expires_at_ms) = self.tokens.listen(&client_id, &topics, TOKEN_LIFETIME)?;
        Ok(BrokerToken {
            token,
            client_id,
            topics,
            expires_at_ms,
            url: self.addresses.app.clone(),
            web_url: self.addresses.web.clone(),
        })
    }

    async fn changes(&self, ctx: &RequestContext, request: ChangesRequest) -> Result<ChangeList, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_member(&self.db, me, workspace_id, Role::Member).await?;
        // Read before the log, so it never promises a change that isn't in the answer.
        let (latest_seq, reaches_back): (i64, bool) = sqlx::query_as(
            "SELECT change_seq,
                    $2 = change_seq
                    OR $2 < change_seq AND $2 + 1 >= (SELECT min(seq) FROM changes WHERE workspace_id = $1)
             FROM workspaces WHERE id = $1",
        )
        .bind(workspace_id)
        .bind(request.after_seq)
        .fetch_optional(&self.db)
        .await?
        .map(|(seq, reaches): (i64, Option<bool>)| (seq, reaches == Some(true)))
        .ok_or(AppError::NotFound)?;
        if !reaches_back || request.after_seq < 0 {
            return Ok(ChangeList {
                items: vec![],
                latest_seq,
                reload: true,
                more: false,
            });
        }
        let rows: Vec<ChangeRow> = sqlx::query_as(
            "SELECT seq, feature, entity_id, deleted, version FROM changes
             WHERE workspace_id = $1 AND seq > $2 AND seq <= $3 ORDER BY seq LIMIT $4",
        )
        .bind(workspace_id)
        .bind(request.after_seq)
        .bind(latest_seq)
        .bind(PAGE)
        .fetch_all(&self.db)
        .await?;
        let more = rows.last().is_some_and(|row| row.seq < latest_seq);
        let items = rows.into_iter().map(change).collect();
        Ok(ChangeList {
            items,
            latest_seq,
            reload: false,
            more,
        })
    }
}

fn change(row: ChangeRow) -> Change {
    let operation = if row.deleted {
        Operation::Deleted
    } else {
        Operation::Saved
    };
    Change {
        seq: row.seq,
        feature: row.feature,
        entity_id: row.entity_id.to_string(),
        operation: operation.into(),
        version: row.version,
    }
}

#[async_trait]
impl Feature for Realtime {
    fn name(&self) -> &'static str {
        "realtime"
    }

    async fn call(&self, ctx: &RequestContext, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>, AppError> {
        self.dispatch(ctx, method, payload).await
    }

    async fn clean_up(&self) -> Result<(), AppError> {
        for statement in [
            "DELETE FROM commands WHERE created_at < now() - interval '30 days'",
            "DELETE FROM changes WHERE created_at < now() - interval '30 days'",
            // Devices ask what they missed when they connect again.
            "DELETE FROM outbox WHERE created_at < now() - interval '1 day'",
        ] {
            sqlx::query(statement).execute(&self.db).await?;
        }
        Ok(())
    }
}
