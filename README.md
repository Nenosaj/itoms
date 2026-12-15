# ITOMS

ITOMS provides local accounts, MFA, ticket management, standalone tasks and two public service probes. See [OpenAPI](docs/openapi.yaml) for the current endpoints. Use synthetic data only.

## First run in PowerShell

Use Node 24.12+ with npm, current stable Rust with rustfmt and Clippy, and Docker Compose v2+ with Linux containers. Start in this directory. Verify the Docker context is local, the project name is unused on first setup and ports 55432, 38180 and 5173 are free. Stop on conflicts. Do not reuse another project's credentials, containers or volumes.

```powershell
rustc -V
cargo -V
node -v
npm.cmd -v
npm.cmd ping
docker context show
docker info --format '{{.OSType}}'
docker compose ls -a
docker ps -a --filter label=com.docker.compose.project=itoms-dev
docker volume ls --filter name=itoms-dev
docker network ls --filter name=itoms-dev
netstat -ano -p tcp | Select-String ':(55432|38180|5173) '
```

Stop before startup if Docker inventory is inaccessible or the context cannot be verified. Compose configuration validation alone cannot check for collisions with existing resources.

Generate a local password once. The exclusive create protects an existing .env. Keep the file private. PostgreSQL sets its password when initializing an empty volume. Changing the file alone will not rotate it.

```powershell
node -e "require('node:fs').writeFileSync('.env','ITOMS_DEV_PASSWORD='+require('node:crypto').randomBytes(32).toString('hex'),{flag:'wx'})"
```

Use the checked dependency versions in Cargo.lock and web/package-lock.json. On Windows the default Rust MSVC toolchain needs Visual C++ Build Tools and a Windows SDK. A working rustc version check alone does not verify linker availability.

```powershell
cargo fetch --locked
npm.cmd --prefix web ci
```

For the Windows GNU alternative verified on this host, install the Rust GNU toolchain with Clippy and rustfmt once. Extract LLVM-MinGW 20261202 UCRT x86_64 into target/ for dlltool. Use these session settings in the API terminal before running Cargo. Rust's own GCC linker supplies the matching runtime libraries.

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal --component clippy,rustfmt --no-self-update
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
$env:PATH = "$PWD\target\llvm-mingw-20261202-ucrt-x86_64\bin;$env:PATH"
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "$(rustc --print sysroot)\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained\x86_64-w64-mingw32-gcc.exe"
```

## Start the development stack

The examples use the neutral project name for new development environments. To keep using an existing isolated Compose environment, substitute its current project name consistently in these commands. Keep operational data and credentials outside the source checkout and review outgoing Git history before publishing.

Run from the root each session. The API ignores DATABASE_URL and uses only loopback port 55432, user and database itoms_dev. The bootstrap role is a development-only PostgreSQL administrator. The named volume itoms-dev_pgdata persists across container restarts.

```powershell
$env:ITOMS_DEV_PASSWORD = (Get-Content -LiteralPath .env -Raw).Trim() -replace '^ITOMS_DEV_PASSWORD=', ''
docker compose -p itoms-dev config -q
if ($LASTEXITCODE) { throw 'Invalid ITOMS configuration' }
docker compose -p itoms-dev up -d --wait db
if ($LASTEXITCODE) { throw 'ITOMS database startup failed' }
docker compose -p itoms-dev exec -T db psql -U itoms_dev -d itoms_dev -c 'SELECT current_database(), current_user, 1;'
if ($LASTEXITCODE) { throw 'ITOMS database check failed' }
```

Use the database owner terminal for migrations and first-account provisioning. Migrations create the restricted `itoms_runtime` role with login initially disabled.

```powershell
cargo run --locked -- migrate
docker compose -p itoms-dev exec db psql -U itoms_dev -d itoms_dev
```

At the psql prompt, run `\password itoms_runtime` and enter a separate strong password. Run `ALTER ROLE itoms_runtime LOGIN;` and exit with `\q`. Store the runtime password in the ignored `.env.runtime` file as a single line. Run first-account provisioning from the owner terminal.

```powershell
cargo run --locked -- bootstrap-admin first-admin
```

Generate the MFA encryption key once. Retain it with access separate from database backups. Losing it makes existing authenticator secrets unreadable. Run the API in a separate terminal with runtime credentials and the MFA key.

```powershell
node -e "require('node:fs').writeFileSync('.env.auth-key',require('node:crypto').randomBytes(32).toString('hex'),{flag:'wx'})"
Remove-Item Env:ITOMS_DEV_PASSWORD -ErrorAction SilentlyContinue
$env:ITOMS_RUNTIME_PASSWORD = (Get-Content -LiteralPath .env.runtime -Raw).Trim()
$env:ITOMS_AUTH_KEY = (Get-Content -LiteralPath .env.auth-key -Raw).Trim()
$env:ITOMS_AUTH_ORIGIN = 'http://127.0.0.1:5173'
cargo run --locked
```

The migration command is safe to repeat. Run the bootstrap command only on first setup. It prompts for a password without echo and succeeds only while the account table is empty. Use at least 15 characters. The first administrator enrolls an authenticator at sign-in and saves the one-time recovery codes. Under **Account security**, either administrator can create another administrator with equal authority. Have the recipient enter their initial password privately or share an initial password through a secure channel, and let the recipient enroll MFA. Changing a password revokes all existing sessions, including pending MFA challenges.

Under **Account security**, replace recovery codes with the account password and a fresh authenticator code. Saving the replacement set invalidates all prior codes. To replace an authenticator, sign in with the account password and choose **Reset authenticator** at the MFA prompt. Confirm a code from the replacement authenticator and prove possession of the previous authenticator or a saved recovery code. The completed reset rotates all recovery codes and revokes earlier sessions. Use the final recovery code in this reset flow. A normal sign-in keeps that code available so an interrupted recovery cannot spend it. Recovery requires a current factor or a saved code. Account deletion, disablement and role changes are outside this foundation.

In another terminal run `npm.cmd --prefix web run dev` and open http://127.0.0.1:5173. Vite proxies /api to Axum on 127.0.0.1:38180. The API accepts state-changing auth requests only from the configured browser origin. The local HTTP origin uses a development cookie. An HTTPS origin uses a Secure, HttpOnly, SameSite=Strict host cookie.

Health returns 200 independently of PostgreSQL. Readiness runs SELECT 1 with a three-second deadline and returns 200 or a generic 503.

## Verify

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
npm.cmd --prefix web run format
npm.cmd --prefix web run lint
npm.cmd --prefix web run typecheck
npm.cmd --prefix web test
npm.cmd --prefix web run build
```

Run `node tests/tickets/run.mjs rust` to exercise authentication and tickets against disposable PostgreSQL. The runner creates and removes its own Docker Compose project, separate from the development stack.

## Tickets

Run the development migrations, sign in and open **Tickets**. Quick creation records completed work directly as Resolved and defaults to P4. Open the same ticket and select Reopened to expand its details. Standard creation starts Open and uses the impact and urgency matrix. Select at most two assignees. Use a work update to record a contribution. A comment or assignment by itself does not establish contribution credit.

Open, In Progress, Pending and Reopened tickets can move into In Progress, Pending, Resolved or Cancelled. Resolved tickets can be closed or reopened. Closed or Cancelled tickets must be reopened before returning to an active workflow. Pending requires a reason and resolution requires notes. Priority overrides require justification. On an edit conflict, reload to review the latest version before reapplying changes.

Authenticated IT staff can download ticket attachments. The current allowlist is PDF, PNG, JPEG, UTF-8 TXT, LOG and CSV. Files must be no larger than 25 MiB and are checked for supported signatures or text content. Attachments are stored in PostgreSQL alongside their metadata and changes to history. This keeps writes transactional at development scale. Production storage, retention and malware screening still need review. [OWASP file upload guidance](https://cheatsheetseries.owasp.org/cheatsheets/File_Upload_Cheat_Sheet.html)

See [Ticket regression testing](docs/TICKET_TESTING.md) for the complete verification commands, test scope and acceptance evidence.

## Standalone tasks

After applying the development migrations, sign in and open **Tasks**. Create an Open task, select a manual priority and optionally add a deadline or up to two assignees. Switch between **List** and **Kanban** for the same results. Use **Edit task** to update the fields, complete or reopen the task, or cancel it with a reason. Cancelled tasks remain in history.

See the [Standalone Task Management guide](docs/TASK_TESTING.md) for the lifecycle, API, and regression coverage.

Build runs vue-tsc before Vite. The Node tests work without npm installation. With the local API and database running, use a third terminal for live checks. The outage check temporarily stops only this development database.

```powershell
npm.cmd --prefix web run smoke
docker compose -p itoms-dev stop db
try {
    $env:ITOMS_TEST_DOWN = '1'
    npm.cmd --prefix web run smoke
} finally {
    Remove-Item Env:ITOMS_TEST_DOWN
    docker compose -p itoms-dev up -d --wait db
}
npm.cmd --prefix web run smoke
```

At 375, 768 and 1440 CSS pixels, check for horizontal overflow, visible keyboard focus, mobile navigation and readable light/dark themes. Use **Check again** during the outage and after recovery. Expect health to stay green and readiness to fail then recover. Redirects must never count as successful probes.

Stop foreground processes with Ctrl+C and use `docker compose -p itoms-dev stop db` to preserve the database. Do not delete the volume to troubleshoot.

See [status](docs/STATUS.md) for verification gaps and [roadmap](docs/ROADMAP.md) for scope.
