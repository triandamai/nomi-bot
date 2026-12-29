use std::sync::{Arc, PoisonError, RwLock};

use foundation_auth::{
    AdminPermission, AdminRole, AuthRegistry, ProviderSummary, Role, WorkspacePermission, require_admin_permission,
    set_workspace_role_permissions, sign_out_everywhere, workspace_role_permissions,
};
use foundation_core::config::Storage as StorageConfig;
use foundation_core::{AppError, parse_id};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgPool;
use url::Url;
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MaintenanceState {
    pub enabled: bool,
    #[serde(default)]
    pub message: String,
    #[serde(default = "default_true")]
    pub allow_admins: bool,
}

fn default_true() -> bool {
    true
}

impl Default for MaintenanceState {
    fn default() -> Self {
        Self {
            enabled: false,
            message: String::new(),
            allow_admins: true,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct StorageConfigView {
    pub enabled: bool,
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key: String,
    pub has_secret_key: bool,
    pub largest_file: i64,
    pub largest_workspace: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct StorageConfigInput {
    pub enabled: bool,
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub bucket: String,
    #[serde(default)]
    pub access_key: String,
    #[serde(default)]
    pub secret_key: Option<String>,
    #[serde(default)]
    pub largest_file: Option<i64>,
    #[serde(default)]
    pub largest_workspace: Option<i64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AdminMe {
    pub user_id: String,
    pub role: AdminRole,
    pub permissions: Vec<AdminPermission>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AdminRoleInfo {
    pub role: AdminRole,
    pub permissions: Vec<AdminPermission>,
}

#[derive(Clone, Debug, Serialize)]
pub struct StaffMember {
    pub user_id: String,
    pub email: String,
    pub name: String,
    pub role: AdminRole,
    pub permissions: Vec<AdminPermission>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AdminUser {
    pub id: String,
    pub email: String,
    pub name: String,
    pub suspended: bool,
    pub created_at_ms: i64,
    pub workspace_count: i64,
    pub providers: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct WorkspaceRoleInfo {
    pub role: Role,
    pub permissions: Vec<WorkspacePermission>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AuditLogEntry {
    pub id: String,
    pub actor_id: String,
    pub actor_email: String,
    pub action: String,
    pub target: String,
    pub details: Value,
    pub created_at_ms: i64,
}

#[derive(Clone)]
pub struct Admin {
    db: PgPool,
    registry: Arc<AuthRegistry>,
    storage: Arc<RwLock<Option<StorageConfig>>>,
}

impl Admin {
    pub fn new(db: PgPool, registry: Arc<AuthRegistry>, storage: Option<StorageConfig>) -> Self {
        Self {
            db,
            registry,
            storage: Arc::new(RwLock::new(storage)),
        }
    }

    pub fn db(&self) -> &PgPool {
        &self.db
    }

    pub fn registry(&self) -> &Arc<AuthRegistry> {
        &self.registry
    }

    /// Shared live storage config handle so `Files` picks up admin storage changes without restart.
    pub fn storage_handle(&self) -> Arc<RwLock<Option<StorageConfig>>> {
        self.storage.clone()
    }

    async fn record_audit(&self, actor: Uuid, action: &str, target: &str, details: Value) {
        let _ = sqlx::query(
            "INSERT INTO admin_audit_logs (id, actor_id, action, target, details) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(actor)
        .bind(action)
        .bind(target)
        .bind(details)
        .execute(&self.db)
        .await;
    }

    /// Promotes the given email to `super_admin` if no `super_admin` exists yet.
    pub async fn bootstrap_super_admin(&self, email: &str) -> Result<bool, AppError> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM admin_staff WHERE role = 'super_admin'")
            .fetch_one(&self.db)
            .await?;
        if count > 0 {
            return Ok(false);
        }
        let user_id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
            .bind(email.trim().to_lowercase())
            .fetch_optional(&self.db)
            .await?;
        let Some(user_id) = user_id else {
            return Ok(false);
        };
        sqlx::query(
            "INSERT INTO admin_staff (user_id, role, updated_at) VALUES ($1, 'super_admin', now())
             ON CONFLICT (user_id) DO UPDATE SET role = 'super_admin', updated_at = now()",
        )
        .bind(user_id)
        .execute(&self.db)
        .await?;
        Ok(true)
    }

    pub async fn list_audit_logs(&self, actor: Uuid, limit: i64, offset: i64) -> Result<Vec<AuditLogEntry>, AppError> {
        require_admin_permission(&self.db, actor, AdminPermission::ViewDashboard).await?;
        let limit = limit.clamp(1, 200);
        let offset = offset.max(0);
        type Row = (Uuid, Uuid, String, String, String, Value, i64);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT l.id, l.actor_id, u.email, l.action, l.target, l.details,
                    (extract(epoch FROM l.created_at) * 1000)::bigint
             FROM admin_audit_logs l
             JOIN users u ON u.id = l.actor_id
             ORDER BY l.created_at DESC, l.id DESC
             LIMIT $1 OFFSET $2",
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.db)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, actor_id, actor_email, action, target, details, created_at_ms)| AuditLogEntry {
                    id: id.to_string(),
                    actor_id: actor_id.to_string(),
                    actor_email,
                    action,
                    target,
                    details,
                    created_at_ms,
                },
            )
            .collect())
    }

    pub async fn me(&self, actor: Uuid) -> Result<AdminMe, AppError> {
        let role = require_admin_permission(&self.db, actor, AdminPermission::ViewDashboard).await?;
        Ok(AdminMe {
            user_id: actor.to_string(),
            role,
            permissions: role.permissions().to_vec(),
        })
    }

    // --- Auth providers ---

    pub async fn list_providers(&self, actor: Uuid) -> Result<Vec<ProviderSummary>, AppError> {
        require_admin_permission(&self.db, actor, AdminPermission::ViewDashboard).await?;
        self.registry.list(&self.db).await
    }

    pub async fn update_provider(
        &self,
        actor: Uuid,
        provider_id: &str,
        enabled: bool,
        config: Option<Value>,
    ) -> Result<ProviderSummary, AppError> {
        require_admin_permission(&self.db, actor, AdminPermission::ManageAuth).await?;
        let updated = self
            .registry
            .update_provider(&self.db, provider_id, enabled, config, actor)
            .await?;
        self.record_audit(
            actor,
            "auth.provider.update",
            provider_id,
            json!({ "enabled": enabled, "configured": updated.configured }),
        )
        .await;
        Ok(updated)
    }

    // --- Maintenance mode ---

    pub async fn maintenance_public(&self) -> Result<MaintenanceState, AppError> {
        let row: Option<Value> = sqlx::query_scalar("SELECT value FROM system_settings WHERE key = 'maintenance'")
            .fetch_optional(&self.db)
            .await?;
        let state = row
            .and_then(|value| serde_json::from_value::<MaintenanceState>(value).ok())
            .unwrap_or_default();
        Ok(state)
    }

    pub async fn get_maintenance(&self, actor: Uuid) -> Result<MaintenanceState, AppError> {
        require_admin_permission(&self.db, actor, AdminPermission::ViewDashboard).await?;
        self.maintenance_public().await
    }

    pub async fn set_maintenance(&self, actor: Uuid, input: MaintenanceState) -> Result<MaintenanceState, AppError> {
        require_admin_permission(&self.db, actor, AdminPermission::ManageMaintenance).await?;
        let cleaned = MaintenanceState {
            enabled: input.enabled,
            message: input.message.trim().chars().take(500).collect(),
            allow_admins: input.allow_admins,
        };
        let value = serde_json::to_value(&cleaned).map_err(|error| AppError::Internal(error.into()))?;
        sqlx::query(
            "INSERT INTO system_settings (key, value, updated_at, updated_by)
             VALUES ('maintenance', $1, now(), $2)
             ON CONFLICT (key) DO UPDATE
             SET value = excluded.value, updated_at = now(), updated_by = excluded.updated_by",
        )
        .bind(&value)
        .bind(actor)
        .execute(&self.db)
        .await?;
        self.record_audit(actor, "maintenance.update", "maintenance", value)
            .await;
        Ok(cleaned)
    }

    // --- Storage configuration ---

    pub async fn get_storage(&self, actor: Uuid) -> Result<StorageConfigView, AppError> {
        require_admin_permission(&self.db, actor, AdminPermission::ViewDashboard).await?;
        self.load_storage_view().await
    }

    pub async fn set_storage(&self, actor: Uuid, input: StorageConfigInput) -> Result<StorageConfigView, AppError> {
        require_admin_permission(&self.db, actor, AdminPermission::ManageStorage).await?;
        let existing = self.storage.read().unwrap_or_else(PoisonError::into_inner).clone();
        if !input.enabled {
            sqlx::query(
                "INSERT INTO system_settings (key, value, updated_at, updated_by)
                 VALUES ('storage', $1, now(), $2)
                 ON CONFLICT (key) DO UPDATE
                 SET value = excluded.value, updated_at = now(), updated_by = excluded.updated_by",
            )
            .bind(json!({ "enabled": false }))
            .bind(actor)
            .execute(&self.db)
            .await?;
            *self.storage.write().unwrap_or_else(PoisonError::into_inner) = None;
            self.record_audit(actor, "storage.update", "storage", json!({ "enabled": false }))
                .await;
            return self.load_storage_view().await;
        }

        let endpoint = input.endpoint.trim().to_owned();
        let parsed = Url::parse(&endpoint).map_err(|_| AppError::invalid("invalid_endpoint", "endpoint"))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(AppError::invalid("invalid_endpoint", "endpoint"));
        }
        let bucket = input.bucket.trim().to_owned();
        if bucket.is_empty() {
            return Err(AppError::invalid("bucket_required", "bucket"));
        }
        let access_key = input.access_key.trim().to_owned();
        if access_key.is_empty() {
            return Err(AppError::invalid("access_key_required", "access_key"));
        }
        let secret_key = input
            .secret_key
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .or_else(|| existing.as_ref().map(|s| s.secret_key.clone()))
            .ok_or_else(|| AppError::invalid("secret_key_required", "secret_key"))?;
        let region = if input.region.trim().is_empty() {
            "auto".to_owned()
        } else {
            input.region.trim().to_owned()
        };
        let largest_file = input
            .largest_file
            .or_else(|| existing.as_ref().map(|s| s.largest_file))
            .unwrap_or(50 * 1024 * 1024);
        let largest_workspace = input
            .largest_workspace
            .or_else(|| existing.as_ref().map(|s| s.largest_workspace))
            .unwrap_or(1024 * 1024 * 1024);
        if largest_file <= 0 || largest_workspace < largest_file {
            return Err(AppError::invalid("invalid_limits", "largest_file"));
        }

        let stored = json!({
            "enabled": true,
            "endpoint": endpoint,
            "region": region,
            "bucket": bucket,
            "access_key": access_key,
            "secret_key": secret_key,
            "largest_file": largest_file,
            "largest_workspace": largest_workspace,
        });
        sqlx::query(
            "INSERT INTO system_settings (key, value, updated_at, updated_by)
             VALUES ('storage', $1, now(), $2)
             ON CONFLICT (key) DO UPDATE
             SET value = excluded.value, updated_at = now(), updated_by = excluded.updated_by",
        )
        .bind(&stored)
        .bind(actor)
        .execute(&self.db)
        .await?;

        self.record_audit(
            actor,
            "storage.update",
            &bucket,
            json!({ "enabled": true, "endpoint": endpoint, "region": region, "largest_file": largest_file }),
        )
        .await;
        *self.storage.write().unwrap_or_else(PoisonError::into_inner) = Some(StorageConfig {
            endpoint,
            region,
            bucket,
            access_key,
            secret_key,
            largest_file,
            largest_workspace,
        });
        self.load_storage_view().await
    }

    async fn load_storage_view(&self) -> Result<StorageConfigView, AppError> {
        let row: Option<Value> = sqlx::query_scalar("SELECT value FROM system_settings WHERE key = 'storage'")
            .fetch_optional(&self.db)
            .await?;
        if let Some(val) = row
            && let Some(obj) = val.as_object()
        {
            let enabled = obj.get("enabled").and_then(Value::as_bool).unwrap_or(false);
            return Ok(StorageConfigView {
                enabled,
                endpoint: obj.get("endpoint").and_then(Value::as_str).unwrap_or_default().into(),
                region: obj.get("region").and_then(Value::as_str).unwrap_or_default().into(),
                bucket: obj.get("bucket").and_then(Value::as_str).unwrap_or_default().into(),
                access_key: obj.get("access_key").and_then(Value::as_str).unwrap_or_default().into(),
                has_secret_key: obj
                    .get("secret_key")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.is_empty()),
                largest_file: obj.get("largest_file").and_then(Value::as_i64).unwrap_or(0),
                largest_workspace: obj.get("largest_workspace").and_then(Value::as_i64).unwrap_or(0),
            });
        }
        let guard = self.storage.read().unwrap_or_else(PoisonError::into_inner);
        Ok(match guard.as_ref() {
            Some(s) => StorageConfigView {
                enabled: true,
                endpoint: s.endpoint.clone(),
                region: s.region.clone(),
                bucket: s.bucket.clone(),
                access_key: s.access_key.clone(),
                has_secret_key: !s.secret_key.is_empty(),
                largest_file: s.largest_file,
                largest_workspace: s.largest_workspace,
            },
            None => StorageConfigView {
                enabled: false,
                endpoint: String::new(),
                region: String::new(),
                bucket: String::new(),
                access_key: String::new(),
                has_secret_key: false,
                largest_file: 0,
                largest_workspace: 0,
            },
        })
    }

    // --- User management ---

    pub async fn list_users(
        &self,
        actor: Uuid,
        query: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<AdminUser>, AppError> {
        require_admin_permission(&self.db, actor, AdminPermission::ViewDashboard).await?;
        let limit = limit.clamp(1, 200);
        let offset = offset.max(0);
        let pattern = query
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(|q| format!("%{}%", q.to_lowercase()));
        type Row = (Uuid, String, String, bool, i64, i64, Vec<String>);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT
                u.id,
                u.email,
                u.name,
                u.suspended_at IS NOT NULL,
                (extract(epoch FROM u.created_at) * 1000)::bigint,
                (SELECT COUNT(*) FROM memberships m WHERE m.user_id = u.id),
                COALESCE(ARRAY(SELECT ai.provider FROM auth_identities ai WHERE ai.user_id = u.id ORDER BY ai.provider), ARRAY[]::text[])
             FROM users u
             WHERE ($1::text IS NULL OR lower(u.email) LIKE $1 OR lower(u.name) LIKE $1)
             ORDER BY u.created_at DESC, u.id DESC
             LIMIT $2 OFFSET $3",
        )
        .bind(pattern)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.db)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, email, name, suspended, created_at_ms, workspace_count, providers)| AdminUser {
                    id: id.to_string(),
                    email,
                    name,
                    suspended,
                    created_at_ms,
                    workspace_count,
                    providers,
                },
            )
            .collect())
    }

    pub async fn set_user_suspended(&self, actor: Uuid, target_id: &str, suspended: bool) -> Result<(), AppError> {
        let actor_role = require_admin_permission(&self.db, actor, AdminPermission::ManageUsers).await?;
        let target = parse_id(target_id)?;
        if target == actor && suspended {
            return Err(AppError::Conflict("cannot_suspend_self"));
        }
        let target_admin: Option<AdminRole> = sqlx::query_scalar("SELECT role FROM admin_staff WHERE user_id = $1")
            .bind(target)
            .fetch_optional(&self.db)
            .await?;
        if let Some(target_role) = target_admin
            && target_role >= actor_role
        {
            return Err(AppError::Forbidden);
        }
        let mut tx = self.db.begin().await?;
        let updated = if suspended {
            sqlx::query("UPDATE users SET suspended_at = now() WHERE id = $1")
                .bind(target)
                .execute(&mut *tx)
                .await?
        } else {
            sqlx::query("UPDATE users SET suspended_at = NULL WHERE id = $1")
                .bind(target)
                .execute(&mut *tx)
                .await?
        };
        if updated.rows_affected() == 0 {
            return Err(AppError::NotFound);
        }
        if suspended {
            sign_out_everywhere(&mut tx, target).await?;
        }
        tx.commit().await?;
        self.record_audit(
            actor,
            if suspended { "user.suspend" } else { "user.unsuspend" },
            &target.to_string(),
            json!({}),
        )
        .await;
        Ok(())
    }

    pub async fn force_sign_out_user(&self, actor: Uuid, target_id: &str) -> Result<(), AppError> {
        require_admin_permission(&self.db, actor, AdminPermission::ManageUsers).await?;
        let target = parse_id(target_id)?;
        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1)")
            .bind(target)
            .fetch_one(&self.db)
            .await?;
        if !exists {
            return Err(AppError::NotFound);
        }
        let mut tx = self.db.begin().await?;
        sign_out_everywhere(&mut tx, target).await?;
        tx.commit().await?;
        self.record_audit(actor, "user.sign_out", &target.to_string(), json!({}))
            .await;
        Ok(())
    }

    // --- Admin staff RBAC management ---

    pub async fn list_admin_roles(&self, actor: Uuid) -> Result<Vec<AdminRoleInfo>, AppError> {
        require_admin_permission(&self.db, actor, AdminPermission::ViewDashboard).await?;
        Ok(AdminRole::ALL
            .iter()
            .map(|&role| AdminRoleInfo {
                role,
                permissions: role.permissions().to_vec(),
            })
            .collect())
    }

    pub async fn list_staff(&self, actor: Uuid) -> Result<Vec<StaffMember>, AppError> {
        require_admin_permission(&self.db, actor, AdminPermission::ViewDashboard).await?;
        let rows: Vec<(Uuid, String, String, AdminRole)> = sqlx::query_as(
            "SELECT s.user_id, u.email, u.name, s.role
             FROM admin_staff s
             JOIN users u ON u.id = s.user_id
             ORDER BY s.role DESC, u.email ASC",
        )
        .fetch_all(&self.db)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(user_id, email, name, role)| StaffMember {
                user_id: user_id.to_string(),
                email,
                name,
                role,
                permissions: role.permissions().to_vec(),
            })
            .collect())
    }

    pub async fn assign_staff(&self, actor: Uuid, target_id: &str, role: AdminRole) -> Result<StaffMember, AppError> {
        require_admin_permission(&self.db, actor, AdminPermission::ManageStaff).await?;
        let target = parse_id(target_id)?;
        let mut tx = self.db.begin().await?;
        let user_row: Option<(String, String)> = sqlx::query_as("SELECT email, name FROM users WHERE id = $1")
            .bind(target)
            .fetch_optional(&mut *tx)
            .await?;
        let (email, name) = user_row.ok_or(AppError::NotFound)?;

        // Prevent demoting the last super_admin.
        let current_role: Option<AdminRole> =
            sqlx::query_scalar("SELECT role FROM admin_staff WHERE user_id = $1 FOR UPDATE")
                .bind(target)
                .fetch_optional(&mut *tx)
                .await?;
        if current_role == Some(AdminRole::SuperAdmin) && role != AdminRole::SuperAdmin {
            let others: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM admin_staff WHERE role = 'super_admin' AND user_id != $1")
                    .bind(target)
                    .fetch_one(&mut *tx)
                    .await?;
            if others == 0 {
                return Err(AppError::Conflict("last_super_admin"));
            }
        }

        sqlx::query(
            "INSERT INTO admin_staff (user_id, role, assigned_by, updated_at)
             VALUES ($1, $2, $3, now())
             ON CONFLICT (user_id) DO UPDATE
             SET role = excluded.role, assigned_by = excluded.assigned_by, updated_at = now()",
        )
        .bind(target)
        .bind(role)
        .bind(actor)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.record_audit(
            actor,
            "staff.assign",
            &target.to_string(),
            json!({ "role": role.as_str() }),
        )
        .await;

        Ok(StaffMember {
            user_id: target.to_string(),
            email,
            name,
            role,
            permissions: role.permissions().to_vec(),
        })
    }

    pub async fn remove_staff(&self, actor: Uuid, target_id: &str) -> Result<(), AppError> {
        require_admin_permission(&self.db, actor, AdminPermission::ManageStaff).await?;
        let target = parse_id(target_id)?;
        let mut tx = self.db.begin().await?;
        let current_role: Option<AdminRole> =
            sqlx::query_scalar("SELECT role FROM admin_staff WHERE user_id = $1 FOR UPDATE")
                .bind(target)
                .fetch_optional(&mut *tx)
                .await?;
        let current_role = current_role.ok_or(AppError::NotFound)?;
        if current_role == AdminRole::SuperAdmin {
            let others: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM admin_staff WHERE role = 'super_admin' AND user_id != $1")
                    .bind(target)
                    .fetch_one(&mut *tx)
                    .await?;
            if others == 0 {
                return Err(AppError::Conflict("last_super_admin"));
            }
        }
        sqlx::query("DELETE FROM admin_staff WHERE user_id = $1")
            .bind(target)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.record_audit(actor, "staff.remove", &target.to_string(), json!({}))
            .await;
        Ok(())
    }

    // --- Workspace RBAC management ---

    pub async fn list_workspace_roles(&self, actor: Uuid) -> Result<Vec<WorkspaceRoleInfo>, AppError> {
        require_admin_permission(&self.db, actor, AdminPermission::ViewDashboard).await?;
        let mut out = Vec::with_capacity(Role::ALL.len());
        for &role in Role::ALL {
            let permissions = workspace_role_permissions(&self.db, role).await?;
            out.push(WorkspaceRoleInfo { role, permissions });
        }
        Ok(out)
    }

    pub async fn update_workspace_role(
        &self,
        actor: Uuid,
        role_name: &str,
        permissions: Vec<WorkspacePermission>,
    ) -> Result<WorkspaceRoleInfo, AppError> {
        require_admin_permission(&self.db, actor, AdminPermission::ManageWorkspaceRoles).await?;
        let role = Role::parse(role_name).ok_or_else(|| AppError::invalid("invalid_role", "role"))?;
        set_workspace_role_permissions(&self.db, role, &permissions).await?;
        let updated = workspace_role_permissions(&self.db, role).await?;
        self.record_audit(
            actor,
            "workspace.role.update",
            role.as_str(),
            json!({ "permissions": updated }),
        )
        .await;
        Ok(WorkspaceRoleInfo {
            role,
            permissions: updated,
        })
    }
}
