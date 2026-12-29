-- Commands that ran, with their answers, so that a repeat gets the same one. Kept 30 days.
CREATE TABLE commands (
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    id uuid NOT NULL,
    payload_hash bytea NOT NULL,
    answer bytea,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, id)
);

CREATE INDEX commands_age ON commands (created_at);

-- What changed in each workspace, for devices that catch up. Kept 30 days.
CREATE TABLE changes (
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
    seq bigint NOT NULL,
    feature text NOT NULL,
    entity_id uuid NOT NULL,
    deleted boolean NOT NULL,
    version bigint NOT NULL,
    -- Not now(): that is when the transaction began, which may be in another order than seq.
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (workspace_id, seq)
);

CREATE INDEX changes_age ON changes (created_at);

-- What the broker still has to be told. Rows are removed once it knows.
CREATE TABLE outbox (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Either a signal on a topic, or a device to disconnect.
    topic text,
    seq bigint NOT NULL DEFAULT 0,
    device_id uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK (num_nonnulls(topic, device_id) = 1)
);
