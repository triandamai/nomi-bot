//! Platform admin (staff) role-based access control.
//!
//! Completely separate from workspace memberships: being an owner of a workspace never grants
//! platform admin access.

use foundation_core::AppError;
use serde::{Deserialize, Serialize};
use sqlx::PgExecutor;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "admin_role", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum AdminRole {
    Viewer,
    Support,
    Admin,
    SuperAdmin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdminPermission {
    ViewDashboard,
    ManageAuth,
    ManageMaintenance,
    ManageStorage,
    ManageUsers,
    ManageStaff,
    ManageWorkspaceRoles,
}

impl AdminRole {
    pub const ALL: &'static [AdminRole] = &[
        AdminRole::Viewer,
        AdminRole::Support,
        AdminRole::Admin,
        AdminRole::SuperAdmin,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::Support => "support",
            Self::Admin => "admin",
            Self::SuperAdmin => "super_admin",
        }
    }

    pub fn permissions(self) -> &'static [AdminPermission] {
        use AdminPermission::*;
        match self {
            Self::Viewer => &[ViewDashboard],
            Self::Support => &[ViewDashboard, ManageUsers],
            Self::Admin => &[
                ViewDashboard,
                ManageAuth,
                ManageMaintenance,
                ManageStorage,
                ManageUsers,
                ManageWorkspaceRoles,
            ],
            Self::SuperAdmin => &[
                ViewDashboard,
                ManageAuth,
                ManageMaintenance,
                ManageStorage,
                ManageUsers,
                ManageStaff,
                ManageWorkspaceRoles,
            ],
        }
    }

    pub fn has(self, permission: AdminPermission) -> bool {
        self.permissions().contains(&permission)
    }
}

pub async fn admin_role(db: impl PgExecutor<'_>, user_id: Uuid) -> Result<Option<AdminRole>, AppError> {
    let role: Option<AdminRole> = sqlx::query_scalar("SELECT role FROM admin_staff WHERE user_id = $1")
        .bind(user_id)
        .fetch_optional(db)
        .await?;
    Ok(role)
}

pub async fn is_admin(db: impl PgExecutor<'_>, user_id: Uuid) -> Result<bool, AppError> {
    Ok(admin_role(db, user_id).await?.is_some())
}

pub async fn require_admin_permission(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    permission: AdminPermission,
) -> Result<AdminRole, AppError> {
    let role = admin_role(db, user_id).await?.ok_or(AppError::Forbidden)?;
    if !role.has(permission) {
        return Err(AppError::Forbidden);
    }
    Ok(role)
}
