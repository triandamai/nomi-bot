-- Dynamic auth providers, external identities, user suspension, admin RBAC,
-- workspace RBAC permissions, and runtime system settings (maintenance, storage, auth config).

-- 1. User suspension support (nullable timestamp so old servers keep working).
ALTER TABLE users ADD COLUMN suspended_at timestamptz;

-- 2. Generic external auth identities (Google, GitHub, and any future OAuth/SSO provider).
CREATE TABLE auth_identities (
    provider text NOT NULL,
    subject text NOT NULL,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (provider, subject)
);

CREATE INDEX auth_identities_user ON auth_identities (user_id);

-- Backfill existing Google accounts so existing users keep working seamlessly.
INSERT INTO auth_identities (provider, subject, user_id, created_at)
SELECT 'google', google_id, user_id, created_at
FROM google_accounts
ON CONFLICT DO NOTHING;

-- 3. Dynamic auth provider configuration (enable/disable + provider-specific config JSON).
CREATE TABLE auth_provider_configs (
    provider text PRIMARY KEY,
    enabled boolean NOT NULL DEFAULT true,
    config jsonb NOT NULL DEFAULT '{}'::jsonb,
    updated_at timestamptz NOT NULL DEFAULT now(),
    updated_by uuid REFERENCES users ON DELETE SET NULL
);

INSERT INTO auth_provider_configs (provider, enabled)
VALUES
    ('email_password', true),
    ('email_code', true),
    ('google', true),
    ('github', true)
ON CONFLICT DO NOTHING;

-- 4. Runtime system settings (maintenance_mode, storage, etc.).
CREATE TABLE system_settings (
    key text PRIMARY KEY,
    value jsonb NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    updated_by uuid REFERENCES users ON DELETE SET NULL
);

INSERT INTO system_settings (key, value)
VALUES (
    'maintenance',
    '{"enabled": false, "message": "", "allow_admins": true}'::jsonb
)
ON CONFLICT DO NOTHING;

-- 5. Admin (staff) role-based access control.
CREATE TYPE admin_role AS ENUM ('viewer', 'support', 'admin', 'super_admin');

CREATE TABLE admin_staff (
    user_id uuid PRIMARY KEY REFERENCES users ON DELETE CASCADE,
    role admin_role NOT NULL,
    assigned_by uuid REFERENCES users ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

-- 6. Workspace role-based permissions (customizable per workspace_role).
CREATE TABLE workspace_role_permissions (
    role workspace_role NOT NULL,
    permission text NOT NULL,
    PRIMARY KEY (role, permission)
);

INSERT INTO workspace_role_permissions (role, permission)
VALUES
    ('member', 'read_data'),
    ('member', 'write_data'),
    ('admin', 'read_data'),
    ('admin', 'write_data'),
    ('admin', 'manage_members'),
    ('admin', 'manage_invitations'),
    ('admin', 'manage_workspace'),
    ('owner', 'read_data'),
    ('owner', 'write_data'),
    ('owner', 'manage_members'),
    ('owner', 'manage_invitations'),
    ('owner', 'manage_workspace'),
    ('owner', 'manage_roles'),
    ('owner', 'delete_workspace')
ON CONFLICT DO NOTHING;

-- 7. Admin audit log for every privileged configuration or user/staff change.
CREATE TABLE admin_audit_logs (
    id uuid PRIMARY KEY,
    actor_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    action text NOT NULL,
    target text NOT NULL DEFAULT '',
    details jsonb NOT NULL DEFAULT '{}'::jsonb,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX admin_audit_logs_created ON admin_audit_logs (created_at DESC, id DESC);
