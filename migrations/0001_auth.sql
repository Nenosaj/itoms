CREATE TABLE auth_users (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    username text NOT NULL UNIQUE CHECK (username ~ '^[a-z0-9][a-z0-9_.-]{2,63}$'),
    password_hash text NOT NULL,
    role text NOT NULL CHECK (role IN ('admin', 'operator')),
    totp_secret bytea,
    last_totp_step bigint NOT NULL DEFAULT -1,
    password_version bigint NOT NULL DEFAULT 0
);

CREATE TABLE auth_sessions (
    token_hash bytea PRIMARY KEY CHECK (octet_length(token_hash) = 32),
    user_id bigint NOT NULL REFERENCES auth_users(id),
    verified boolean NOT NULL,
    enrollment_secret bytea,
    expires_at timestamptz NOT NULL,
    CHECK (NOT verified OR enrollment_secret IS NULL)
);
CREATE INDEX auth_sessions_user ON auth_sessions(user_id);
CREATE INDEX auth_sessions_expiry ON auth_sessions(expires_at);

CREATE TABLE auth_recovery_codes (
    user_id bigint NOT NULL REFERENCES auth_users(id),
    code_hash bytea NOT NULL CHECK (octet_length(code_hash) = 32),
    PRIMARY KEY (user_id, code_hash)
);

CREATE TABLE auth_rate_limits (
    scope text PRIMARY KEY,
    window_start timestamptz NOT NULL,
    attempts integer NOT NULL
);

CREATE TABLE auth_audit (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    occurred_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    actor_id bigint REFERENCES auth_users(id),
    subject_id bigint REFERENCES auth_users(id),
    event text NOT NULL
);

CREATE FUNCTION auth_audit_append_only() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'Security audit is append-only';
END;
$$;

CREATE TRIGGER auth_audit_no_change BEFORE UPDATE OR DELETE OR TRUNCATE ON auth_audit
    FOR EACH STATEMENT EXECUTE FUNCTION auth_audit_append_only();

