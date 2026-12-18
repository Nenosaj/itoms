#!/usr/bin/env bash
# Linux/WSL client. All durable backups contain encrypted data only.
set -euo pipefail
umask 077

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
staging=
plaintext=
cleanup() {
    if [[ -n "$plaintext" ]]; then rm -f -- "$plaintext"; fi
    if [[ -n "$staging" ]]; then
        rm -f -- "$staging/database.dump.age" "$staging/sha256"
        rmdir -- "$staging"
    fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'printf "ITOMS recovery command failed (line %s).\n" "$LINENO" >&2' ERR

die() { printf '%s\n' "$*" >&2; exit 1; }
compose() { docker compose --env-file "$env_file" -f "$root/compose.production.yaml" -p "$project" "$@"; }
digest() { sha256sum < "$1" | cut -d' ' -f1; }

verify_checksum() {
    local bundle=$1 expected
    expected=$(< "$bundle/sha256")
    [[ "$expected" =~ ^[a-f0-9]{64}$ ]] || die "Invalid backup checksum."
    [[ $(digest "$bundle/database.dump.age") == "$expected" ]] || die "Backup checksum mismatch."
}

publish() {
    local destination=$1 name=$2
    [[ ! -e "$destination/$name" ]] || die "Backup destination already contains this generation."
    mv -T -n -- "$staging" "$destination/$name"
    [[ ! -e "$staging" ]] || die "Backup publication failed."
    staging=
}

case "${1:-}" in
    backup)
        [[ $# == 5 || $# == 6 ]] || die "Usage: $0 backup ENV PROJECT LOCAL_DIRECTORY RECIPIENTS [OFF_HOST_DIRECTORY]"
        env_file=$2 project=$3 destination=$4 recipients=$5
        [[ -d "$destination" ]] || die "Create the approved local backup directory first."
        if [[ $# == 6 ]]; then
            [[ -d "$6" && ! "$6" -ef "$destination" ]] || die "The approved off-host directory must already be mounted and different from local storage."
        fi
        staging=$(mktemp -d -- "$destination/.partial.XXXXXXXX")
        name="itoms-$(date -u +%Y%m%dT%H%M%SZ)-${staging##*.}"
        compose run --rm -T --no-deps backup |
            age -R "$recipients" -o "$staging/database.dump.age"
        digest "$staging/database.dump.age" > "$staging/sha256"
        verify_checksum "$staging"
        publish "$destination" "$name"
        if [[ $# == 6 ]]; then
            staging=$(mktemp -d -- "$6/.partial.XXXXXXXX")
            cp -- "$destination/$name/database.dump.age" "$destination/$name/sha256" "$staging/"
            verify_checksum "$staging"
            publish "$6" "$name"
        fi
        printf 'Backup completed: %s\n' "$name"
        ;;
    verify)
        [[ $# == 3 ]] || die "Usage: $0 verify BUNDLE IDENTITY"
        verify_checksum "$2"
        age -d -i "$3" "$2/database.dump.age" > /dev/null
        printf 'Checksum and authenticated decryption passed. Restore to verify database integrity.\n'
        ;;
    restore)
        [[ $# == 6 ]] || die "Usage: $0 restore ENV ISOLATED_PROJECT BUNDLE IDENTITY PRIVATE_SCRATCH"
        env_file=$2 project=$3 bundle=$4 identity=$5
        [[ "$project" =~ ^itoms-restore-[a-z0-9][a-z0-9-]*$ ]] || die "Restore requires a dedicated itoms-restore-* project."
        started=$SECONDS
        verify_checksum "$bundle"
        plaintext=$(mktemp -- "$6/itoms-restore.XXXXXXXX")
        age -d -i "$identity" "$bundle/database.dump.age" > "$plaintext"
        # Resolve by Compose project and service; never take a caller-supplied container ID.
        db_id=$(compose ps -q db)
        [[ -n "$db_id" ]] || die "Start the isolated target database first."
        [[ $(docker inspect -f '{{len .NetworkSettings.Networks}}/{{len .HostConfig.PortBindings}}' "$db_id") == 1/0 ]] ||
            die "Restore database must have one private network and no published ports."
        network=$(docker inspect -f '{{range $name, $config := .NetworkSettings.Networks}}{{$name}}{{end}}' "$db_id")
        [[ "$network" == "$project-db-net" && $(docker network inspect -f '{{.Internal}}' "$network") == true ]] ||
            die "Restore database is not on the expected isolated project network."
        empty_sql="SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relkind IN ('r','p','v','m','S')"
        relations=$(compose exec -T --user postgres db psql -XAtq -v ON_ERROR_STOP=1 -d itoms -c "$empty_sql")
        [[ "$relations" == 0 ]] || die "Restore target must have an empty application schema."
        compose exec -T --user postgres db pg_restore --exit-on-error --single-transaction --no-owner --role=itoms_owner --dbname=itoms < "$plaintext"
        started=$((SECONDS - started))
        printf 'Database restore completed in %s seconds. Run grants and operational integrity checks before starting the application.\n' "$started"
        ;;
    freshness|retention)
        [[ $# == 3 && "$3" =~ ^[1-9][0-9]{0,4}$ && -d "$2" ]] ||
            die "Usage: $0 freshness DIRECTORY HOURS | $0 retention DIRECTORY DAYS"
        shopt -s nullglob
        latest=
        now=$(date -u +%s)
        for bundle in "$2"/itoms-????????T??????Z-*; do
            [[ -d "$bundle" ]] || continue
            name=${bundle##*/}
            stamp=${name:6:16}
            instant=$(date -u -d "${stamp:0:4}-${stamp:4:2}-${stamp:6:2} ${stamp:9:2}:${stamp:11:2}:${stamp:13:2}Z" +%s)
            [[ "$instant" -le "$now" ]] || die "A backup timestamp is in the future."
            latest=$bundle
            if [[ "$1" == retention ]] && ((now - instant >= $3 * 86400)); then
                printf 'Review for retention: %s\n' "$name"
            fi
        done
        if [[ "$1" == freshness ]]; then
            [[ -n "$latest" ]] || die "No completed backups."
            verify_checksum "$latest"
            ((now - instant < $3 * 3600)) || die "Latest verified copy is too old."
            printf 'Latest backup checksum passed. Backup age: %s minutes.\n' "$(((now - instant) / 60))"
        fi
        ;;
    *) die "Commands: backup, verify, restore, freshness, retention" ;;
esac
