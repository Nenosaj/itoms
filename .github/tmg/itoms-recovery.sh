#!/usr/bin/env bash
set -euo pipefail

image=tmg-candidate:ci
db_image=postgres:17.12-alpine3.25@sha256:84962f84a57fd2e6333de040999ad81cb6497e10bbf428579955fec06c5db325
scratch=$(mktemp -d)
cluster="itoms-ci-${scratch##*.}"
old_db="$cluster-original"
restored_db="$cluster-restored"
app="$cluster-app"
trap 'docker rm -fv "$app" "$old_db" "$restored_db" >/dev/null 2>&1 || true; docker network rm "$cluster" >/dev/null 2>&1 || true; rm -rf -- "$scratch"' EXIT
export POSTGRES_PASSWORD=$(openssl rand -hex 32)
printf '%s' "$(openssl rand -hex 32)" > "$scratch/owner"
printf '%s' "$(openssl rand -hex 32)" > "$scratch/runtime"
printf '%s' "$(openssl rand -hex 32)" > "$scratch/auth-key"
chmod 0444 "$scratch/owner" "$scratch/runtime" "$scratch/auth-key"
docker network create --internal "$cluster" >/dev/null

sql() {
    docker exec -i --user postgres "$1" psql -X -v ON_ERROR_STOP=1 -d itoms "${@:2}"
}

start_db() {
    local db=$1
    docker run -d --name "$db" --network "$cluster" -e POSTGRES_PASSWORD \
        -e POSTGRES_DB=itoms "$db_image" >/dev/null
    for attempt in {1..35}; do
        if docker exec --user postgres "$db" pg_isready -h 127.0.0.1 -q -d itoms; then break; fi
        test "$attempt" -lt 35
        sleep 1
    done
    sql "$db" < deploy/database/bootstrap.sql
    {
        printf "ALTER ROLE itoms_owner PASSWORD '%s';\n" "$(cat "$scratch/owner")"
        printf "ALTER ROLE itoms_runtime PASSWORD '%s';\n" "$(cat "$scratch/runtime")"
    } | sql "$db" >/dev/null
}

start_app() {
    docker run -d --name "$app" --network "$cluster" --read-only \
        --cap-drop ALL --security-opt no-new-privileges \
        -e ITOMS_DB_HOST="$1" -e ITOMS_DB_NAME=itoms -e ITOMS_BIND=0.0.0.0:38180 \
        -e ITOMS_AUTH_ORIGIN=https://itoms-validation.invalid -e ITOMS_TRUSTED_PROXY_IP=192.0.2.11 \
        -e ITOMS_RUNTIME_PASSWORD_FILE=/run/secrets/runtime -e ITOMS_AUTH_KEY_FILE=/run/secrets/auth-key \
        -v "$scratch/runtime:/run/secrets/runtime:ro" -v "$scratch/auth-key:/run/secrets/auth-key:ro" \
        "$image" >/dev/null
}

assert_ready() {
    for attempt in {1..25}; do
        if docker exec "$app" /usr/local/bin/itoms probe 38180 >/dev/null 2>&1; then return; fi
        test "$(docker inspect --format '{{.State.Running}}' "$app")" = true
        test "$attempt" -lt 25
        sleep 1
    done
}

start_db "$old_db"
docker run --rm --network "$cluster" --read-only --cap-drop ALL \
    -e ITOMS_DB_HOST="$old_db" -e ITOMS_DB_NAME=itoms -e ITOMS_OWNER_PASSWORD_FILE=/run/secrets/owner \
    -v "$scratch/owner:/run/secrets/owner:ro" "$image" migrate
sql "$old_db" < deploy/database/grants.sql
sql "$old_db" <<'SQL'
SET ROLE itoms_owner;
CREATE TABLE ci_restore_marker (value text PRIMARY KEY);
INSERT INTO ci_restore_marker VALUES ('synthetic-backup-marker');
SQL
start_app "$old_db"
assert_ready
echo 'Production-mode candidate passed PostgreSQL readiness.'
docker rm -fv "$app" >/dev/null

docker exec --user postgres "$old_db" pg_dump -Fc -d itoms > "$scratch/backup.dump"
test -s "$scratch/backup.dump"
(cd "$scratch"; sha256sum backup.dump > backup.sha256)

sql "$old_db" <<'SQL'
INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
VALUES (9999, 'synthetic incompatible migration', true, decode('00', 'hex'), 0);
UPDATE ci_restore_marker SET value = 'after-incompatible-migration';
SQL
start_app "$old_db"
state=$(timeout 35s docker wait "$app")
test "$state" = 1
docker logs "$app" 2>&1 | grep -Fq 'Production database schema is not ready'
test "$(sql "$old_db" -Atc 'SELECT max(version) FROM _sqlx_migrations')" = 9999
docker rm -fv "$app" >/dev/null
echo 'Candidate refused the incompatible schema without modifying migration history.'

(cd "$scratch"; sha256sum --check backup.sha256)
start_db "$restored_db"
docker exec -i --user postgres "$restored_db" pg_restore --exit-on-error --single-transaction \
    --no-owner --role=itoms_owner --dbname=itoms < "$scratch/backup.dump"
sql "$restored_db" < deploy/database/grants.sql
test "$(sql "$restored_db" -Atc 'SELECT value FROM ci_restore_marker')" = synthetic-backup-marker
test "$(sql "$restored_db" -Atc 'SELECT max(version) FROM _sqlx_migrations')" = 12
start_app "$restored_db"
assert_ready
echo 'Verified backup restored into a fresh PostgreSQL cluster and the prior schema regained readiness.'
