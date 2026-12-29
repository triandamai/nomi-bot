use foundation_core::AppError;
use sqlx::{AssertSqlSafe, FromRow, PgConnection, PgExecutor};
use uuid::Uuid;

#[derive(FromRow)]
pub struct FileRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub added_by: Option<Uuid>,
    pub owner_feature: String,
    pub owner_id: Uuid,
    pub name: String,
    #[sqlx(rename = "type")]
    pub kind: String,
    pub size: i64,
    pub ready: bool,
    pub has_preview: bool,
    pub upload: Option<String>,
    pub version: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
    /// Deleted so long ago that its bytes are gone, or about to be.
    pub erased: bool,
}

const COLUMNS: &str = "id, workspace_id, added_by, owner_feature, owner_id, name, type, size, ready, has_preview,
    upload, version, (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms,
    deleted_at IS NOT NULL AS deleted,
    coalesce(deleted_at < now() - interval '30 days', false) AS erased";

fn returning(statement: &str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("{statement} RETURNING {COLUMNS}"))
}

fn select(condition: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("SELECT {COLUMNS} FROM files WHERE {condition}"))
}

pub struct NewFile<'a> {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub added_by: Uuid,
    pub owner_feature: &'static str,
    pub owner_id: Uuid,
    pub name: &'a str,
    pub kind: &'a str,
    pub size: i64,
}

/// `None` when the id is in use already.
pub async fn insert(db: impl PgExecutor<'_>, file: NewFile<'_>) -> Result<Option<FileRow>, AppError> {
    let statement = returning(
        "INSERT INTO files (id, workspace_id, added_by, owner_feature, owner_id, name, type, size)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT DO NOTHING",
    );
    let query = sqlx::query_as(statement)
        .bind(file.id)
        .bind(file.workspace_id)
        .bind(file.added_by)
        .bind(file.owner_feature)
        .bind(file.owner_id)
        .bind(file.name)
        .bind(file.kind)
        .bind(file.size);
    Ok(query.fetch_optional(db).await?)
}

/// What the files of a workspace take together, and how many this owner has. Others who add files
/// to the workspace wait until the transaction ends, so they can't pass a limit together.
pub async fn in_use(tx: &mut PgConnection, workspace_id: Uuid, owner_id: Uuid) -> Result<(i64, i64), AppError> {
    sqlx::query("SELECT 1 FROM workspaces WHERE id = $1 FOR NO KEY UPDATE")
        .bind(workspace_id)
        .execute(&mut *tx)
        .await?;
    let query = sqlx::query_as(
        "SELECT coalesce(sum(size), 0)::bigint, count(*) FILTER (WHERE owner_id = $2)
         FROM files WHERE workspace_id = $1 AND deleted_at IS NULL",
    );
    Ok(query.bind(workspace_id).bind(owner_id).fetch_one(tx).await?)
}

/// `feature` is one of ours, never what someone sent.
pub async fn owner_is_there(
    db: impl PgExecutor<'_>,
    feature: &'static str,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<bool, AppError> {
    let statement = AssertSqlSafe(format!(
        "SELECT EXISTS (SELECT 1 FROM {feature} WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL)"
    ));
    Ok(sqlx::query_scalar(statement)
        .bind(id)
        .bind(workspace_id)
        .fetch_one(db)
        .await?)
}

/// Also finds deleted ones.
pub async fn find(db: impl PgExecutor<'_>, id: Uuid) -> Result<FileRow, AppError> {
    let row = sqlx::query_as(select("id = $1")).bind(id).fetch_optional(db).await?;
    row.ok_or(AppError::NotFound)
}

/// The same, and others can't change it until the transaction ends.
pub async fn lock(db: impl PgExecutor<'_>, id: Uuid) -> Result<FileRow, AppError> {
    let row = sqlx::query_as(select("id = $1 FOR UPDATE"))
        .bind(id)
        .fetch_optional(db)
        .await?;
    row.ok_or(AppError::NotFound)
}

/// Remembers an upload, unless another one took the place of `before` meanwhile.
pub async fn set_upload(
    db: impl PgExecutor<'_>,
    id: Uuid,
    before: Option<&str>,
    upload: &str,
) -> Result<bool, AppError> {
    let query = sqlx::query(
        "UPDATE files SET upload = $3
         WHERE id = $1 AND upload IS NOT DISTINCT FROM $2 AND NOT ready AND deleted_at IS NULL",
    );
    let done = query.bind(id).bind(before).bind(upload).execute(db).await?;
    Ok(done.rows_affected() == 1)
}

pub async fn set_ready(db: impl PgExecutor<'_>, id: Uuid, has_preview: bool) -> Result<FileRow, AppError> {
    let statement = returning(
        "UPDATE files SET ready = true, has_preview = $2, upload = NULL, version = version + 1, updated_at = now()
         WHERE id = $1",
    );
    Ok(sqlx::query_as(statement)
        .bind(id)
        .bind(has_preview)
        .fetch_one(db)
        .await?)
}

pub async fn set_deleted(db: impl PgExecutor<'_>, id: Uuid, deleted: bool) -> Result<FileRow, AppError> {
    let statement = returning(
        "UPDATE files SET deleted_at = CASE WHEN $2 THEN now() END, version = version + 1, updated_at = now()
         WHERE id = $1",
    );
    Ok(sqlx::query_as(statement).bind(id).bind(deleted).fetch_one(db).await?)
}

pub async fn get(db: impl PgExecutor<'_>, workspace_id: Uuid, ids: &[Uuid]) -> Result<Vec<FileRow>, AppError> {
    let query = sqlx::query_as(select("workspace_id = $1 AND id = ANY($2) AND deleted_at IS NULL"));
    Ok(query.bind(workspace_id).bind(ids).fetch_all(db).await?)
}

/// Newest first, since ids start with the time they were made.
pub async fn list(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    owner_id: Option<Uuid>,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<FileRow>, AppError> {
    let query = sqlx::query_as(select(
        "workspace_id = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR id < $2)
         AND ($3::uuid IS NULL OR owner_id = $3) ORDER BY id DESC LIMIT $4",
    ));
    Ok(query
        .bind(workspace_id)
        .bind(after)
        .bind(owner_id)
        .bind(limit)
        .fetch_all(db)
        .await?)
}

/// Deletes files whose owner is gone for good. They count as deleted when the owner was, so they
/// are erased along with it.
pub async fn delete_with_owner(db: impl PgExecutor<'_>, feature: &'static str) -> Result<Vec<FileRow>, AppError> {
    let statement = returning(&format!(
        "UPDATE files SET version = version + 1, updated_at = now(),
            deleted_at = (SELECT deleted_at FROM {feature} WHERE id = files.owner_id)
         WHERE id IN (
            SELECT f.id FROM files f JOIN {feature} owner ON owner.id = f.owner_id
            WHERE f.owner_feature = $1 AND f.deleted_at IS NULL AND owner.deleted_at < now() - interval '30 days'
            LIMIT 100 FOR UPDATE OF f SKIP LOCKED)"
    ));
    Ok(sqlx::query_as(statement).bind(feature).fetch_all(db).await?)
}

/// Deletes files that were announced 30 days ago and never arrived.
pub async fn delete_never_arrived(db: impl PgExecutor<'_>) -> Result<Vec<FileRow>, AppError> {
    let statement = returning(
        "UPDATE files SET version = version + 1, updated_at = now(), deleted_at = created_at
         WHERE id IN (
            SELECT id FROM files
            WHERE NOT ready AND deleted_at IS NULL AND created_at < now() - interval '30 days'
            LIMIT 100 FOR UPDATE SKIP LOCKED)",
    );
    Ok(sqlx::query_as(statement).fetch_all(db).await?)
}

/// Files whose bytes have to go.
pub async fn to_erase(db: impl PgExecutor<'_>) -> Result<Vec<FileRow>, AppError> {
    let query = sqlx::query_as(select(
        "deleted_at < now() - interval '30 days' AND name <> '' ORDER BY deleted_at LIMIT 100",
    ));
    Ok(query.fetch_all(db).await?)
}

pub async fn set_erased(db: impl PgExecutor<'_>, id: Uuid) -> Result<(), AppError> {
    sqlx::query("UPDATE files SET name = '', type = '', upload = NULL WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}
