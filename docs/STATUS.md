# Project status

## Foundation A runtime verification, 2026-12-14

**Ready for acceptance review.** Git is initialized on main with no commits. Scope remains a single Rust crate, two public probes, a Vue development shell with 16 planned modules and isolated PostgreSQL. No business schema, accounts or Foundation B work.

### Verified

- Rust and Cargo 1.100.1, Node 26.15.0, npm 11.21.3, Compose 5.4.0. Authorized retries restored registry and Docker access. npm ping took 284 ms. cargo generate-lockfile and cargo fetch --locked succeeded. npm.cmd --prefix web install generated the frontend lock. All 160 registry crates use crates.io and all 270 npm package entries have registry.npmjs.org URLs and integrity metadata.
- cargo fmt --check, cargo clippy --locked --all-targets -- -D warnings, cargo build --locked and cargo test --locked passed (1/1 closed-pool test). MSVC lacked link.exe. The GNU toolchain used LLVM-MinGW dlltool and Rust's GCC linker as documented in README. Default toolchain unchanged.
- Renamed Badge.vue to StatusBadge.vue for Vue lint and formatted App.vue. Under npm.cmd --prefix web, run format, run lint, run typecheck, run build and test passed (2/2). Node issued a module.register deprecation warning. npm flagged unapproved install scripts for oxide and esbuild. No blanket approvals or application dependency changes.
- Local Linux Docker engine, no conflicting project resources, successful temporary loopback binds on 55432, 38180 and 5173. Compose rejected missing credentials and passed config -q with the ignored local .env. Only itoms-dev db started, PostgreSQL 17.9 on 127.0.0.1:55432 with dedicated network and volume. SQL confirmed itoms_dev database and user, SELECT 1 and unchanged cluster identifier across container recreation.
- npm.cmd --prefix web run smoke passed 2/2 each before, during and after the isolated database stop. Health stayed 200. Readiness returned 200, generic 503 in about two seconds, then 200. POST to either probe returned 405 and an unknown route returned 404.
- Temporary Playwright driver under ignored target/ tested installed Chrome through Vite. At 375, 768 and 1440 CSS pixels both themes fit without horizontal overflow. Keyboard focus, module count, mobile expansion and Check again passed. Mobile outage and recovery matched the live probes.

### Limits and next step

No blocking Foundation A findings. Browser coverage was Chrome only. No clean npm ci reinstall, vulnerability audit, host reboot or backup restore test. Local development only. Review results and lockfiles before authorizing a commit or any Foundation B work.
