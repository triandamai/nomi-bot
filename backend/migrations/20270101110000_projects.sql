CREATE TABLE departments (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    name text NOT NULL,
    description text NOT NULL DEFAULT '',
    agent_ids text[] NOT NULL DEFAULT '{}',
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX departments_workspace ON departments (workspace_id, name);

-- Projects are in WITH_FILES.
CREATE TABLE projects (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    department_id text,
    name text NOT NULL,
    description text NOT NULL DEFAULT '',
    status text NOT NULL DEFAULT 'active',
    context_content text NOT NULL DEFAULT '',
    context_revision bigint NOT NULL DEFAULT 1,
    agent_ids text[] NOT NULL DEFAULT '{}',
    version bigint NOT NULL DEFAULT 1,
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX projects_workspace ON projects (workspace_id, id DESC) WHERE deleted_at IS NULL;

CREATE TABLE tasks (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    project_id text NOT NULL,
    parent_task_id text,
    title text NOT NULL,
    description text NOT NULL DEFAULT '',
    status text NOT NULL DEFAULT 'pending',
    priority text NOT NULL DEFAULT 'normal',
    assignee_kind text,
    assignee_id text,
    depends_on_task_ids text[] NOT NULL DEFAULT '{}',
    is_plan boolean NOT NULL DEFAULT false,
    version bigint NOT NULL DEFAULT 1,
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX tasks_workspace ON tasks (workspace_id, project_id, id DESC) WHERE deleted_at IS NULL;

-- Deliverables are in WITH_FILES.
CREATE TABLE deliverables (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    project_id text NOT NULL,
    task_id text,
    owner_id text NOT NULL,
    owner_kind text NOT NULL DEFAULT 'agent',
    title text NOT NULL,
    kind text NOT NULL DEFAULT 'document',
    current_version bigint NOT NULL DEFAULT 1,
    file_id text,
    approval_status text NOT NULL DEFAULT 'draft',
    version bigint NOT NULL DEFAULT 1,
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX deliverables_workspace ON deliverables (workspace_id, project_id, id DESC) WHERE deleted_at IS NULL;
