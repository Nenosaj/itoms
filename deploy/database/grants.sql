-- Run as postgres after migration or restore. Migration grants remain authoritative.
\set ON_ERROR_STOP on
BEGIN;
GRANT SELECT (version, success) ON _sqlx_migrations TO itoms_runtime;
GRANT SELECT ON ALL TABLES IN SCHEMA public TO itoms_backup;
GRANT SELECT ON ALL SEQUENCES IN SCHEMA public TO itoms_backup;
DO $$
BEGIN
    IF EXISTS (
        SELECT FROM pg_roles
        WHERE rolname IN ('itoms_runtime', 'itoms_backup', 'itoms_owner')
          AND (rolsuper OR rolcreatedb OR rolcreaterole OR rolreplication OR rolbypassrls)
    ) OR EXISTS (
        SELECT FROM pg_auth_members m JOIN pg_roles r ON r.oid = m.member
        WHERE r.rolname IN ('itoms_runtime', 'itoms_backup', 'itoms_owner')
    ) OR has_database_privilege('itoms_runtime', current_database(), 'CREATE,TEMP')
       OR has_schema_privilege('itoms_runtime', 'public', 'CREATE')
       OR NOT has_any_column_privilege('itoms_runtime', 'auth_audit', 'INSERT')
       OR has_any_column_privilege('itoms_runtime', 'auth_audit', 'UPDATE')
       OR has_table_privilege('itoms_runtime', 'auth_audit', 'DELETE,TRUNCATE,TRIGGER')
       OR has_any_column_privilege('itoms_backup', 'auth_audit', 'INSERT,UPDATE')
       OR has_table_privilege('itoms_backup', 'auth_audit', 'DELETE,TRUNCATE,TRIGGER')
       OR has_database_privilege('itoms_backup', current_database(), 'CREATE,TEMP')
       OR has_schema_privilege('itoms_backup', 'public', 'CREATE')
       OR EXISTS (
           SELECT FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
           WHERE n.nspname = 'public' AND c.relkind IN ('r','p','v','m','f')
             AND (has_any_column_privilege('itoms_backup', c.oid, 'INSERT,UPDATE,REFERENCES')
               OR has_table_privilege('itoms_backup', c.oid, 'DELETE,TRUNCATE,TRIGGER'))
       )
       OR EXISTS (
           SELECT FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
           JOIN pg_roles r ON r.oid = c.relowner
           WHERE n.nspname = 'public' AND r.rolname IN ('itoms_runtime', 'itoms_backup')
       )
    THEN
        RAISE EXCEPTION 'Unexpected production role grants';
    END IF;
END $$;
ALTER ROLE itoms_runtime LOGIN;
ALTER ROLE itoms_backup LOGIN;
COMMIT;
