use std::sync::Arc;

use foundation_auth::{Accounts, AdminPermission, AdminRole, ProviderKind, ProviderSummary, WorkspacePermission};
use foundation_core::{AppError, RequestContext};
use foundation_proto::accounts::NewDevice;
use foundation_proto::admin::{
    AdminDone, AdminHandler, AdminMe, AdminMeRequest, AdminProvider, AdminProviderList, AdminRoleInfo, AdminRoleList,
    AdminUser, AdminUserList, AssignStaffRequest, AuditLogEntry, AuditLogList, ConfirmOAuthRequest,
    GetMaintenanceRequest, GetStorageRequest, ListAdminProvidersRequest, ListAdminRolesRequest, ListAuditLogsRequest,
    ListPublicProvidersRequest, ListStaffRequest, ListUsersRequest, ListWorkspaceRolesRequest, MaintenanceState,
    OAuthConfirmed, OAuthPage, OAuthSession, PublicMaintenance, PublicProvider, PublicProviderList, SetStorageRequest,
    SignInWithOAuthRequest, StaffList, StaffMember, StartOAuthRequest, StatusRequest, StorageConfig,
    UpdateProviderRequest, UpdateWorkspaceRoleRequest, UserTargetRequest, WorkspaceRole, WorkspaceRoleList,
};
use serde_json::Value;
use uuid::Uuid;

use crate::service::{self, Admin, StorageConfigInput, StorageConfigView};

/// Protobuf RPC feature handler for `/api/admin/{Method}`.
#[derive(Clone)]
pub struct AdminFeature {
    admin: Admin,
    accounts: Arc<Accounts>,
}

impl AdminFeature {
    pub fn new(admin: Admin, accounts: Arc<Accounts>) -> Self {
        Self { admin, accounts }
    }
}

fn actor(ctx: &RequestContext) -> Result<Uuid, AppError> {
    Ok(ctx.signed_in.ok_or(AppError::SignedOut)?.user_id)
}

fn provider_kind_str(kind: ProviderKind) -> String {
    match kind {
        ProviderKind::Credentials => "credentials".to_string(),
        ProviderKind::OAuth => "oauth".to_string(),
    }
}

fn admin_permission_str(perm: AdminPermission) -> String {
    serde_json::to_value(perm)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn to_proto_provider(p: ProviderSummary) -> AdminProvider {
    AdminProvider {
        id: p.id.to_string(),
        display_name: p.display_name.to_string(),
        kind: provider_kind_str(p.kind),
        enabled: p.enabled,
        configured: p.configured,
        config_json: serde_json::to_string(&p.config).unwrap_or_else(|_| "{}".to_string()),
        page: p.page.unwrap_or_default(),
    }
}

fn to_proto_storage(v: StorageConfigView) -> StorageConfig {
    StorageConfig {
        enabled: v.enabled,
        endpoint: v.endpoint,
        region: v.region,
        bucket: v.bucket,
        access_key: v.access_key,
        has_secret_key: v.has_secret_key,
        largest_file: v.largest_file,
        largest_workspace: v.largest_workspace,
    }
}

fn parse_admin_role(raw: &str) -> Result<AdminRole, AppError> {
    serde_json::from_value(Value::String(raw.to_string())).map_err(|_| AppError::invalid("invalid", "role"))
}

fn parse_workspace_permission(raw: &str) -> Result<WorkspacePermission, AppError> {
    serde_json::from_value(Value::String(raw.to_string())).map_err(|_| AppError::invalid("invalid", "permissions"))
}

impl AdminHandler for AdminFeature {
    type Context = RequestContext;
    type Error = AppError;

    async fn status(&self, _ctx: &Self::Context, _request: StatusRequest) -> Result<PublicMaintenance, Self::Error> {
        let m = self.admin.maintenance_public().await?;
        Ok(PublicMaintenance {
            enabled: m.enabled,
            message: m.message,
        })
    }

    async fn list_public_providers(
        &self,
        _ctx: &Self::Context,
        _request: ListPublicProvidersRequest,
    ) -> Result<PublicProviderList, Self::Error> {
        let all = self.admin.registry().list(self.admin.db()).await?;
        let providers = all
            .into_iter()
            .filter(|p| p.enabled && p.configured)
            .map(|p| PublicProvider {
                id: p.id.to_string(),
                display_name: p.display_name.to_string(),
                kind: provider_kind_str(p.kind),
                page: p.page.unwrap_or_default(),
            })
            .collect();
        Ok(PublicProviderList { providers })
    }

    async fn start_o_auth(&self, _ctx: &Self::Context, request: StartOAuthRequest) -> Result<OAuthPage, Self::Error> {
        let url = self
            .accounts
            .start_oauth(&request.provider, &request.state, &request.code_challenge)
            .await?;
        Ok(OAuthPage { url })
    }

    async fn confirm_o_auth(
        &self,
        _ctx: &Self::Context,
        request: ConfirmOAuthRequest,
    ) -> Result<OAuthConfirmed, Self::Error> {
        let code = self
            .accounts
            .confirm_oauth(&request.provider, &request.code, &request.verifier, &request.challenge)
            .await?;
        Ok(OAuthConfirmed { code })
    }

    async fn sign_in_with_o_auth(
        &self,
        _ctx: &Self::Context,
        request: SignInWithOAuthRequest,
    ) -> Result<OAuthSession, Self::Error> {
        let session = self
            .accounts
            .sign_in_with_oauth(
                &request.provider,
                &request.code,
                &request.verifier,
                Some(NewDevice {
                    name: request.device_name,
                    platform: request.platform,
                }),
            )
            .await?;
        Ok(OAuthSession {
            access_token: session.access_token,
            refresh_token: session.refresh_token,
            device_id: session.device_id,
            access_expires_at_ms: session.access_expires_at_ms,
        })
    }

    async fn me(&self, ctx: &Self::Context, _request: AdminMeRequest) -> Result<AdminMe, Self::Error> {
        let info = self.admin.me(actor(ctx)?).await?;
        Ok(AdminMe {
            user_id: info.user_id,
            role: info.role.as_str().to_string(),
            permissions: info.permissions.into_iter().map(admin_permission_str).collect(),
        })
    }

    async fn list_providers(
        &self,
        ctx: &Self::Context,
        _request: ListAdminProvidersRequest,
    ) -> Result<AdminProviderList, Self::Error> {
        let providers = self
            .admin
            .list_providers(actor(ctx)?)
            .await?
            .into_iter()
            .map(to_proto_provider)
            .collect();
        Ok(AdminProviderList { providers })
    }

    async fn update_provider(
        &self,
        ctx: &Self::Context,
        request: UpdateProviderRequest,
    ) -> Result<AdminProvider, Self::Error> {
        let config = match request.config_json {
            Some(raw) if !raw.trim().is_empty() => {
                let parsed: Value = serde_json::from_str(&raw).map_err(|_| AppError::invalid("invalid", "config"))?;
                Some(parsed)
            }
            _ => None,
        };
        let updated = self
            .admin
            .update_provider(actor(ctx)?, &request.id, request.enabled, config)
            .await?;
        Ok(to_proto_provider(updated))
    }

    async fn get_maintenance(
        &self,
        ctx: &Self::Context,
        _request: GetMaintenanceRequest,
    ) -> Result<MaintenanceState, Self::Error> {
        let m = self.admin.get_maintenance(actor(ctx)?).await?;
        Ok(MaintenanceState {
            enabled: m.enabled,
            message: m.message,
            allow_admins: m.allow_admins,
        })
    }

    async fn set_maintenance(
        &self,
        ctx: &Self::Context,
        request: MaintenanceState,
    ) -> Result<MaintenanceState, Self::Error> {
        let updated = self
            .admin
            .set_maintenance(
                actor(ctx)?,
                service::MaintenanceState {
                    enabled: request.enabled,
                    message: request.message,
                    allow_admins: request.allow_admins,
                },
            )
            .await?;
        Ok(MaintenanceState {
            enabled: updated.enabled,
            message: updated.message,
            allow_admins: updated.allow_admins,
        })
    }

    async fn get_storage(
        &self,
        ctx: &Self::Context,
        _request: GetStorageRequest,
    ) -> Result<StorageConfig, Self::Error> {
        let view = self.admin.get_storage(actor(ctx)?).await?;
        Ok(to_proto_storage(view))
    }

    async fn set_storage(&self, ctx: &Self::Context, request: SetStorageRequest) -> Result<StorageConfig, Self::Error> {
        let view = self
            .admin
            .set_storage(
                actor(ctx)?,
                StorageConfigInput {
                    enabled: request.enabled,
                    endpoint: request.endpoint,
                    region: request.region,
                    bucket: request.bucket,
                    access_key: request.access_key,
                    secret_key: request.secret_key,
                    largest_file: request.largest_file,
                    largest_workspace: request.largest_workspace,
                },
            )
            .await?;
        Ok(to_proto_storage(view))
    }

    async fn list_users(&self, ctx: &Self::Context, request: ListUsersRequest) -> Result<AdminUserList, Self::Error> {
        let limit = if request.limit <= 0 { 50 } else { request.limit };
        let users = self
            .admin
            .list_users(actor(ctx)?, request.query.as_deref(), limit, request.offset)
            .await?
            .into_iter()
            .map(|u| AdminUser {
                id: u.id,
                email: u.email,
                name: u.name,
                suspended: u.suspended,
                created_at_ms: u.created_at_ms,
                workspace_count: u.workspace_count,
                providers: u.providers,
            })
            .collect();
        Ok(AdminUserList { users })
    }

    async fn suspend_user(&self, ctx: &Self::Context, request: UserTargetRequest) -> Result<AdminDone, Self::Error> {
        self.admin
            .set_user_suspended(actor(ctx)?, &request.user_id, true)
            .await?;
        Ok(AdminDone {})
    }

    async fn unsuspend_user(&self, ctx: &Self::Context, request: UserTargetRequest) -> Result<AdminDone, Self::Error> {
        self.admin
            .set_user_suspended(actor(ctx)?, &request.user_id, false)
            .await?;
        Ok(AdminDone {})
    }

    async fn sign_out_user(&self, ctx: &Self::Context, request: UserTargetRequest) -> Result<AdminDone, Self::Error> {
        self.admin.force_sign_out_user(actor(ctx)?, &request.user_id).await?;
        Ok(AdminDone {})
    }

    async fn list_admin_roles(
        &self,
        ctx: &Self::Context,
        _request: ListAdminRolesRequest,
    ) -> Result<AdminRoleList, Self::Error> {
        let roles = self
            .admin
            .list_admin_roles(actor(ctx)?)
            .await?
            .into_iter()
            .map(|r| AdminRoleInfo {
                role: r.role.as_str().to_string(),
                permissions: r.permissions.into_iter().map(admin_permission_str).collect(),
            })
            .collect();
        Ok(AdminRoleList { roles })
    }

    async fn list_staff(&self, ctx: &Self::Context, _request: ListStaffRequest) -> Result<StaffList, Self::Error> {
        let staff = self
            .admin
            .list_staff(actor(ctx)?)
            .await?
            .into_iter()
            .map(|m| StaffMember {
                user_id: m.user_id,
                email: m.email,
                name: m.name,
                role: m.role.as_str().to_string(),
                permissions: m.permissions.into_iter().map(admin_permission_str).collect(),
            })
            .collect();
        Ok(StaffList { staff })
    }

    async fn assign_staff(&self, ctx: &Self::Context, request: AssignStaffRequest) -> Result<StaffMember, Self::Error> {
        let role = parse_admin_role(&request.role)?;
        let member = self.admin.assign_staff(actor(ctx)?, &request.user_id, role).await?;
        Ok(StaffMember {
            user_id: member.user_id,
            email: member.email,
            name: member.name,
            role: member.role.as_str().to_string(),
            permissions: member.permissions.into_iter().map(admin_permission_str).collect(),
        })
    }

    async fn remove_staff(&self, ctx: &Self::Context, request: UserTargetRequest) -> Result<AdminDone, Self::Error> {
        self.admin.remove_staff(actor(ctx)?, &request.user_id).await?;
        Ok(AdminDone {})
    }

    async fn list_workspace_roles(
        &self,
        ctx: &Self::Context,
        _request: ListWorkspaceRolesRequest,
    ) -> Result<WorkspaceRoleList, Self::Error> {
        let roles = self
            .admin
            .list_workspace_roles(actor(ctx)?)
            .await?
            .into_iter()
            .map(|r| WorkspaceRole {
                role: r.role.as_str().to_string(),
                permissions: r.permissions.into_iter().map(|p| p.as_str().to_string()).collect(),
            })
            .collect();
        Ok(WorkspaceRoleList { roles })
    }

    async fn update_workspace_role(
        &self,
        ctx: &Self::Context,
        request: UpdateWorkspaceRoleRequest,
    ) -> Result<WorkspaceRole, Self::Error> {
        let permissions = request
            .permissions
            .iter()
            .map(|raw| parse_workspace_permission(raw))
            .collect::<Result<Vec<_>, _>>()?;
        let updated = self
            .admin
            .update_workspace_role(actor(ctx)?, &request.role, permissions)
            .await?;
        Ok(WorkspaceRole {
            role: updated.role.as_str().to_string(),
            permissions: updated
                .permissions
                .into_iter()
                .map(|p| p.as_str().to_string())
                .collect(),
        })
    }

    async fn list_audit_logs(
        &self,
        ctx: &Self::Context,
        request: ListAuditLogsRequest,
    ) -> Result<AuditLogList, Self::Error> {
        let limit = if request.limit <= 0 { 50 } else { request.limit };
        let logs = self
            .admin
            .list_audit_logs(actor(ctx)?, limit, request.offset)
            .await?
            .into_iter()
            .map(|entry| AuditLogEntry {
                id: entry.id,
                actor_id: entry.actor_id,
                actor_email: entry.actor_email,
                action: entry.action,
                target: entry.target,
                details_json: serde_json::to_string(&entry.details).unwrap_or_else(|_| "{}".to_string()),
                created_at_ms: entry.created_at_ms,
            })
            .collect();
        Ok(AuditLogList { logs })
    }
}
