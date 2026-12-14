-- The development owner runs migrations. Enable login and set the runtime
-- password separately so credentials never appear in migration SQL.
DO $$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'itoms_runtime') THEN
        CREATE ROLE itoms_runtime NOLOGIN NOINHERIT;
    END IF;
    EXECUTE format('REVOKE CREATE ON SCHEMA %I FROM PUBLIC', current_schema());
    EXECUTE format('GRANT USAGE ON SCHEMA %I TO itoms_runtime', current_schema());
    EXECUTE format('REVOKE TEMPORARY ON DATABASE %I FROM PUBLIC', current_database());
    EXECUTE format('GRANT CONNECT ON DATABASE %I TO itoms_runtime', current_database());
END;
$$;

GRANT SELECT ON auth_users TO itoms_runtime;
GRANT INSERT (username, password_hash, role),
      UPDATE (password_hash, password_version, totp_secret, last_totp_step)
ON auth_users TO itoms_runtime;
GRANT SELECT, INSERT, DELETE, UPDATE (enrollment_secret)
ON auth_sessions TO itoms_runtime;
GRANT SELECT, INSERT, DELETE ON auth_recovery_codes TO itoms_runtime;
GRANT SELECT, INSERT, UPDATE ON auth_rate_limits TO itoms_runtime;
GRANT INSERT (event, actor_id, subject_id) ON auth_audit TO itoms_runtime;
