use foundation_auth::Role;
use foundation_core::AppError;
use sqlx::{FromRow, PgConnection, PgExecutor};
use uuid::Uuid;

#[derive(FromRow)]
pub struct WorkspaceRow {
    pub id: Uuid,
    pub name: String,
    pub personal: bool,
    pub role: Role,
}

#[derive(FromRow)]
pub struct MemberRow {
    pub user_id: Uuid,
    pub name: String,
    pub email: String,
    pub role: Role,
}

#[derive(FromRow)]
pub struct InvitationRow {
    pub id: Uuid,
    pub workspace_name: String,
    pub email: String,
    pub role: Role,
    pub expires_at_ms: i64,
}

pub async fn list(db: impl PgExecutor<'_>, user_id: Uuid) -> Result<Vec<WorkspaceRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT w.id, w.name, w.personal, m.role FROM workspaces w JOIN memberships m ON m.workspace_id = w.id
         WHERE m.user_id = $1 ORDER BY w.personal DESC, w.name, w.id",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?)
}

pub async fn find(db: impl PgExecutor<'_>, id: Uuid, user_id: Uuid) -> Result<WorkspaceRow, AppError> {
    let row = sqlx::query_as(
        "SELECT w.id, w.name, w.personal, m.role FROM workspaces w JOIN memberships m ON m.workspace_id = w.id
         WHERE w.id = $1 AND m.user_id = $2",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(db)
    .await?;
    row.ok_or(AppError::NotFound)
}

pub async fn exists(db: impl PgExecutor<'_>, id: Uuid) -> Result<bool, AppError> {
    let found = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM workspaces WHERE id = $1)");
    Ok(found.bind(id).fetch_one(db).await?)
}

/// Makes changes to the members of one workspace take turns. Returns whether it is personal.
pub async fn lock(tx: &mut PgConnection, id: Uuid) -> Result<bool, AppError> {
    let personal = sqlx::query_scalar("SELECT personal FROM workspaces WHERE id = $1 FOR NO KEY UPDATE")
        .bind(id)
        .fetch_optional(tx)
        .await?;
    personal.ok_or(AppError::NotFound)
}

pub async fn rename(db: impl PgExecutor<'_>, id: Uuid, name: &str) -> Result<(), AppError> {
    sqlx::query("UPDATE workspaces SET name = $2 WHERE id = $1")
        .bind(id)
        .bind(name)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn members(db: impl PgExecutor<'_>, id: Uuid) -> Result<Vec<MemberRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT m.user_id, u.name, u.email, m.role FROM memberships m JOIN users u ON u.id = m.user_id
         WHERE m.workspace_id = $1 ORDER BY m.role DESC, u.name, u.id",
    )
    .bind(id)
    .fetch_all(db)
    .await?)
}

pub async fn has_other_owner(db: impl PgExecutor<'_>, id: Uuid, user_id: Uuid) -> Result<bool, AppError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM memberships WHERE workspace_id = $1 AND user_id <> $2 AND role = 'owner')",
    )
    .bind(id)
    .bind(user_id)
    .fetch_one(db)
    .await?)
}

pub async fn set_role(db: impl PgExecutor<'_>, id: Uuid, user_id: Uuid, role: Role) -> Result<(), AppError> {
    sqlx::query("UPDATE memberships SET role = $3 WHERE workspace_id = $1 AND user_id = $2")
        .bind(id)
        .bind(user_id)
        .bind(role)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn add_member(db: impl PgExecutor<'_>, id: Uuid, user_id: Uuid, role: Role) -> Result<(), AppError> {
    sqlx::query("INSERT INTO memberships (workspace_id, user_id, role) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING")
        .bind(id)
        .bind(user_id)
        .bind(role)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn remove_member(db: impl PgExecutor<'_>, id: Uuid, user_id: Uuid) -> Result<(), AppError> {
    sqlx::query("DELETE FROM memberships WHERE workspace_id = $1 AND user_id = $2")
        .bind(id)
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn is_member(db: impl PgExecutor<'_>, id: Uuid, email: &str) -> Result<bool, AppError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM memberships m JOIN users u ON u.id = m.user_id
                        WHERE m.workspace_id = $1 AND u.email = $2)",
    )
    .bind(id)
    .bind(email)
    .fetch_one(db)
    .await?)
}

const INVITATION: &str = "SELECT i.id, w.name AS workspace_name, i.email, i.role,
        (extract(epoch FROM i.expires_at) * 1000)::bigint AS expires_at_ms
    FROM invitations i JOIN workspaces w ON w.id = i.workspace_id WHERE i.expires_at > now()";

fn invitations_where(condition: &'static str) -> sqlx::AssertSqlSafe<String> {
    sqlx::AssertSqlSafe(format!("{INVITATION} AND {condition}"))
}

/// The role in an invitation that is still open.
pub async fn invited_role(db: impl PgExecutor<'_>, id: Uuid, email: &str) -> Result<Option<Role>, AppError> {
    Ok(
        sqlx::query_scalar(
            "SELECT role FROM invitations WHERE workspace_id = $1 AND email = $2 AND expires_at > now()",
        )
        .bind(id)
        .bind(email)
        .fetch_optional(db)
        .await?,
    )
}

pub async fn invite(tx: &mut PgConnection, id: Uuid, email: &str, role: Role) -> Result<InvitationRow, AppError> {
    let invitation: Uuid = sqlx::query_scalar(
        "INSERT INTO invitations (id, workspace_id, email, role, expires_at)
         VALUES ($1, $2, $3, $4, now() + interval '7 days')
         ON CONFLICT (workspace_id, email)
         DO UPDATE SET id = excluded.id, role = excluded.role, expires_at = excluded.expires_at
         RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(id)
    .bind(email)
    .bind(role)
    .fetch_one(&mut *tx)
    .await?;
    Ok(sqlx::query_as(invitations_where("i.id = $1"))
        .bind(invitation)
        .fetch_one(tx)
        .await?)
}

pub async fn invitations_of(db: impl PgExecutor<'_>, id: Uuid) -> Result<Vec<InvitationRow>, AppError> {
    let query = sqlx::query_as(invitations_where("i.workspace_id = $1 ORDER BY i.email"));
    Ok(query.bind(id).fetch_all(db).await?)
}

pub async fn invitations_for(db: impl PgExecutor<'_>, user_id: Uuid) -> Result<Vec<InvitationRow>, AppError> {
    let query = sqlx::query_as(invitations_where(
        "i.email = (SELECT email FROM users WHERE id = $1) ORDER BY i.expires_at DESC",
    ));
    Ok(query.bind(user_id).fetch_all(db).await?)
}

/// Takes the invitation away if it is open and for this person's address.
pub async fn use_invitation(
    db: impl PgExecutor<'_>,
    invitation: Uuid,
    user_id: Uuid,
) -> Result<(Uuid, Role), AppError> {
    let row = sqlx::query_as(
        "DELETE FROM invitations WHERE id = $1 AND expires_at > now()
         AND email = (SELECT email FROM users WHERE id = $2) RETURNING workspace_id, role",
    )
    .bind(invitation)
    .bind(user_id)
    .fetch_optional(db)
    .await?;
    row.ok_or(AppError::NotFound)
}

pub async fn cancel_invitation(db: impl PgExecutor<'_>, id: Uuid, invitation: Uuid) -> Result<(), AppError> {
    let gone = sqlx::query("DELETE FROM invitations WHERE id = $1 AND workspace_id = $2")
        .bind(invitation)
        .bind(id)
        .execute(db)
        .await?;
    if gone.rows_affected() == 0 {
        Err(AppError::NotFound)
    } else {
        Ok(())
    }
}
