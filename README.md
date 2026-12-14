# ITOMS

Foundation A is a local development shell. Only the two public probes in [OpenAPI](docs/openapi.yaml) are implemented. All 16 business modules are labels. There are no accounts, business records, migrations or production deployment. Use synthetic data only.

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

Run from the root each session. The API ignores DATABASE_URL and uses only loopback port 55432, user and database itoms_dev. The bootstrap role is a development-only PostgreSQL administrator. The named volume itoms-dev_pgdata persists across container restarts.

```powershell
$env:ITOMS_DEV_PASSWORD = (Get-Content -LiteralPath .env -Raw).Trim() -replace '^ITOMS_DEV_PASSWORD=', ''
docker compose -p itoms-dev config -q
if ($LASTEXITCODE) { throw 'Invalid ITOMS configuration' }
docker compose -p itoms-dev up -d --wait db
if ($LASTEXITCODE) { throw 'ITOMS database startup failed' }
docker compose -p itoms-dev exec -T db psql -U itoms_dev -d itoms_dev -c 'SELECT current_database(), current_user, 1;'
if ($LASTEXITCODE) { throw 'ITOMS database check failed' }
cargo run --locked
```

In another terminal run `npm.cmd --prefix web run dev` and open http://127.0.0.1:5173. Vite proxies /api to Axum on 127.0.0.1:38180. Health returns 200 independently of PostgreSQL. Readiness runs SELECT 1 with a three-second deadline and returns 200 or a generic 503. The shell refreshes on load and on demand.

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
