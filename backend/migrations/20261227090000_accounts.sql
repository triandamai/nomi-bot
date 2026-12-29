CREATE TABLE users (
    id uuid PRIMARY KEY,
    -- Always stored trimmed and in small letters.
    email text NOT NULL UNIQUE CHECK (email = lower(email)),
    name text NOT NULL,
    password_hash text,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE devices (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    name text NOT NULL,
    platform text NOT NULL,
    push_token text,
    created_at timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz NOT NULL DEFAULT now(),
    signed_out_at timestamptz
);

CREATE INDEX devices_signed_in ON devices (user_id) WHERE signed_out_at IS NULL;

CREATE TABLE refresh_tokens (
    -- SHA-256 of the token. The token itself is only ever on the device.
    token_hash text PRIMARY KEY,
    device_id uuid NOT NULL REFERENCES devices ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    replaced_at timestamptz
);

CREATE INDEX refresh_tokens_device ON refresh_tokens (device_id);
