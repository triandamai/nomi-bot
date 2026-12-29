use foundation_auth::{Role, WorkspacePermission, require_workspace_permission};
use foundation_proto::accounts::{
    MeRequest, OptionsRequest, Session, SignInOptions, SignInWithPasswordRequest, StartGoogleRequest, User,
};
use foundation_proto::admin::{
    AdminDone, AdminMe, AdminMeRequest, AdminProvider, AdminProviderList, AdminUserList, AssignStaffRequest,
    AuditLogList, GetMaintenanceRequest, GetStorageRequest, ListAdminProvidersRequest, ListAuditLogsRequest,
    ListPublicProvidersRequest, ListUsersRequest, ListWorkspaceRolesRequest, MaintenanceState, OAuthPage,
    PublicMaintenance, PublicProviderList, SetStorageRequest, StaffMember, StartOAuthRequest, StatusRequest,
    StorageConfig, UpdateProviderRequest, UpdateWorkspaceRoleRequest, UserTargetRequest, WorkspaceRole,
    WorkspaceRoleList,
};
use foundation_test_support::{Person, app, new_device};
use serde_json::json;

#[tokio::test]
async fn admin_rbac_enforces_roles_and_protects_last_super_admin() {
    let app = app().await;
    let super_admin = Person::sign_up(&app, "super@example.com").await;
    let admin = Person::sign_up(&app, "admin@example.com").await;
    let support = Person::sign_up(&app, "support@example.com").await;
    let viewer = Person::sign_up(&app, "viewer@example.com").await;
    let regular = Person::sign_up(&app, "regular@example.com").await;

    app.make_admin(&super_admin.user_id, "super_admin").await;
    app.make_admin(&admin.user_id, "admin").await;
    app.make_admin(&support.user_id, "support").await;
    app.make_admin(&viewer.user_id, "viewer").await;

    // Regular user cannot access any admin endpoint.
    let err = app
        .call::<_, AdminMe>("admin/Me", Some(&regular.access_token), &AdminMeRequest {})
        .await
        .unwrap_err();
    assert_eq!(err, "forbidden");

    // Viewer can read dashboard & roles, cannot mutate.
    let me: AdminMe = app
        .call("admin/Me", Some(&viewer.access_token), &AdminMeRequest {})
        .await
        .unwrap();
    assert_eq!(me.role, "viewer");

    let err = app
        .call::<_, MaintenanceState>(
            "admin/SetMaintenance",
            Some(&viewer.access_token),
            &MaintenanceState {
                enabled: true,
                message: "hi".to_string(),
                allow_admins: true,
            },
        )
        .await
        .unwrap_err();
    assert_eq!(err, "forbidden");

    // Support can manage users, cannot change auth or staff.
    let err = app
        .call::<_, AdminProvider>(
            "admin/UpdateProvider",
            Some(&support.access_token),
            &UpdateProviderRequest {
                id: "google".to_string(),
                enabled: false,
                config_json: None,
            },
        )
        .await
        .unwrap_err();
    assert_eq!(err, "forbidden");

    // Admin can toggle maintenance, cannot assign staff.
    let err = app
        .call::<_, StaffMember>(
            "admin/AssignStaff",
            Some(&admin.access_token),
            &AssignStaffRequest {
                user_id: regular.user_id.clone(),
                role: "viewer".to_string(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(err, "forbidden");

    // Super admin can assign and remove staff.
    let assigned: StaffMember = app
        .call(
            "admin/AssignStaff",
            Some(&super_admin.access_token),
            &AssignStaffRequest {
                user_id: regular.user_id.clone(),
                role: "support".to_string(),
            },
        )
        .await
        .unwrap();
    assert_eq!(assigned.role, "support");

    let _: AdminDone = app
        .call(
            "admin/RemoveStaff",
            Some(&super_admin.access_token),
            &UserTargetRequest {
                user_id: regular.user_id.clone(),
            },
        )
        .await
        .unwrap();

    // Cannot demote or remove the last super_admin.
    let err = app
        .call::<_, StaffMember>(
            "admin/AssignStaff",
            Some(&super_admin.access_token),
            &AssignStaffRequest {
                user_id: super_admin.user_id.clone(),
                role: "admin".to_string(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(err, "last_super_admin");

    let err = app
        .call::<_, AdminDone>(
            "admin/RemoveStaff",
            Some(&super_admin.access_token),
            &UserTargetRequest {
                user_id: super_admin.user_id.clone(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(err, "last_super_admin");
}

#[tokio::test]
async fn auth_providers_can_be_configured_and_enabled_or_disabled_dynamically() {
    let app = app().await;
    let admin = Person::sign_up(&app, "admin@example.com").await;
    app.make_admin(&admin.user_id, "admin").await;

    // All 4 built-in providers are registered.
    let list: AdminProviderList = app
        .call(
            "admin/ListProviders",
            Some(&admin.access_token),
            &ListAdminProvidersRequest {},
        )
        .await
        .unwrap();
    let ids: Vec<&str> = list.providers.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, vec!["email_password", "email_code", "google", "github"]);

    // Disable email_password and verify sign-in rejects with provider_disabled.
    let updated: AdminProvider = app
        .call(
            "admin/UpdateProvider",
            Some(&admin.access_token),
            &UpdateProviderRequest {
                id: "email_password".to_string(),
                enabled: false,
                config_json: None,
            },
        )
        .await
        .unwrap();
    assert!(!updated.enabled);

    let failed = app
        .call::<_, Session>(
            "accounts/SignInWithPassword",
            None,
            &SignInWithPasswordRequest {
                email: "admin@example.com".to_string(),
                password: "correct horse battery staple".to_string(),
                device: new_device(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(failed, "provider_disabled");

    // Configure GitHub dynamically via admin RPC and verify it appears in public /api/admin/ListPublicProviders.
    let gh_cfg = json!({
        "client_id": "gh-client-123",
        "client_secret": "gh-secret-xyz",
        "website_url": "https://example.com"
    });
    let updated_gh: AdminProvider = app
        .call(
            "admin/UpdateProvider",
            Some(&admin.access_token),
            &UpdateProviderRequest {
                id: "github".to_string(),
                enabled: true,
                config_json: Some(gh_cfg.to_string()),
            },
        )
        .await
        .unwrap();
    assert!(updated_gh.enabled);
    assert!(updated_gh.configured);

    let public: PublicProviderList = app
        .call("admin/ListPublicProviders", None, &ListPublicProvidersRequest {})
        .await
        .unwrap();
    assert!(public.providers.iter().any(|p| p.id == "github"));
    assert!(!public.providers.iter().any(|p| p.id == "email_password"));

    // StartOAuth for GitHub returns an authorization URL with the configured client_id.
    let page: OAuthPage = app
        .call(
            "admin/StartOAuth",
            None,
            &StartOAuthRequest {
                provider: "github".to_string(),
                state: "state-1234567890abcdef".to_string(),
                code_challenge: "a".repeat(43),
            },
        )
        .await
        .unwrap();
    assert!(page.url.contains("client_id=gh-client-123"));

    // Disable Google and verify Options hides google_page and StartGoogle rejects.
    let _: AdminProvider = app
        .call(
            "admin/UpdateProvider",
            Some(&admin.access_token),
            &UpdateProviderRequest {
                id: "google".to_string(),
                enabled: false,
                config_json: None,
            },
        )
        .await
        .unwrap();
    let opts: SignInOptions = app.call("accounts/Options", None, &OptionsRequest {}).await.unwrap();
    assert!(opts.google_page.is_empty());

    let start_google = app
        .call::<_, foundation_proto::accounts::GooglePage>(
            "accounts/StartGoogle",
            None,
            &StartGoogleRequest {
                state: "s".to_string(),
                code_challenge: "c".to_string(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(start_google, "provider_disabled");
}

#[tokio::test]
async fn maintenance_mode_blocks_regular_users_and_allows_admins() {
    let app = app().await;
    let admin = Person::sign_up(&app, "admin@example.com").await;
    let user = Person::sign_up(&app, "user@example.com").await;
    app.make_admin(&admin.user_id, "admin").await;

    // Enable maintenance mode.
    let state: MaintenanceState = app
        .call(
            "admin/SetMaintenance",
            Some(&admin.access_token),
            &MaintenanceState {
                enabled: true,
                message: "Scheduled upgrade".to_string(),
                allow_admins: true,
            },
        )
        .await
        .unwrap();
    assert!(state.enabled);

    // Public status reflects maintenance mode without authentication.
    let status: PublicMaintenance = app.call("admin/Status", None, &StatusRequest {}).await.unwrap();
    assert!(status.enabled);
    assert_eq!(status.message, "Scheduled upgrade");

    // Regular user is blocked with maintenance_mode.
    let blocked = app
        .call::<_, User>("accounts/Me", Some(&user.access_token), &MeRequest {})
        .await
        .unwrap_err();
    assert_eq!(blocked, "maintenance_mode");

    // Admin is allowed through when allow_admins = true.
    let me: User = app
        .call("accounts/Me", Some(&admin.access_token), &MeRequest {})
        .await
        .unwrap();
    assert_eq!(me.email, "admin@example.com");

    // Disable maintenance mode and regular user works again.
    let _: MaintenanceState = app
        .call(
            "admin/SetMaintenance",
            Some(&admin.access_token),
            &MaintenanceState {
                enabled: false,
                message: String::new(),
                allow_admins: true,
            },
        )
        .await
        .unwrap();
    let me: User = app
        .call("accounts/Me", Some(&user.access_token), &MeRequest {})
        .await
        .unwrap();
    assert_eq!(me.email, "user@example.com");
}

#[tokio::test]
async fn storage_configuration_can_be_updated_and_keeps_secret_masked() {
    let app = app().await;
    let admin = Person::sign_up(&app, "admin@example.com").await;
    app.make_admin(&admin.user_id, "admin").await;

    let saved: StorageConfig = app
        .call(
            "admin/SetStorage",
            Some(&admin.access_token),
            &SetStorageRequest {
                enabled: true,
                endpoint: "http://127.0.0.1:9001".to_string(),
                region: "us-east-1".to_string(),
                bucket: "uploads".to_string(),
                access_key: "key-1".to_string(),
                secret_key: Some("super-secret".to_string()),
                largest_file: Some(10_000_000),
                largest_workspace: Some(100_000_000),
            },
        )
        .await
        .unwrap();
    assert!(saved.enabled);
    assert_eq!(saved.bucket, "uploads");
    assert!(saved.has_secret_key);

    // Updating without secret_key preserves the existing secret.
    let updated: StorageConfig = app
        .call(
            "admin/SetStorage",
            Some(&admin.access_token),
            &SetStorageRequest {
                enabled: true,
                endpoint: "http://127.0.0.1:9001".to_string(),
                region: "ap-southeast-1".to_string(),
                bucket: "uploads-v2".to_string(),
                access_key: "key-1".to_string(),
                secret_key: None,
                largest_file: None,
                largest_workspace: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(updated.region, "ap-southeast-1");
    assert!(updated.has_secret_key);

    let read_back: StorageConfig = app
        .call("admin/GetStorage", Some(&admin.access_token), &GetStorageRequest {})
        .await
        .unwrap();
    assert_eq!(read_back.bucket, "uploads-v2");
}

#[tokio::test]
async fn user_management_suspends_signs_out_and_unsuspends_users() {
    let app = app().await;
    let support = Person::sign_up(&app, "support@example.com").await;
    let target = Person::sign_up(&app, "target@example.com").await;
    app.make_admin(&support.user_id, "support").await;

    // List users with search filter.
    let list: AdminUserList = app
        .call(
            "admin/ListUsers",
            Some(&support.access_token),
            &ListUsersRequest {
                query: Some("target".to_string()),
                limit: 20,
                offset: 0,
            },
        )
        .await
        .unwrap();
    assert_eq!(list.users.len(), 1);
    assert_eq!(list.users[0].email, "target@example.com");

    // Suspend target: immediately revokes their session and blocks API access.
    let _: AdminDone = app
        .call(
            "admin/SuspendUser",
            Some(&support.access_token),
            &UserTargetRequest {
                user_id: target.user_id.clone(),
            },
        )
        .await
        .unwrap();

    let blocked = app
        .call::<_, User>("accounts/Me", Some(&target.access_token), &MeRequest {})
        .await
        .unwrap_err();
    assert_eq!(blocked, "signed_out");

    // Unsuspend target.
    let _: AdminDone = app
        .call(
            "admin/UnsuspendUser",
            Some(&support.access_token),
            &UserTargetRequest {
                user_id: target.user_id.clone(),
            },
        )
        .await
        .unwrap();

    // Cannot suspend self.
    let self_err = app
        .call::<_, AdminDone>(
            "admin/SuspendUser",
            Some(&support.access_token),
            &UserTargetRequest {
                user_id: support.user_id.clone(),
            },
        )
        .await
        .unwrap_err();
    assert_eq!(self_err, "cannot_suspend_self");
}

#[tokio::test]
async fn workspace_rbac_permissions_are_configurable_by_admin() {
    let app = app().await;
    let admin = Person::sign_up(&app, "admin@example.com").await;
    let member = Person::sign_up(&app, "member@example.com").await;
    app.make_admin(&admin.user_id, "admin").await;

    let roles: WorkspaceRoleList = app
        .call(
            "admin/ListWorkspaceRoles",
            Some(&admin.access_token),
            &ListWorkspaceRolesRequest {},
        )
        .await
        .unwrap();
    assert_eq!(roles.roles.len(), 3);

    // Owner must always retain manage_roles.
    let err = app
        .call::<_, WorkspaceRole>(
            "admin/UpdateWorkspaceRole",
            Some(&admin.access_token),
            &UpdateWorkspaceRoleRequest {
                role: "owner".to_string(),
                permissions: vec!["read_data".to_string()],
            },
        )
        .await
        .unwrap_err();
    assert_eq!(err, "owner_requires_manage_roles");

    // Restrict member role to read-only.
    let updated: WorkspaceRole = app
        .call(
            "admin/UpdateWorkspaceRole",
            Some(&admin.access_token),
            &UpdateWorkspaceRoleRequest {
                role: "member".to_string(),
                permissions: vec!["read_data".to_string()],
            },
        )
        .await
        .unwrap();
    assert_eq!(updated.permissions.len(), 1);

    // Verify member can read but cannot write in a shared workspace.
    let ws_id = uuid::Uuid::now_v7();
    let member_id: uuid::Uuid = member.user_id.parse().unwrap();
    sqlx::query("INSERT INTO workspaces (id, name, personal) VALUES ($1, 'Team', FALSE)")
        .bind(ws_id)
        .execute(&app.db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO memberships (workspace_id, user_id, role) VALUES ($1, $2, $3::workspace_role)")
        .bind(ws_id)
        .bind(member_id)
        .bind(Role::Member.as_str())
        .execute(&app.db)
        .await
        .unwrap();

    require_workspace_permission(&app.db, member_id, ws_id, WorkspacePermission::ReadData)
        .await
        .expect("member should still have read permission");
    let write_check = require_workspace_permission(&app.db, member_id, ws_id, WorkspacePermission::WriteData).await;
    assert!(write_check.is_err(), "member should no longer have write permission");
}

#[tokio::test]
async fn audit_logs_record_admin_mutations_and_bootstrap_promotes_super_admin() {
    let app = app().await;
    let user = Person::sign_up(&app, "founder@example.com").await;

    // Bootstrap promotes founder to super_admin.
    assert!(app.bootstrap_super_admin("founder@example.com").await);

    // Mutate maintenance mode and verify audit log records it.
    let _: MaintenanceState = app
        .call(
            "admin/SetMaintenance",
            Some(&user.access_token),
            &MaintenanceState {
                enabled: true,
                message: "Audit test".to_string(),
                allow_admins: true,
            },
        )
        .await
        .unwrap();

    let fetched: MaintenanceState = app
        .call(
            "admin/GetMaintenance",
            Some(&user.access_token),
            &GetMaintenanceRequest {},
        )
        .await
        .unwrap();
    assert!(fetched.enabled);

    let logs: AuditLogList = app
        .call(
            "admin/ListAuditLogs",
            Some(&user.access_token),
            &ListAuditLogsRequest { limit: 20, offset: 0 },
        )
        .await
        .unwrap();
    assert!(
        logs.logs
            .iter()
            .any(|l| l.action == "maintenance.update" && l.actor_email == "founder@example.com"),
        "expected maintenance.update in audit logs: {:?}",
        logs.logs
    );
}
