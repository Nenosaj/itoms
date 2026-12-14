# Ticket Management regression tests

The tests use the documented ticket lifecycle, priority matrix, and IT staff permissions as the acceptance criteria. Assignment is separate from contribution. Completion assertions count distinct currently Resolved or Closed tickets and retain multiple resolution events in history. There is no reporting endpoint in this slice. These assertions check that the stored data supports deduplicated outcomes without choosing a future reporting period or eligibility policy.

## Run the suites

Run from the repository root with the Rust and Node toolchains in README, a local Docker Linux engine, and installed Chrome for browser suites. On this Windows host use the existing GNU Rust session setup from README.

```powershell
npm.cmd --prefix web ci
npm.cmd --prefix web/tests/browser-tools ci --ignore-scripts
node tests/tickets/run.mjs all --coverage
```

| Command | Scope |
|---|---|
| `node tests/tickets/run.mjs rust` | Existing Rust checks and PostgreSQL regression cases without Chrome |
| `node tests/tickets/run.mjs ui --coverage` | Vue UI regression cases with controlled API responses, no Docker database |
| `node tests/tickets/run.mjs browser` | Live Chrome, genuine MFA, real Axum routes, and PostgreSQL audit and statistics assertions |
| `node tests/tickets/run.mjs all --coverage` | All three suites, formatting, strict Clippy, builds, frontend lint and type checking, and the existing Node probes |

The full runner calls `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo build --locked`, and `npm --prefix web run` with `format`, `lint`, `typecheck`, and `build`. It runs the probes using `npm --prefix web test` or Node test coverage with `--coverage`. The underlying Rust command is `cargo test --locked -- --include-ignored --skip ticket_browser_live --test-threads=1`. The live browser wrapper runs separately with `cargo test --locked ticket_browser_live -- --ignored --nocapture`. Use the runner to supply its disposable database and browser settings.

The runner creates a uniquely named Compose project with an ephemeral loopback port, separate volume and generated database password. Each integration case has its own schema. The runner removes the project volume even when assertions fail. Live browser passwords are random per run and TOTP enrollment secrets stay in browser-test memory. The suites use event and response waits. They require no development credentials, existing ticket records, service restarts, or shared browser profile. The Playwright and TOTP dependencies are locked separately under `web/tests/browser-tools`.

## Requirements-to-test traceability

| Requirement | Evidence |
|---|---|
| Quick and standard creation, human IDs, concurrent creates and persistence | Rust `ticket_workflows` and `creates_concurrently_and_persists_quick_and_standard_tickets` create both forms, check distinct numeric `IT-` references under concurrency and reread persisted details. Vue UI exercises both entry forms. |
| Required fields, limits, invalid input and frontend bypass | Rust `rejects_invalid_fields_and_verifies_priority_matrix` omits required fields, submits blank and invalid values directly, checks length boundaries and verifies rejected creates leave no rows. Vue checks native required controls on both forms and on priority and status changes. |
| Single or joint assignment, duplicate prevention, and contribution attribution | Rust `ticket_workflows`, `rejects_invalid_fields_and_verifies_priority_matrix` and `separates_assignment_from_work_and_counts_distinct_outcomes`. The latter checks a noncontributing assignee, comments, two work actors and identity supplied by the authenticated session. Vue checks the two-assignee limit. Chrome checks dual assignment and real work updates from both technicians. |
| Joint and repeated completions count once, cancelled tickets count zero | Rust `separates_assignment_from_work_and_counts_distinct_outcomes` checks assignment-only exclusion, both actors, two resolution events on one ticket and subsequent cancellation. The live wrapper checks one distinct eligible ticket, two actors, two historical resolution events and a separate cancelled ticket. |
| Priority matrix and justified overrides | All nine approved pairs are tested against literal expected values in Rust and Vue. Rust verifies override removal and preserved priority history. Chrome enters a justified override, and the database verifies its audited update. |
| Lifecycle, reason and resolution validation, history and stale writes | Rust `enforces_all_49_documented_status_pairs` covers every ordered pair, including same-state edits, and verifies rejected transitions leave data unchanged. `ticket_workflows` checks missing reasons and notes and parallel writers. Chrome exercises resolve, reopen, additional work, resolve again, cancellation and the stale conflict recovery interface. |
| Search, filters, sorting, stable pagination, and empty results | Rust `searches_literal_fields_and_pages_with_stable_tie_breaking` covers reference, title, description, requester, department, category, asset and literal wildcard input, all filters, four sorts and page boundaries. UI tests empty results and changing a draft search while paging. Chrome searches for the resolved ticket and excludes the cancelled one. |
| File persistence, integrity, access policy and limits | Rust `ticket_workflows` checks exactly 25 MiB and one byte over. `enforces_staff_policy_and_attachment_scope_without_assignee_restrictions` covers binary persistence, re-fetch, upload rejection, anonymous and pending MFA denial, session revocation, forced download and rejecting attachment IDs from a different ticket. IT operators and administrators may access IT tickets regardless of assignment. Chrome downloads and compares bytes. |
| Authentication, authorization, audit, and injection resistance | A DB-free router test checks authentication and origin rejection for every ticket route. Restricted-role PostgreSQL tests cover operator versus administrator capabilities, immutable history, literal filter input, and forged actor fields. Vue checks HTML-looking work text is rendered as text and hides admin account creation for operators. Browser tests anonymous denial, then genuine administrator MFA. Live database assertions compare the ordered activity and audit events with their expected actors. |
| Frontend states and controls | The Vue browser suite covers loading, retry, empty, validation, successful work and upload, stale conflict, and admin-versus-operator controls. The live Chrome workflow checks keyboard skip and visible focus, and overflow on list, detail and quick forms at 375, 768 and 1440 px in both themes. |

## Files

| File | Purpose |
|---|---|
| `src/tickets/tests.rs` | Existing ticket workflow assertions with the test-environment connection switched to disposable PostgreSQL |
| `src/auth/tests.rs` | Existing auth assertions and shared test database connection selector |
| `src/tickets/regression_tests.rs` | Focused Rust regression cases and disposable schema fixture |
| `src/tickets/browser_tests.rs` | Live Axum wrapper and database-side audit, history and outcome checks |
| `web/tests/tickets.ui.test.mjs` | Vue forms, states and regression checks using controlled responses |
| `web/tests/tickets.browser.test.mjs` | Live MFA and ticket browser scenarios |
| `web/tests/ticket-browser-support.mjs` | Shared Vite, Chrome and interaction helpers |
| `web/tests/browser-tools/package*.json` | Locked test-only browser and TOTP tools |
| `tests/tickets/compose.yaml`, `tests/tickets/run.mjs` | Disposable database configuration and suite runner |
| `web/tests/probes.test.mjs`, `web/tests/live.mjs` | Existing probe assertions. The live script accepts the disposable loopback API URL from the browser wrapper. |

## Coverage measurement

`--coverage` reports Node line, branch and function coverage for the existing probes and Chromium executed JavaScript ranges for the transformed ticket modules in the Vue UI suite. The latter measures executed UTF-16 code units in the transformed scripts. It does not represent TypeScript source branch coverage. [Playwright coverage documentation](https://playwright.dev/docs/api/class-coverage)

Rust source-coverage instrumentation was attempted on the verified Windows GNU toolchain. It failed with E0463 because the toolchain lacks `profiler_builtins`. The test pass counts and requirement matrix provide the Rust evidence for this run.

## Verification results, 2026-12-14

| Suite | Passed | Failed | Skipped |
|---|---:|---:|---:|
| Rust unit and PostgreSQL integration | 11 | 0 | 0 |
| Existing mocked Node probes | 2 | 0 | 0 |
| Vue UI in Chrome | 7 | 0 | 0 |
| Live Chrome scenarios and live HTTP probes | 4 | 0 | 0 |
| **Total leaf tests** | **24** | **0** | **0** |

The Rust wrapper for the live browser suite also passed its database assertions and is counted once as the harness for the four live leaf tests. Formatting, strict Clippy, Rust build, frontend lint, type checking, and the Vite build passed. Cleanup removed the disposable database container, network and volume. The Foundation B milestone was preserved.

Chromium executed 141,441 of 152,222 measured code units across the transformed ticket JavaScript modules (92.9%). Node reported 100% line, branch and function coverage for the existing `probes.ts` tests. The complete runner exited successfully.

## Fixed regressions

The two focused tests reproduced both failures before the fix and passed afterward with their assertions unchanged.

| Severity | Root cause and reproduction | Fix |
|---|---|---|
| Medium | **Stale assignee options.** Open Tickets, provision an IT account under **Account security**, then open **New standard ticket**. The view previously reused options cached before provisioning. | Successful provisioning signals the ticket view to refresh eligible assignees from the API. The refresh preserves open forms. |
| Low | **Paging used draft filters.** Apply a search with multiple pages, change the search box, then choose **Next** without applying the change. Pagination previously read the same object bound to the filter fields. | Applying or clearing filters saves a separate snapshot. Page requests use that snapshot. |

## Remaining gaps and acceptance

- Browser coverage uses desktop Chrome with viewport and color-scheme emulation. Firefox, Safari, screen readers, and physical mobile devices were outside this run.
- Completion evidence validates the stored ticket and activity data. The reporting interface and final period and eligibility rules are outside this slice.
- Production HTTPS, attachment retention and malware screening, storage policy and load limits are acknowledged deployment work. They were outside these regression assertions.

Ticket Management was accepted for development based on the passing regression suite. Production deployment remains pending.
