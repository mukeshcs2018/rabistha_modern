CREATE TABLE users (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email TEXT NOT NULL,
    password_hash TEXT,
    full_name TEXT NOT NULL DEFAULT '',
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    blocked_at TIMESTAMPTZ,
    blocked_reason TEXT,
    totp_secret_encrypted BYTEA,
    totp_enabled BOOLEAN NOT NULL DEFAULT FALSE,
    email_verified_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT users_email_non_empty_chk CHECK (BTRIM(email) <> '' AND email = BTRIM(email)),
    CONSTRAINT users_password_hash_non_empty_chk CHECK (
        password_hash IS NULL OR BTRIM(password_hash) <> ''
    ),
    CONSTRAINT users_blocked_consistency_chk CHECK (
        blocked_at IS NOT NULL OR blocked_reason IS NULL
    ),
    CONSTRAINT users_totp_secret_required_chk CHECK (
        NOT totp_enabled OR totp_secret_encrypted IS NOT NULL
    )
);

-- Enforce unique email regardless of letter case.
CREATE UNIQUE INDEX users_email_lower_uq ON users (LOWER(email));

CREATE TABLE roles (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    description TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT roles_name_chk CHECK (name <> '' AND name = LOWER(BTRIM(name)))
);

CREATE TABLE permissions (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code TEXT NOT NULL UNIQUE,
    description TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT permissions_code_chk CHECK (code <> '' AND code = LOWER(BTRIM(code)))
);

CREATE TABLE role_permissions (
    role_id BIGINT NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
    permission_id BIGINT NOT NULL REFERENCES permissions(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    PRIMARY KEY (role_id, permission_id)
);

CREATE INDEX role_permissions_permission_id_idx ON role_permissions (permission_id);

CREATE TABLE user_roles (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role_id BIGINT NOT NULL REFERENCES roles(id) ON DELETE RESTRICT,
    assigned_by UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    PRIMARY KEY (user_id, role_id)
);

CREATE INDEX user_roles_role_id_idx ON user_roles (role_id);

CREATE TABLE sessions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash BYTEA NOT NULL UNIQUE,
    client_type TEXT NOT NULL,
    user_agent TEXT,
    ip_address INET,
    last_seen_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    idle_expires_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT sessions_token_hash_len_chk CHECK (octet_length(token_hash) = 32),
    CONSTRAINT sessions_client_type_chk CHECK (client_type IN ('web', 'mobile')),
    CONSTRAINT sessions_idle_after_created_chk CHECK (idle_expires_at > created_at),
    CONSTRAINT sessions_expires_after_created_chk CHECK (expires_at > created_at),
    CONSTRAINT sessions_idle_within_absolute_chk CHECK (idle_expires_at <= expires_at)
);

CREATE INDEX sessions_user_id_idx ON sessions (user_id);
CREATE INDEX sessions_expires_at_idx ON sessions (expires_at);

CREATE TABLE otp_codes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID REFERENCES users(id) ON DELETE CASCADE,
    email TEXT NOT NULL,
    purpose TEXT NOT NULL,
    code_hash BYTEA NOT NULL,
    attempts SMALLINT NOT NULL DEFAULT 0,
    max_attempts SMALLINT NOT NULL DEFAULT 5,
    request_ip INET,
    expires_at TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT otp_codes_email_chk CHECK (email <> '' AND email = LOWER(BTRIM(email))),
    CONSTRAINT otp_codes_purpose_chk CHECK (
        purpose IN ('login', 'signup', 'password_reset', 'email_verify')
    ),
    CONSTRAINT otp_codes_hash_len_chk CHECK (octet_length(code_hash) = 32),
    CONSTRAINT otp_codes_attempts_chk CHECK (
        attempts >= 0 AND max_attempts BETWEEN 1 AND 5 AND attempts <= max_attempts
    ),
    CONSTRAINT otp_codes_expires_after_created_chk CHECK (expires_at > created_at),
    CONSTRAINT otp_codes_consumed_after_created_chk CHECK (
        consumed_at IS NULL OR consumed_at >= created_at
    )
);

CREATE INDEX otp_codes_email_purpose_created_idx
    ON otp_codes (email, purpose, created_at DESC);
CREATE INDEX otp_codes_ip_created_idx
    ON otp_codes (request_ip, created_at DESC)
    WHERE request_ip IS NOT NULL;
CREATE INDEX otp_codes_expires_at_idx ON otp_codes (expires_at);

CREATE TABLE audit_log (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    actor_user_id UUID REFERENCES users(id) ON DELETE SET NULL,
    actor_ip INET,
    request_id TEXT,
    action TEXT NOT NULL,
    resource_type TEXT NOT NULL,
    resource_id TEXT,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT audit_log_action_chk CHECK (action <> '' AND action = BTRIM(action)),
    CONSTRAINT audit_log_resource_type_chk CHECK (
        resource_type <> '' AND resource_type = BTRIM(resource_type)
    ),
    CONSTRAINT audit_log_metadata_obj_chk CHECK (jsonb_typeof(metadata) = 'object')
);

CREATE INDEX audit_log_created_at_idx ON audit_log (created_at DESC);
CREATE INDEX audit_log_actor_created_idx
    ON audit_log (actor_user_id, created_at DESC)
    WHERE actor_user_id IS NOT NULL;
CREATE INDEX audit_log_resource_idx
    ON audit_log (resource_type, resource_id, created_at DESC)
    WHERE resource_id IS NOT NULL;
