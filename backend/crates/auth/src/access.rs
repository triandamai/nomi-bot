//! Who may do what in a workspace. Every feature asks here before touching a workspace's data.

use foundation_core::AppError;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

/// Later ones may do everything the earlier ones may.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "workspace_role", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Member,
    Admin,
    Owner,
}

impl Role {
    pub const ALL: &'static [Role] = &[Role::Member, Role::Admin, Role::Owner];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Member => "member",
            Self::Admin => "admin",
            Self::Owner => "owner",
        }
    }

    pub fn parse(input: &str) -> Option<Self> {
        match input {
            "member" => Some(Self::Member),
            "admin" => Some(Self::Admin),
            "owner" => Some(Self::Owner),
            _ => None,
        }
    }
}

/// Fine-grained workspace permissions stored in `workspace_role_permissions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspacePermission {
    ReadData,
    WriteData,
    ManageMembers,
    ManageInvitations,
    ManageWorkspace,
    ManageRoles,
    DeleteWorkspace,
}

impl WorkspacePermission {
    pub const ALL: &'static [WorkspacePermission] = &[
        WorkspacePermission::ReadData,
        WorkspacePermission::WriteData,
        WorkspacePermission::ManageMembers,
        WorkspacePermission::ManageInvitations,
        WorkspacePermission::ManageWorkspace,
        WorkspacePermission::ManageRoles,
        WorkspacePermission::DeleteWorkspace,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadData => "read_data",
            Self::WriteData => "write_data",
            Self::ManageMembers => "manage_members",
            Self::ManageInvitations => "manage_invitations",
            Self::ManageWorkspace => "manage_workspace",
            Self::ManageRoles => "manage_roles",
            Self::DeleteWorkspace => "delete_workspace",
        }
    }

    pub fn parse(input: &str) -> Option<Self> {
        match input {
            "read_data" => Some(Self::ReadData),
            "write_data" => Some(Self::WriteData),
            "manage_members" => Some(Self::ManageMembers),
            "manage_invitations" => Some(Self::ManageInvitations),
            "manage_workspace" => Some(Self::ManageWorkspace),
            "manage_roles" => Some(Self::ManageRoles),
            "delete_workspace" => Some(Self::DeleteWorkspace),
            _ => None,
        }
    }
}

/// The person's role. `not_found` for anyone outside, so ids can't be probed, and `forbidden`
/// for a role that is too low.
pub async fn require_member(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    workspace_id: Uuid,
    at_least: Role,
) -> Result<Role, AppError> {
    let role: Option<Role> =
        sqlx::query_scalar("SELECT role FROM memberships WHERE workspace_id = $1 AND user_id = $2")
            .bind(workspace_id)
            .bind(user_id)
            .fetch_optional(db)
            .await?;
    match role {
        None => Err(AppError::NotFound),
        Some(role) if role < at_least => Err(AppError::Forbidden),
        Some(role) => Ok(role),
    }
}

/// Checks membership AND that the member's role holds the required workspace permission.
/// Outsiders still receive `not_found` so workspace ids cannot be probed.
pub async fn require_workspace_permission(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    workspace_id: Uuid,
    permission: WorkspacePermission,
) -> Result<Role, AppError> {
    let row: Option<(Role, bool)> = sqlx::query_as(
        "SELECT m.role, EXISTS (
             SELECT 1 FROM workspace_role_permissions p
             WHERE p.role = m.role AND p.permission = $3
         )
         FROM memberships m
         WHERE m.workspace_id = $1 AND m.user_id = $2",
    )
    .bind(workspace_id)
    .bind(user_id)
    .bind(permission.as_str())
    .fetch_optional(db)
    .await?;
    match row {
        None => Err(AppError::NotFound),
        Some((_, false)) => Err(AppError::Forbidden),
        Some((role, true)) => Ok(role),
    }
}

pub async fn workspace_role_permissions(db: &PgPool, role: Role) -> Result<Vec<WorkspacePermission>, AppError> {
    let rows: Vec<String> =
        sqlx::query_scalar("SELECT permission FROM workspace_role_permissions WHERE role = $1 ORDER BY permission")
            .bind(role)
            .fetch_all(db)
            .await?;
    Ok(rows.iter().filter_map(|p| WorkspacePermission::parse(p)).collect())
}

pub async fn set_workspace_role_permissions(
    db: &PgPool,
    role: Role,
    permissions: &[WorkspacePermission],
) -> Result<(), AppError> {
    // Owners must always retain role management so workspaces cannot lock themselves out.
    if role == Role::Owner && !permissions.contains(&WorkspacePermission::ManageRoles) {
        return Err(AppError::invalid("owner_requires_manage_roles", "permissions"));
    }
    let mut tx = db.begin().await?;
    sqlx::query("DELETE FROM workspace_role_permissions WHERE role = $1")
        .bind(role)
        .execute(&mut *tx)
        .await?;
    for perm in permissions {
        sqlx::query("INSERT INTO workspace_role_permissions (role, permission) VALUES ($1, $2) ON CONFLICT DO NOTHING")
            .bind(role)
            .bind(perm.as_str())
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub async fn create_workspace(
    tx: &mut PgConnection,
    id: Uuid,
    owner: Uuid,
    name: &str,
    personal: bool,
) -> Result<(), AppError> {
    sqlx::query("INSERT INTO workspaces (id, name, personal) VALUES ($1, $2, $3)")
        .bind(id)
        .bind(name)
        .bind(personal)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO memberships (workspace_id, user_id, role) VALUES ($1, $2, 'owner')")
        .bind(id)
        .bind(owner)
        .execute(tx)
        .await?;
    Ok(())
}
