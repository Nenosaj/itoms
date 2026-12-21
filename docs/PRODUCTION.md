# ITOMS V1 production runbook

Use a separate release directory and an approved single-host Docker installation. The production file is `compose.production.yaml`. Run the commands from Bash on Linux or an authorized WSL distribution with Docker Desktop integration. Commands here are for an approved deployment or synthetic rehearsal.

## Release and configuration

Build from a reviewed revision with `docker build --pull --no-cache-filter runtime -t itoms:<release> .`. Record the source revision, platform, image ID or registry digest, installed runtime package versions, build results and scan findings. Save or make the verified image available on the recovery host. Never promote an unreviewed moving tag. The Dockerfile and Compose file pin the Docker Official Image indexes for Node 24.24.0 on Debian 13, Rust 1.100.1 on Debian 13, Debian 13 slim, and PostgreSQL 17.12 on Alpine 3.25. The runtime build refreshes selected packages from Debian's signed repositories. Cargo and npm use committed lockfiles. Review newer security patches when cutting each release. Scan the saved app image and the pinned PostgreSQL image. Also scan active Rust dependencies and the frontend lockfile because binary and OS scanners may miss bundled packages.

Store the following values in an operator-only environment file outside Git:

```dotenv
COMPOSE_PROJECT_NAME=itoms-prod
ITOMS_APP_IMAGE=itoms:<verified-release>
ITOMS_AUTH_ORIGIN=https://itoms.example.home.arpa
ITOMS_TRUSTED_PROXY_IP=<approved-Caddy-peer-IP>
ITOMS_PROXY_NETWORK=itoms-prod-proxy
ITOMS_SECRET_DIR=/absolute/path/to/restricted/itoms-secrets
ITOMS_LOG_LEVEL=info
```

Set the shell function using the actual path. Do not put secrets in the environment file.

```bash
env_file=/absolute/path/to/production.env
dc() { docker compose --env-file "$env_file" -f compose.production.yaml "$@"; }
dc config --quiet
```

| Runtime setting | Behavior |
| --- | --- |
| `ITOMS_ENV` | Image defaults to `production`. Local builds default to `development`, which accepts only loopback listeners. |
| `ITOMS_BIND` | Production Compose uses `0.0.0.0:38180`. Local default is `127.0.0.1:38180`. |
| `ITOMS_DB_HOST`, `ITOMS_DB_PORT`, `ITOMS_DB_NAME` | Production requires explicit host and database and defaults to 5432. The existing local defaults are preserved. The private production DB network stays on the same Docker host. |
| `ITOMS_AUTH_ORIGIN` | Exact browser origin, with HTTPS in production, no trailing slash, no credentials and no explicit default port. Local HTTP is limited to the existing Vite origin. |
| `ITOMS_TRUSTED_PROXY_IP` | Production accepts the exact TCP peer on the dedicated network. It requires the expected Host and one `X-Forwarded-Proto: https` header. Client-IP forwarding is ignored. Local health probes can use loopback. |
| `ITOMS_RUNTIME_PASSWORD_FILE`, `ITOMS_OWNER_PASSWORD_FILE` | Independent secret files for server and administrative commands. The server never receives owner credentials. |
| `ITOMS_AUTH_KEY_FILE` | Exactly 32 random bytes encoded as 64 hex characters in a protected file. Existing development environment variables remain supported. |
| `ITOMS_LOG_LEVEL` | `info` adds startup and drain notices. `warn` suppresses those notices. Failure and scheduler messages remain available. |

The app serves Vue and the API from one origin. The shell document is revalidated. Fingerprinted assets are immutable. API errors stay separate from frontend routing. The app requires the production migration readiness grant. When adding migrations, update the configured readiness check and test both the prior and new schema. Production sessions use the `__Host-` prefix, Secure, HttpOnly and SameSite=Strict. Writes require the exact browser Origin. TLS-facing responses carry HSTS, CSP, no-referrer, anti-framing and no-sniff headers. CSP permits inline styles for existing Vue components.

### Image and dependency findings

- Vite 7.3.8, Vue 3.5.48 and Tokio 1.51.6 address the reviewed Vite development server, Vue server-renderer and Tokio I/O advisories. The production bundle does not run Vite or server-side Vue. The Node production-dependency audit reported zero findings. Full npm audit still reports build and lint tool findings in the development tree. Keep build inputs controlled and review those findings before using the tools on untrusted inputs.
- OSV found lockfile entries for SQLite and RSA outside the enabled Linux dependency graph. The Rand notice requires a re-entrant custom logger that ITOMS does not install. The `rpassword` notice concerns interrupted password entry in the local bootstrap terminal. Use a private terminal and treat an interrupted entry as potentially disclosed. The Krilla text dependencies retain their maintenance notices. Track these residual findings for dependency maintenance.
- App image, Linux amd64. Upgraded seven Debian packages from the signed stable repositories. Trivy moved from 57 to 48 high package findings, with zero critical or secret matches. The nine cleared instances covered glibc secure execution, two OpenSSL QUIC flaws, Zstandard decompression and shadow account tools. The remaining 48 are package-level matches across util-linux, dpkg, ACL, SQLite, systemd-homed, ncurses and Perl Archive::Tar. Trivy lists no stable fixes for those instances. The runtime executable links glibc and libgcc and uses none of those affected paths. It runs as UID 10001 with a read-only root, no capabilities and no new privileges. It accepts neither packages, terminal definitions nor archives for those system tools to interpret. [Debian Security Tracker](https://security-tracker.debian.org/tracker/)
- PostgreSQL image, Linux amd64. The Alpine image removed the Trixie libxml2 finding and test private-key match. Debian Trixie still lists the vulnerable XML version and publishes no stable fix for it. PostgreSQL can parse XML for SQL clients even though ITOMS passes attachment bytes and ordinary typed query parameters. The replacement scan shows one critical and 33 high findings with zero secret matches. The critical Go TLS session-resumption report and 30 high Go package findings come from `gosu`, which switches Unix users and executes PostgreSQL without serving TLS or processing network requests. Three Alpine matches refer to one BusyBox FTP resume advisory. The database and backup services have no FTP workflow and run on the internal bridge. Recheck patched base images and residuals before launch. [Debian libxml2 advisory](https://security-tracker.debian.org/tracker/CVE-2026-6653), [Go TLS advisory](https://github.com/golang/go/issues/77113), [BusyBox advisory](https://access.redhat.com/security/cve/cve-2026-124747)

## Credential provisioning and recovery

Before installation, prepare four independently random password files named `cluster-password`, `owner-password`, `runtime-password` and `backup-password`. Use an approved password generator or a vetted OS CSPRNG, with at least 32 random bytes per generated password. Generate `auth-key` from 32 independent CSPRNG bytes, encoded as hex. File-backed Compose secrets are bind mounts. Keep the directory outside the checkout, restrict access to its custodians, and allow each mounted file to be read only by the relevant container UID. Verify the effective Windows or WSL ACL and actual readability by the service identity. Restrict Docker administration to trusted host administrators. Keep an encrypted off-host copy of the MFA key separate from the database backups. Both authorized custodians must be able to retrieve it through an audited recovery procedure.

Protect recovery codes as user-specific secrets with separate recovery custody. Never use shared administrator credentials. Keep at least two enrolled named administrators. If one account is lost, use its recovery workflow or the other administrator's supported operations. If both authenticators and all recovery codes are lost, preserve the database, escalate to both custodians, and restore a verified recovery point only when it includes usable credentials and the matching MFA key. Escalate for an authorized incident recovery plan if that fails. The initial bootstrap command refuses to run once any account exists.

## Fresh database and first administrator

1. Have the infrastructure owner create the dedicated proxy bridge, attach only the approved Caddy instance and ITOMS, and assign Caddy a stable peer IP. Validate the Caddy route privately before enabling traffic. Use the approved internal CA, DNS and firewall scopes. Allow client HTTPS to Caddy only, with no public DNS/port forward and no direct app or database access. Caddy must preserve the original Host and replace client-supplied forwarded protocol headers with the TLS scheme. This runbook does not change Caddy, DNS or firewall settings automatically.

   Where the approved issuer is Caddy's internal CA, the site block follows this pattern. Distribute the correct CA root to authorized clients through the approved trust process.

   ```caddyfile
   itoms.example.home.arpa {
       tls internal
       reverse_proxy itoms-prod-app:38180
   }
   ```

2. Start the empty DB only. Run the role bootstrap once on the fresh production volume, over the local peer-authenticated socket.

```bash
dc up -d --wait db
dc exec -T --user postgres db psql -X -d itoms < deploy/database/bootstrap.sql
dc exec --user postgres db psql -X -d itoms -c '\password itoms_owner'
dc exec --user postgres db psql -X -d itoms -c '\password itoms_runtime'
dc exec --user postgres db psql -X -d itoms -c '\password itoms_backup'
dc run --rm --no-deps migrate
dc exec -T --user postgres db psql -X -d itoms < deploy/database/grants.sql
```

Enter the corresponding file value at each hidden password prompt. The cluster password is available to the database container for initialization. The database owner migrates the schema without cluster administrator privileges. The grants check enables the runtime and read-only backup logins after verifying object privileges. PostgreSQL uses SCRAM over the single-host internal database network with TLS disabled and no published port. The backup client runs as UID 70 in the Alpine image. Caddy provides client-facing TLS with the separately managed internal CA.

3. Run `dc run --rm --no-deps migrate bootstrap-admin <named-user>` in a private terminal. Start the app with `dc up -d --wait app`. Enroll MFA over trusted HTTPS and verify recovery codes. Provision a second named administrator with fresh MFA and verify that both can sign in independently. Test session revocation and ensure MFA keys and codes are in the appropriate custody.

## Backups and recovery

Use the maintained `age` and `age-keygen` tools on the authorized host. Keep only the public recipients file on the scheduled backup host. Keep the private decryption identities in controlled recovery custody. PostgreSQL's custom dump contains a consistent snapshot of records, audit, schema and all four attachment stores. It preserves database object ACLs. Recover cluster roles with the bootstrap script and independent secret files before restoring. Cluster-wide objects and configuration are recovered from the versioned runbook and escrow. Keep copies of the release image, Compose/env settings, secret inventory, Caddy CA state and procedures separate from Git and data backups.

```bash
bash deploy/recovery.sh backup "$env_file" itoms-prod "$local_dir" "$recipients" "$approved_off_host"
bash deploy/recovery.sh freshness "$approved_off_host" 24
bash deploy/recovery.sh retention "$approved_off_host" 30
bash deploy/recovery.sh verify "$selected_bundle" "$escrowed_identity"
```

Both destinations must already exist. In the scheduler wrapper, use `findmnt -T "$approved_off_host"` or the host's SMB mapping check to compare the active mount to the approved source. Fail the task on mismatch, including a mountpoint that has fallen back to local storage. A missing or unwritable off-host path fails the backup command. The script streams the dump into authenticated encryption, verifies the copied checksum, publishes only complete bundles, and reports retention candidates without deleting them. Establish destination ACLs and versioned or deletion-resistant retention with the storage owner. Start with 30 days if approved. Review capacity based on attachment growth and recovery needs. Authenticated decryption and a real restore separately validate recoverability.

Schedule a daily Windows Task Scheduler task under the approved Docker Desktop/WSL identity. Invoke `wsl.exe -d <approved-distro> -- bash <operator-wrapper>`. The wrapper calls backup and freshness with explicit paths. Enable missed-run recovery, failure notification to both staff, a bounded retry and a no-overlap rule. Schedule a separate freshness check frequently enough to warn before the 24-hour target. Test after sign-out and reboot. Docker Desktop start-at-sign-in does not establish service before sign-in. Neither the **24-hour RPO** nor the **two-hour RTO** is established by a small same-host restore.

For a recovery drill, use a separate `itoms-restore-*` Compose project, dedicated volume and private network. Set the distinct project in its environment file as well. Start its database only, run the role bootstrap and set new role passwords. Leave its app, scheduler and proxy route off during restore. Use protected, encrypted local scratch space with enough capacity for the decrypted archive:

```bash
bash deploy/recovery.sh restore "$restore_env" itoms-restore-drill "$selected_bundle" "$escrowed_identity" "$private_scratch"
```

Run `grants.sql` against the restore database, check migration checksums, role rights, selected operational totals and attachment hashes, and confirm MFA with the matching escrowed key under an isolated hostname. Time the whole recovery from off-host retrieval through service and operator sign-in. Account for data written after the restore point. Keep drill output restricted.

## Restricted evaluation and Linux host portability

For an approved internal evaluation, initialize a fresh persistent database through the normal migrations and grant checks. Verify host security updates, proxy image security, the approved client firewall scope, internal DNS, client CA trust, both named administrators with MFA, and targeted application smoke checks before accepting the evaluation. Keep accounts and records within the approved evaluation scope. If backup scheduling, off-host copies, host recovery and representative restoration are deferred, record those gates and keep routine operational records out until operational readiness is established.

For a future move to a compatible Linux container host, retain the internal hostname and point the authorized proxy and DNS at the new host. Pin the release image and PostgreSQL digests and map the new host's protected secret directory and independent persistent database volume. An empty installation uses the existing bootstrap and migrations. Transfer operational data with an encrypted backup and a verified restore, together with the separately escrowed matching MFA key. Adapt the proxy network and trusted peer address to the new topology. Windows scheduling and SMB access are host integrations and stay outside the application images. Verify the target platform's Compose or equivalent support, persistent storage permissions, network isolation and recovery performance when a migration is planned.

## Upgrade, rollback and operations

At an approved maintenance window, withdraw the ITOMS route or stop application writes. Make and verify a pre-change off-host backup. Record the old image digest and data version. Rehearse schema changes on a restored copy. Run the new image's one-off migration and grants checks, start the new app and reopen only the ITOMS route after smoke checks. Never edit applied migrations. Roll back the image only when schema compatibility is proven. Otherwise restore the verified pre-change backup into a fresh volume and switch over after integrity checks. Keep the old volume isolated for diagnosis and reconcile writes after the restore point.

| Signal | Procedure |
| --- | --- |
| Liveness and readiness | Check HTTPS `/api/health` and `/api/ready` from an approved client and inspect `dc ps`. Docker health checks report failures without restarting an unhealthy but still-running process. Escalate sustained failures. |
| Scheduler | Review Maintenance's latest successful run and recent due occurrences. Check bounded logs using `dc logs --since 1h app`. Reconcile overdue maintenance after planned downtime. A restart resumes durable scheduler work. |
| Backups and disk | Review task exit status and alert on stale copies. Check Windows disk and Docker virtual disk free space. Review PostgreSQL size and the size of its four attachment relations through authorized aggregate queries. |
| Restart recovery | During an approved window, measure host reboot and Docker startup, Caddy service recovery, application readiness and maintenance catch-up. Confirm existing services are unaffected. The workstation is a single point of failure. |
| Attachments | Upload only business files from known sources and scan them on a managed workstation before upload and before opening downloaded copies. Quarantine suspicious files outside ITOMS and notify the two administrators. File types, matching signatures and the 25 MiB limit do not detect malware. Approve retention and scanning policy before accepting operational attachments. |

### Deployment acceptance checklist

- Pin and scan the release image and DB image, resolve applicable advisories, and record accepted residual risks.
- Confirm authorized-client TLS and CA trust, rejected unauthorized networks, secure cookies, cross-origin write rejection, and no direct app or PostgreSQL exposure.
- Verify both administrators, MFA and recovery, session revocation, attachment upload/download, audited writes, one report export, and maintenance catch-up.
- Verify migration checksums, owner/runtime/backup separation, append-only audit permissions and least-privilege containers.
- Demonstrate encrypted off-host backup, alerting, retention procedure and a timed recovery on an approved separate target. Verify host reboot recovery separately.
- Approve the go-live window. Preserve the documented Chrome, reporting, audit and dependency limitations.

### Independent packaging acceptance, 2026-12-18

Disposable Linux amd64 verification passed fresh initialization, migration and grants checks, same-origin assets and API, secure cookies, MFA, session revocation, fail-closed configuration, foreign Origin rejection, and rejection of forwarded headers from an untrusted peer. The app and database exposed zero host ports. Only the isolated HTTPS proxy listened on loopback. Chrome used a dedicated profile with a certificate pin for the disposable endpoint. It verified keyboard focus, reflow at 375, 768 and 1440 px, navigation, ticket creation, byte-for-byte attachment download, CSV download and rejection of a replayed cookie after sign-out. The API checks also covered PDF, DOCX and XLSX exports.

Graceful stop and restart caught up three distinct maintenance occurrences without duplicates. A synthetic encrypted backup, copy to a second local directory, freshness check and authenticated decryption took 2 seconds. The restore command took 1 second. Fresh recovery provisioning through migrations, six integrity comparisons, restored readiness, MFA sign-in and archive corruption checks took 19 seconds. A missing destination and invalid recipients failed without publishing another backup. Altered ciphertext failed both checksum verification and authenticated decryption after a checksum was recomputed. The 24-hour RPO and two-hour RTO require an approved representative off-host recovery drill.

Packaging is accepted for the reviewed source revision and does not authorize deployment. Launch still requires approval for the dedicated bridge and stable Caddy peer, HTTPS route and internal CA, client trust distribution, internal DNS and firewall scope, production credential and MFA-key custody, backup storage and ACLs, retention and attachment policy, Windows scheduling and alerts, sign-out and reboot checks, and a timed representative restore followed by a go-live decision.
