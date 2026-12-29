CREATE TYPE workspace_role AS ENUM ('member', 'admin', 'owner');

CREATE TABLE workspaces (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    personal boolean NOT NULL DEFAULT false,
    -- The number of the latest change to anything in this workspace.
    change_seq bigint NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE memberships (
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    role workspace_role NOT NULL,
    joined_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (workspace_id, user_id)
);

CREATE INDEX memberships_user ON memberships (user_id);

-- Removed once accepted or cancelled.
CREATE TABLE invitations (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    email text NOT NULL CHECK (email = lower(email)),
    role workspace_role NOT NULL,
    expires_at timestamptz NOT NULL,
    UNIQUE (workspace_id, email)
);

CREATE INDEX invitations_email ON invitations (email);
