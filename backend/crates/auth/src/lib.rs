//! Accounts, sign-in and devices. The `accounts` feature, and the check every request goes through.

mod access;
mod admin_access;
mod codes;
mod email;
mod github;
mod google;
mod passwords;
mod provider;
mod service;
mod sessions;
mod tokens;

pub use access::{
    Role, WorkspacePermission, create_workspace, require_member, require_workspace_permission,
    set_workspace_role_permissions, workspace_role_permissions,
};
pub use admin_access::{AdminPermission, AdminRole, admin_role, is_admin, require_admin_permission};
pub use codes::minute_limit;
pub use github::GitHub;
pub use google::Google;
pub use passwords::hash as hash_password;
pub use provider::{
    AuthOutcome, AuthProvider, AuthRegistry, Credentials, EmailCodeProvider, EmailPasswordProvider, ExternalIdentity,
    ProviderContext, ProviderKind, ProviderSummary,
};
pub use service::Accounts;
pub use sessions::{sign_out_device, sign_out_everywhere};
