use foundation_core::AppError;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor};
use uuid::Uuid;

#[derive(FromRow)]
pub struct ChannelRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub topic: String,
    pub owner_agent_id: Option<String>,
    pub member_agent_ids: Vec<String>,
    pub archived: bool,
    pub version: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
    pub erased: bool,
}

const COLUMNS: &str = "id, workspace_id, name, topic, owner_agent_id, member_agent_ids, archived, version,
    (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms,
    deleted_at IS NOT NULL AS deleted,
    coalesce(deleted_at < now() - interval '30 days', false) AS erased";

fn returning(statement: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("{statement} RETURNING {COLUMNS}"))
}

fn select(condition: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("SELECT {COLUMNS} FROM channels WHERE {condition}"))
}

pub async fn insert(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    name: &str,
    topic: &str,
    owner_agent_id: Option<&str>,
    member_agent_ids: &[String],
) -> Result<Option<ChannelRow>, AppError> {
    Ok(sqlx::query_as(returning(
        "INSERT INTO channels (id, workspace_id, name, topic, owner_agent_id, member_agent_ids)
         VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING",
    ))
    .bind(id)
    .bind(workspace_id)
    .bind(name)
    .bind(topic)
    .bind(owner_agent_id)
    .bind(member_agent_ids)
    .fetch_optional(db)
    .await?)
}

pub async fn lock(db: impl PgExecutor<'_>, id: Uuid) -> Result<ChannelRow, AppError> {
    sqlx::query_as(select("id = $1 FOR UPDATE"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn update(
    db: impl PgExecutor<'_>,
    id: Uuid,
    name: Option<&str>,
    topic: Option<&str>,
    owner_agent_id: Option<&str>,
    archived: Option<bool>,
) -> Result<ChannelRow, AppError> {
    Ok(sqlx::query_as(returning(
        "UPDATE channels SET
            name = coalesce($2, name),
            topic = coalesce($3, topic),
            owner_agent_id = coalesce($4, owner_agent_id),
            archived = coalesce($5, archived),
            version = version + 1,
            updated_at = now()
         WHERE id = $1",
    ))
    .bind(id)
    .bind(name)
    .bind(topic)
    .bind(owner_agent_id)
    .bind(archived)
    .fetch_one(db)
    .await?)
}

pub async fn set_deleted(db: impl PgExecutor<'_>, id: Uuid, deleted: bool) -> Result<ChannelRow, AppError> {
    Ok(sqlx::query_as(returning(
        "UPDATE channels SET deleted_at = CASE WHEN $2 THEN now() END, version = version + 1, updated_at = now()
         WHERE id = $1",
    ))
    .bind(id)
    .bind(deleted)
    .fetch_one(db)
    .await?)
}

pub async fn get(db: impl PgExecutor<'_>, workspace_id: Uuid, ids: &[Uuid]) -> Result<Vec<ChannelRow>, AppError> {
    Ok(
        sqlx::query_as(select("workspace_id = $1 AND id = ANY($2) AND deleted_at IS NULL"))
            .bind(workspace_id)
            .bind(ids)
            .fetch_all(db)
            .await?,
    )
}

pub async fn list(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<ChannelRow>, AppError> {
    Ok(sqlx::query_as(select(
        "workspace_id = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR id < $2)
         ORDER BY id DESC LIMIT $3",
    ))
    .bind(workspace_id)
    .bind(after)
    .bind(limit)
    .fetch_all(db)
    .await?)
}

pub async fn erase_deleted(db: impl PgExecutor<'_>) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE channels SET name = '', topic = ''
         WHERE deleted_at < now() - interval '30 days' AND (name <> '' OR topic <> '')",
    )
    .execute(db)
    .await?;
    Ok(())
}
