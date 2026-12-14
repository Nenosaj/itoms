# Project status

## Foundation B completion review, 2026-12-14

- Confirmed that the API used the development database owner, expired-session cleanup ran under an account lock and the login throttle distinguished existing names from unknown ones. The API now connects only as the restricted runtime role. Migration and bootstrap commands retain owner credentials. Cleanup acquires expired rows in bounded batches outside account transactions. Login applies the same attempt policy to existing and unknown names.
- Added audited authenticator reset using a password challenge, an existing TOTP or recovery code, and proof of possession of the replacement authenticator. Successful reset rotates recovery codes and revokes other sessions. Recovery-code regeneration requires the account password and a fresh TOTP, and invalidates all old codes in the same transaction. Ordinary sign-in preserves the final recovery code for reset. Administrators cannot disable, delete, or change roles of existing accounts through the API. The runtime role also cannot delete accounts, update their roles, modify audit rows or run migrations.
- Rust formatting, strict Clippy, locked build and all 3 tests passed. PostgreSQL integration ran application routes under the restricted role and covered concurrent reset, regeneration and recovery-code use, final-code preservation, prior-session revocation, origin checks, uniform throttling and denied database operations. Frontend formatting, lint, type checking, build and both Node tests passed.
- Interactive bootstrap succeeded. Live Chrome at 375 and 1440 CSS pixels exercised enrollment, TOTP and recovery sign-in, code replacement, reset, revocation, anonymous and operator denial, and equal administrator provisioning. The follow-up final-code browser test confirmed that ordinary redemption was refused, abandoning a reset preserved the code, and a verified reset restored ten codes. PostgreSQL confirmed all three migrations and the API connection as `itoms_runtime` without superuser, database creation or role creation rights.

The development login limits are shared within the instance, so sustained traffic can still delay another login for a minute. Account recovery requires a password and a surviving authenticator or recovery code. Total credential loss requires a separately approved operational recovery process. Verify HTTPS and operational key custody during deployment.

Foundation B is recommended for development acceptance. Review the uncommitted changes and results before continuing to the next roadmap slice.

## Foundation B authentication, 2026-12-14

Implemented local accounts, one-time interactive administrator bootstrap, equal administrator roles, Argon2id passwords, encrypted TOTP seeds with replay protection, and hashed single-use recovery codes. Password verification issues a five-minute MFA challenge. Successful MFA rotates it into a revocable eight-hour session. Logout revokes the current session and password changes revoke all sessions for the account. Authentication POSTs enforce the configured browser origin. PostgreSQL tracks rate limits and append-only audit events. The Vue shell includes sign-in, MFA, recovery-code display and account security.

- Rust formatting, strict Clippy and locked build passed with the existing GNU setup. Rust tests passed 3/3, including the migration and auth workflow against a fresh synthetic PostgreSQL schema. Verified concurrent bootstrap and recovery-code use, TOTP enrollment and replay rejection, missing and foreign origin rejection, administrator parity, operator denial, logout, password change, throttling and audit protection.
- Frontend formatting, lint, type checking and build passed. Node tests passed 2/2. Headless Chrome passed form workflows at 375 and 1440 CSS pixels using stubbed responses. The PostgreSQL integration suite exercised the real Axum routes separately.
- Foundation B dependencies are locked. Migration and provisioning commands are documented in README. Only Foundation A was committed.

The initial verification used separate browser and backend coverage. A failed initial test run left a synthetic schema for inspection.

## Foundation A runtime verification, 2026-12-14

Accepted and checkpointed locally. Foundation A includes the Vue shell, public service probes and isolated PostgreSQL Compose configuration.

### Verified

- Rust and Cargo 1.100.1, Node 26.15.0, npm 11.21.3, Compose 5.4.0. Authorized retries restored registry and Docker access. npm ping took 284 ms. cargo generate-lockfile and cargo fetch --locked succeeded. npm.cmd --prefix web install generated the frontend lock. All 160 registry crates use crates.io and all 270 npm package entries have registry.npmjs.org URLs and integrity metadata.
- cargo fmt --check, cargo clippy --locked --all-targets -- -D warnings, cargo build --locked and cargo test --locked passed (1/1 closed-pool test). MSVC lacked link.exe. The GNU toolchain used LLVM-MinGW dlltool and Rust's GCC linker as documented in README. Default toolchain unchanged.
- Renamed Badge.vue to StatusBadge.vue for Vue lint and formatted App.vue. Under npm.cmd --prefix web, run format, run lint, run typecheck, run build and test passed (2/2). Node issued a module.register deprecation warning. npm flagged unapproved install scripts for oxide and esbuild. No blanket approvals or application dependency changes.
- Local Linux Docker engine, no conflicting project resources, successful temporary loopback binds on 55432, 38180 and 5173. Compose rejected missing credentials and passed config -q with the ignored local .env. Only itoms-dev db started, PostgreSQL 17.9 on 127.0.0.1:55432 with dedicated network and volume. SQL confirmed itoms_dev database and user, SELECT 1 and unchanged cluster identifier across container recreation.
- npm.cmd --prefix web run smoke passed 2/2 each before, during and after the isolated database stop. Health stayed 200. Readiness returned 200, generic 503 in about two seconds, then 200. POST to either probe returned 405 and an unknown route returned 404.
- Temporary Playwright driver under ignored target/ tested installed Chrome through Vite. At 375, 768 and 1440 CSS pixels both themes fit without horizontal overflow. Keyboard focus, module count, mobile expansion and Check again passed. Mobile outage and recovery matched the live probes.

### Limits and next step

Foundation A browser coverage was Chrome only. Clean npm ci reinstall, vulnerability audit, host reboot and backup restore were outside that verification.
