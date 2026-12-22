# Project status

## Direction C visual and technical acceptance

Applied the approved Direction C shell and shared light and dark theme across all 16 modules and the account interfaces. Operational queues use the shared controls and semantic state styles. Tickets offer a read-only split inspector and a full editable record. Dashboard and Reports chart existing data with readable alternatives. Projects and maintenance show scoped progress, and the Risk assessment shows the accepted likelihood-impact classifications. The frontend uses native dialog and chart primitives and adds no runtime dependency.

Isolated Chrome covered all module routes in both themes, responsive reflow, ticket preview and focus return, synthetic MFA and recovery, account administration and PDF, DOCX, XLSX and CSV downloads. The data model and API contracts remain on the accepted baseline. Inter is bundled under the SIL Open Font License 1.1. The package manifests and lockfiles are unchanged.

Formatting, lint, type checking, the frontend production build, seven frontend unit tests, fourteen mocked browser scenarios and ten live checks passed. The original Rust browser wrapper passed with the existing Windows GNU toolchain and a disposable PostgreSQL database. It verified persisted lifecycle history, audit attribution and distinct contribution counts. Direction C is visually and technically accepted and approved for publication. Production deployment remains deferred.

## Unified UI/UX direction, 2026-12-22

Prepared Direction C in the isolated design prototype. It combines persistent navigation and a compact service queue with analytical dashboards and full-page records. The navigation includes all 16 modules. The prototype demonstrates Dashboard, My Workspace, Tickets queue and split inspector, full-page ticket detail, Projects, and Reports & Analytics in both themes.

The prototype was approved as the implementation baseline. Deployment remains deferred.

## UI/UX visual direction comparison, 2026-12-22

The research-driven pilots were declined for visual rollout. Two isolated synthetic-data prototypes are available for review. Service Desk uses persistent navigation and a wide-screen ticket inspector alongside the queue. Operations Brief uses horizontal navigation, an analysis-led overview and full-page records. Both demonstrate Dashboard, Tickets queue and detail in light and dark themes. Browser checks covered desktop, tablet and mobile layouts and representative prototype interactions.

The application and dependency manifests were unchanged for this comparison. Selection of a visual direction and validation of component and chart adoption precede application implementation. Deployment remains deferred.

## Research-driven UI/UX pilots, 2026-12-22

Prepared a new visual direction for the application shell, Dashboard, My Workspace, Tickets queue and detail, Projects, and Reports & Analytics. The pilots distinguish team triage, personal priorities, project progress and historical analysis. Visualizations use existing ticket counts, project task completion and report series. Reports retain the data table and accepted export workflow.

Frontend formatting, lint, type checking, production build, seven unit tests and seven Ticket browser regressions passed. Targeted checks in isolated Chrome covered desktop, tablet and mobile in both themes, keyboard navigation and focus, filter restoration, project progress, chart data alternatives and CSV download. The pilots await visual approval. The remaining modules and authentication interfaces will be redesigned after that decision. TrueNAS SCALE deployment remains deferred.

## UI/UX Phase 1 visual revision, 2026-12-22

Revised the application shell and the Tickets queue, ticket detail and Reports pilots after visual review. The shell has a distinct ITOMS mark, grouped navigation and workspace context. Tickets has a compact filter toolbar, a column-based queue, and a detail layout that places activity beside record properties. Reports separates configuration from the applied report and exports. Application behavior and backend contracts remain on the accepted baseline.

Focused Chrome verification covered light and dark themes at desktop, tablet and mobile sizes, keyboard navigation, filter apply and clear, ticket activity, report drilldown restoration, report table scrolling and CSV download. Frontend checks and seven Ticket browser regressions passed. The revised pilots await visual approval before further rollout.

## UI/UX overhaul Phase 1, 2026-12-22

Implemented the shared semantic light and dark theme, self-hosted Inter, the persistent collapsible navigation and keyboard-operable mobile drawer, and the Tickets and Reports pilots. Reused native controls, status badges, a shared page header and pager, and a keyboard-scrollable semantic report table. Application contracts, migrations and backend behavior remain on the accepted baseline.

Frontend formatting, lint, type checking, production build, seven frontend unit tests and seven Ticket browser regressions passed. Isolated live Chrome checks covered 375, 768 and 1440 px in both themes, drawer focus, sidebar persistence, Ticket filtering and creation, report drilldown and filter restoration, CSV download, and sign-out. Phase 1 awaits visual approval before rollout to the remaining modules.

## UI/UX overhaul preparation, 2026-12-21

Reviewed the accepted frontend's design tokens, navigation, shared components, workflow layouts, theming, responsive patterns and accessibility. Proposed a semantic theme and a staged redesign of shared controls and layouts. The frontend is unchanged. Implementation awaits approval of the visual direction and must preserve accepted application behavior and contracts.

## Restricted internal evaluation preparation, 2026-12-21

The evaluation scope now uses a fresh database and two authorized clients. Backup integration, automated schedules, retention, alerts, off-host restoration, host restart and recovery verification, and RPO/RTO measurements are deferred to operational readiness. The accepted backup and portable Compose tooling remains available. Routine operational data is outside the evaluation scope.

Created the approved, empty proxy bridge after a local overlap check. The patched Caddy 2.11.9 candidate matched 132 existing module IDs, validated the combined configuration offline and preserved the existing Vaultwarden listener configuration. Trivy reduced the proxy scan from 24 high findings to one high finding, with zero critical findings or secret matches. The remaining finding is in legacy JOSE parsing, with no untrusted JWK input configured on the reviewed routes. The existing Vaultwarden HTTPS health endpoint returned 200. The host is behind the current Windows security update, so the evaluation remains on hold. A supported and current host, confirmed maintenance window, restricted network path and both clients' trust and MFA checks remain required. No production database, credentials or ingress were created.

## Infrastructure integration preflight, 2026-12-21

Read-only preflight against accepted packaging `42bd2c15c447fd6db1c618c1589c2511dafda55d` confirmed a historical Docker Desktop listener bind failure on the existing proxy. The proxy is running. The proposed recovery procedure waits for the configured LAN address and Docker, then verifies the existing listener before any targeted restart. The internal route, two-client network scope and trust, approved off-host destination, custody, and deployment and recovery windows remain subject to infrastructure owner approval. No infrastructure was changed.

Refreshed Trivy scans found 50 high and zero critical findings in the accepted app image, 33 high and one critical in PostgreSQL, and 24 high and zero critical in the existing proxy. None reported secret matches. The database critical is in the local `gosu` user-switch path. Review a patched proxy image before enabling the new listener. Confirm Windows security update coverage, both client paths, off-host backup permissions, and representative reboot and restoration before operational handover. Private endpoint and change details are recorded locally.

## Independent production packaging acceptance, 2026-12-18

Production packaging passed independent acceptance against functional baseline `8928b8f39787e7649d0ce07b8a188d72fe25bab9`. Applied seven Debian runtime package upgrades and switched PostgreSQL 17.12 to the Alpine 3.25 official image, including the backup user's UID. Trivy reported zero critical, 48 high and zero secret findings for the app. The database scan reported one critical, 33 high and zero secret findings. The libxml2 critical was cleared. The remaining critical report concerns Go TLS resumption in the `gosu` user-switch helper, which does not serve TLS. See the [production runbook](PRODUCTION.md) for exposure and residual dispositions.

The consolidated regression passed **64 Rust tests and 7 frontend tests, zero failures**. One older Vite-backed Rust browser test was filtered. Rust and frontend formatting, strict Clippy, lint, type checking, OpenAPI validation, Windows GNU build, frontend build and the Linux release image build passed. OSV reported eight records across 261 locked Rust packages, including aliases and inactive dependencies. The npm production audit reported zero vulnerabilities.

Independent disposable checks covered trusted proxy enforcement, same-origin serving, role and secret separation, MFA and origin handling. Targeted isolated HTTPS Chrome passed authentication, reflow and keyboard focus, ticket creation, attachment integrity, CSV download and server-side session revocation. Three distinct maintenance occurrences caught up without duplication. Encrypted backup and verification took 2 seconds. Database restoration took 1 second, and provisioning through restored MFA and integrity checks took 19 seconds. Backup failure and corruption checks passed. Deployment still requires the infrastructure, custody, retention, alerting, reboot and representative recovery gates in the runbook.

## Production packaging implementation, 2026-12-18

Implemented against `8928b8f39787e7649d0ce07b8a188d72fe25bab9`. The 16 accepted functional modules retain their schema through migration `0012`. The production package adds validated runtime configuration, a digest-pinned same-origin Vue/Axum image, trusted proxy enforcement, protected secret files, bounded logging, graceful termination, and isolated Compose services with separate owner, runtime and backup identities. See [the production runbook](PRODUCTION.md).

The affected regression run passed **64 backend tests and 7 frontend tests, zero failures**. The existing live Chrome case was filtered for independent acceptance. Formatting, strict Clippy, lint, type checking, OpenAPI validation, Windows GNU build and Linux release image build passed. The final proxy validation change passed the targeted config test and isolated HTTPS smoke. The final local rehearsal image index is `sha256:46c7a88d34be4f866f610ef876511c703818f9a40ed42395dfc27c219e97d6a2`.

The final pairing with PostgreSQL 17.12 Trixie passed fresh initialization, migration checks, least-privilege grants, same-origin assets and API, invalid configuration and cross-origin rejection, MFA and session revocation, attachment round trip, four report exports and audit checks. The application exited cleanly on stop, recovered on restart and caught up three distinct maintenance occurrences without duplication. Both the app and DB had no host ports. Only the disposable HTTPS proxy used a loopback port.

An encrypted synthetic backup and verified copy to a second local directory took 1 second. A populated restore took 1 second, and the measured sequence through database provisioning, migration and grant verification, six integrity comparisons, restored app readiness and corruption checks took 18 seconds. Migration checksums and the compared account, audit, Ticket, attachment and maintenance records matched. Production backup storage, Windows scheduling and reboot recovery, the 24-hour RPO and two-hour RTO remain unverified.

Trivy found no critical findings or secret matches in the app image and reported 57 high Debian package findings. The pinned DB image reported two critical findings, with exposure notes and the unused upstream test key documented in the runbook. OSV checked 261 locked Rust packages, and the npm production dependency audit reported no vulnerabilities. Independent authenticated browser acceptance, residual image risk disposition, infrastructure authorization for Caddy/DNS/firewall/client trust, production secret custody, approved backup destination and representative recovery rehearsal remain launch gates.

The task used synthetic credentials and disposable resources. Production and existing development databases and TMG infrastructure were left unchanged.

## Reports and Analytics V1

Implemented against `4c3cc2227649cdad8f18b48742f954b200595919`. Reports provide department and individual scopes, six Manila reporting periods, current workload, historical outcomes and contributions, operational trends, source drilldowns and PDF, DOCX, XLSX and CSV exports. The authenticated report and export endpoints use the same statement snapshot calculation. The [report definitions](REPORTING.md) document record and actor deduplication, unavailable historical state, maintenance compliance and export limits.

Migration `0012` adds indexes on existing event history. It passed on fresh and populated disposable PostgreSQL. The export uses Krilla and zip. The PDF glyph coverage check uses skrifa, already in Krilla's dependency tree, and output uses an OFL-licensed Noto Sans CJK JP font.

The non-browser regression passed **61 backend and 7 frontend tests, zero failures**. One existing browser-backed Rust test was filtered. Independent readers parsed all four export formats and verified report summary values, multilingual text and spreadsheet formula protection. Formatting, strict Clippy, frontend lint, type checking, OpenAPI validation and both builds passed.

### Independent acceptance, 2026-12-18

**Passed independent acceptance.** Corrected silent PDF glyph loss and multiline title pagination, report filter and page restoration on drilldown return, and page-level work in the report query. Unsupported glyphs use readable Unicode code points in PDF. DOCX, XLSX and CSV retain the original Unicode.

The final regression passed **63 unique backend and 7 unique frontend tests with zero failures**. The existing `ticket_browser_live` Rust case was filtered. Targeted Chrome DevTools checks covered the Reports workflows and real source ticket drilldown. Formatting, strict Clippy, frontend lint, type checking, OpenAPI validation, both builds and diff hygiene passed. Independent synthetic expectations verified all eight categories and six periods, including a department fixture with nine unique outcomes across 19 historical events, actor attribution, deduplication, current-state separation, stable pagination and export truncation at 500 detail rows with summaries over the full dataset.

Two synthetic staff sessions verified reporting controls, individual and joint work, trend values, linked-record navigation and return, empty results, date rejection focus and keyboard entry. Reports fit at 375, 768 and 1440 px in light and dark. All four actual Chrome downloads parsed independently and agreed on the applied scope, week, filters, one department outcome and five detail rows. Each successful export also produced its format-specific audit event. Independent readers passed the empty, individual and multiline export fixtures.

The private persistent-development backup restored successfully in a disposable database. Migration `0012` was rehearsed and applied through SQLx. All **39 existing relation fingerprints** matched after restoration, rehearsal and application. Migration checksums, all six reporting index definitions, validated constraints and runtime privileges passed. The [manual review app](http://127.0.0.1:5176/#reports) returned HTTP 200 for health and readiness. Existing review settings and environments were preserved.

OSV checked 259 locked registry packages. No advisory matched Krilla or zip. The added RustSec findings are maintenance notices for Krilla's text dependencies, with existing baseline advisories unchanged. Font metadata matches the bundled Noto Sans CJK JP v2.004 OFL license. Browser artifacts, synthetic credentials and the private backup stay outside source control.

### Formal acceptance and V1 functional completion, 2026-12-18

**Reports and Analytics V1 is formally accepted, its phase is complete, and all sixteen ITOMS V1 functional modules are complete.** Independent verification and manual usability review covered all eight report categories and six reporting periods, contributor attribution, department deduplication, historical versus current workload, and the four export formats. The checkpoint against `4c3cc2227649cdad8f18b48742f954b200595919` reused **63 unique backend tests and 7 unique frontend tests with zero failures**. The existing `ticket_browser_live` case was filtered. Targeted authenticated Chrome verification covered Reports and source drilldown at 375, 768 and 1440 px in light and dark.

All four actual downloads were parsed independently. Exports disclose the 500-detail-row limit and retain complete summary totals. Migration `0012` passed verified backup restoration, rehearsal and application, with all 39 existing relation fingerprints matching. All six reporting indexes, migration checksums, constraints and runtime privileges were verified. Dependency security and license review and bundled font licensing were completed.

Functional completion is a development acceptance milestone. **Production readiness is pending.** Outstanding work includes confirming the production host and isolated deployment configuration, internal HTTPS and related DNS, CA and firewall arrangements, runtime secrets and MFA key custody, protected backup storage and production restore verification, attachment storage, retention and malware screening, and production deployment authorization and smoke checks.

Historical workload reconstruction remains unavailable. Unsupported PDF characters appear as explicit Unicode code points. The Krilla text dependencies retain their documented maintenance notices. Browser verification covered Chrome only. Legacy audit events link to source history where available, and the audit stream carries no request identifiers.

## Knowledge and Administration V1

Implemented against `fcbd01c4278ab985a185ae98cc87cf22d9b43ec9`. Knowledge Base supports staff-authored Markdown articles with read-only revision history, restoration, secure attachments and links to operational records. Application Hub provides searchable, ordered shortcuts with audited updates and archive controls. Activity Logs let staff find operational events and reserve security and account administration events for administrators. Settings reuse Foundation B password, authenticator, recovery and provisioning flows and add display names, other-session revocation, account activation controls and browser-local theme preferences.

No application dependency was added. Application Hub uses built-in symbols.

### Independent acceptance, 2026-12-18

**Passed independent acceptance for all four modules.** Corrected acceptance defects in Application Hub URL validation, Activity Log redaction and Settings stale-edit recovery. Shortcut validation rejects ambiguous numeric IPv4 notation and malformed percent escapes. The audit projection checks allowed value types as well as field names. Reloading account administration clears a stale confirmation and returns focus to the section heading.

The final consolidated automated run passed **56 Rust/PostgreSQL and 7 frontend tests, with zero failures**. One pre-existing browser-backed Rust case was filtered in favor of targeted Chrome DevTools acceptance. The counts exclude repeated executions. Formatting, strict Clippy, frontend lint, type checking, OpenAPI validation and both builds passed. Coverage includes private audit row filtering before pagination, nested sensitive-value exclusion, concurrent administrator deactivation, account and session rollback on audit failure, KB revision rollback, attachment scope and published history. Existing password, MFA reset and recovery-code protections passed.

Authenticated Chrome DevTools checks used isolated synthetic administrator and operator accounts. Verified KB preview and safe rendering, publication and archiving, operational record links, stale-save recovery and restoration. Verified shortcut filtering, ordering, archiving and safe link attributes, audit drill-down and restricted filters, and profile edits, session revocation, fresh MFA, stale account recovery and deactivation. Both the deactivated session and a new sign-in were rejected. Keyboard navigation and rejection focus passed. The four main views fit at 375, 768 and 1440 px in light and dark. Dashboard, My Workspace and Calendar loaded, and creating KB and Hub records left workload and accomplishment totals unchanged.

The private persistent-development backup restored into a disposable database. Migration `0011` passed rehearsal and was applied through SQLx. All **34** existing relation fingerprints matched after restore, rehearsal and application, including account and audit relations. SQLx checksums, referential constraints, defaults and runtime privileges passed. The existing [manual review app](http://127.0.0.1:5176/#knowledge) returned HTTP 200 for health and readiness. The persistent development web and API processes were stopped before review and remained stopped.

### Formal acceptance and phase completion, 2026-12-18

**Knowledge and Administration V1 is formally accepted, and the phase is complete.** Independent verification and manual usability review covered Knowledge Base, Application Hub, Activity Logs and Settings. The publication checkpoint against `fcbd01c4278ab985a185ae98cc87cf22d9b43ec9` reused **56 unique backend tests and 7 unique frontend tests with zero failures**. One existing browser-backed Rust case was filtered for targeted authenticated Chrome DevTools verification at 375, 768 and 1440 px in light and dark themes.

The accepted build includes the URL validation, audit field validation and Settings recovery corrections. Verification covered authentication, authorization, fresh MFA, session revocation and concurrent administrator protection. Migration `0011` was applied after verified backup restoration and rehearsal, with all 34 existing relation fingerprints matching.

Legacy audit events link to source history when detailed reasons or before-and-after values were captured there. The audit stream carries no request identifiers. The private backup, local evidence and synthetic credentials stay outside source control.

## Preventive Maintenance V1

Implemented against Infrastructure Governance baseline `579c17f4bf8b3502eaf2d4be4799b29b307413b4`. Maintenance templates and PM schedules produce versioned, independently assigned top-level Tasks. Occurrences retain their original date and template snapshot. Completion uses the ordinary Task endpoint and requires mandatory checklist items and notes. Skip, reschedule and reopen have dedicated reasoned actions. Reopening clears current progress and preserves earlier results and evidence.

The scheduler runs on startup and every 30 seconds, up to 20 occurrences per tick per instance. Atomic inserts and a database uniqueness constraint protect the recurrence cursor. Failures are logged and retried without losing the occurrence. Resuming catches up missed dates, including the pause period. Dashboard and My Workspace provide upcoming and overdue alerts through their existing sections. Calendar includes projected and generated dates without a duplicate Task marker. A separate notification inbox is outside this implementation.

Verification passed **52 tests, 0 failed** across 47 Rust/PostgreSQL and five frontend unit tests. Formatting, strict Clippy, lint, type checking, both builds, OpenAPI validation and `git diff --check` passed. Migration `0010` was exercised on populated disposable data. Existing environments were preserved. The package remains uncommitted and awaits consolidated independent acceptance, including live Chrome verification.

### Independent acceptance, 2026-12-17

**Passed independent acceptance and ready for manual review.** Fixed a scheduling defect that let one repeatedly failing occurrence block the rest of the batch. The worker now leaves the failed date pending and reaches other schedules across tick limits. Also added a reload action to execution errors. In live Chrome a stale write preserved the draft, focused the error, then reloaded the current Task and restored heading focus.

The final regression passed **78 cases, 0 failed, 0 skipped** across 49 Rust/PostgreSQL, five frontend unit, 14 mocked Chrome UI and ten live Chrome/HTTP cases. Formatting, strict Clippy, lint, type checking, both builds, OpenAPI and `git diff --check` passed. Tests exercised all recurrence rules, month-end and leap-year anchoring, lead time, startup and periodic generation, restart, multi-batch catch-up, fairness with 20 failed dates, atomic rollback, concurrent workers, stale writes, and preserved occurrence identity after rescheduling. The lead window was also checked on both sides of Manila midnight.

Two authenticated synthetic Chrome sessions verified template creation and versioned edits, snapshot retention, real schedule generation and joint assignments, required checklist enforcement through the ordinary Task API, evidence upload, completion attribution, reopen history, rescheduling and skipping. Verified Dashboard and Workspace alerts, distinct workload and accomplishment counts, Calendar entries without duplicate Task markers, and reverse links to Findings, Risks, Projects and Changes. Schedule and execution forms fit at 375, 768 and 1440 px. Keyboard navigation and error recovery passed.

The private persistent development backup restored to a disposable database on the existing isolated PostgreSQL instance. All 27 existing relation fingerprints matched after restore, rehearsal and application of migration `0010` to persistent development. Migration checksums, validated constraints and runtime grants matched on persistent development and review PostgreSQL. The [manual review app](http://127.0.0.1:5176/#maintenance) returned HTTP 200 for health and readiness with synthetic data. Browser verification covered Chrome.

### Formal development acceptance and phase completion, 2026-12-17

**Preventive Maintenance V1 is formally accepted for development, and the Preventive Maintenance phase is complete.** The publication checkpoint uses baseline `579c17f4bf8b3502eaf2d4be4799b29b307413b4` and reuses **78 passed, 0 failed, 0 skipped**. Independent verification and manual usability review confirmed schedule fairness, stale execution recovery, anchored recurrence, Manila date boundaries, concurrent generation, rollback, startup recovery and multi-batch catch-up. Migration `0010` succeeded after verified backup restoration and rehearsal, with all 27 existing relation fingerprints matching.

Upcoming and overdue alerts use Dashboard and My Workspace. Browser verification covered Chrome. Production deployment and the next development package require separate approval.

## Infrastructure Governance V1 — Findings and Risks

Implemented against accepted Service Management baseline `c18e8c2ccc1a2f58509528c1391dccd0ee12c42e`. Findings and Risks have staff-only lists and details, stable references, assignments, linked records, evidence, versioned edits and transactional history. Finding resolution preserves prior remediation results when reopened. PostgreSQL computes risk scores and classifications, keeps partial residual assessments unscored, and retains assessment and review history.

Dashboard shows unresolved Findings, active Risks, High and Critical current exposure, overdue Finding remediation and upcoming reviews. My Workspace uses personal assignments and includes overdue review obligations. Calendar shows all-day Asia/Manila remediation, treatment and review dates. Related records keep independent assignments and lifecycles.

Verification passed **47 tests, 0 failed** across 41 Rust/PostgreSQL tests, five frontend unit tests and one mocked Chrome regression of the shared Service Management view. Rust and frontend formatting, strict Clippy, lint, type checking, both builds, OpenAPI validation and `git diff --check` passed. Migration `0009` preserved prior records and relationships in a populated disposable database. Existing environments were preserved. Live Chrome verification and migration rehearsal for an existing review database are pending independent acceptance.

### Independent acceptance, 2026-12-17

**Passed independent acceptance and ready for manual review.** Rejected Governance saves moved keyboard focus to the page body. The form now focuses the error, preserves draft inputs, and returns focus to the record heading after a reload. The correction passed mocked and authenticated Chrome checks.

The complete suite passed **72 cases, 0 failed, 0 skipped** across 43 Rust/PostgreSQL, five frontend unit, 14 mocked Chrome UI and ten live Chrome/HTTP cases. Formatting, strict Clippy, lint, type checking, both builds, OpenAPI validation and `git diff --check` passed. Coverage includes all 25 initial and residual rating pairs, classification cutoffs, initial assessment locking, append-only assessment history, partial residual ratings, concurrent writes, audit rollback, maximum escaped multilingual requests, and Manila midnight across Calendar and operational queues.

Two synthetic staff sessions exercised Finding remediation and reopening, Risk assessment, treatment, residual reassessment, review, documented acceptance and closure, reciprocal links, scoped evidence access and stale-edit recovery. Verified distinct Dashboard counts, assignment scope in My Workspace and the three Governance Calendar entry kinds. Both edit forms fit at 375, 768 and 1440 CSS pixels in Chrome, using light and dark themes.

A private persistent development backup restored to a temporary database on the existing isolated PostgreSQL instance. All 25 existing relation fingerprints matched after restoration, rehearsal and application of `0009` to persistent development. SQLx checksums, validated relationship constraints and runtime grants passed on both databases. The [existing review app on port 5176](http://127.0.0.1:5176/) returned HTTP 200 for health and readiness and remained available with synthetic data.

### Formal development acceptance and phase completion, 2026-12-17

**Infrastructure Governance V1 is formally accepted for development, and the Infrastructure Governance phase is complete.** Findings and Risks passed independent verification and manual usability review. The publication checkpoint uses baseline `c18e8c2ccc1a2f58509528c1391dccd0ee12c42e` and reuses **72 passed, 0 failed, 0 skipped**. The keyboard focus defect was corrected, all 25 risk rating combinations were verified, and migration `0009` succeeded after verified backup restoration and rehearsal. All 25 existing relation fingerprints matched.

Browser verification covered Chrome. Production deployment and the next development package require separate approval.

## Service Management V1 — Problem and Change Management, 2026-12-16

Implemented against published Daily Operations baseline `d27793290d0f3cfcfe7e1185a971c0a84b05bfbd`. Problem and Change lists and details support search, assignments, links, evidence, lifecycle and actor-attributed history. Change policy enforces independent prospective or retrospective review, and material revisions invalidate prior approval as applicable. Tickets, Tasks and Projects display reverse links. Dashboard and My Workspace show Service Management work and review queues. Calendar displays scheduled Change windows on the intersecting Manila dates.

Additive migration `0008` was exercised in disposable PostgreSQL. Standard change procedure references are entered and confirmed by staff. An Emergency review stays outstanding if every staff member participated. Existing development and review environments were preserved. Consolidated independent acceptance with the real browser and backend is the next checkpoint.

Implementation verification passed 36 Rust and PostgreSQL tests, five frontend unit tests and 13 synthetic-response Chrome UI tests, with zero failures. The live browser regression was reserved for independent acceptance. Rust formatting, strict Clippy, frontend formatting, lint and type checking, both builds, OpenAPI reference validation and `git diff --check` passed. The package remains uncommitted.

### Independent acceptance, 2026-12-17

**Acceptance withheld.** A live Change completed with no documented validation and only a planning file uploaded in Draft. The completion predicate accepts any attachment on the Change. Require validation evidence recorded during or after implementation, or an explicit validation record. The shared 96 KiB JSON limit also rejected a Change whose Unicode text fields were individually within the documented limits. Align the request limit with the supported field limits and cover both findings with regression tests.

The full runner passed 64 cases with zero failures across 36 Rust/PostgreSQL, five frontend unit, 13 synthetic-response Chrome and ten live Chrome/HTTP cases. The live harness also passed the Ticket audit assertions. Formatting, strict Clippy, lint, type checking and both builds passed. Targeted live API checks verified independent link lifecycles, earlier Problem resolution history, joint assignment counts, peer eligibility, stale approval, three concurrent edit-versus-start races, attachment access and Manila midnight boundaries. Official Chrome DevTools verified two isolated staff sessions, source links, the Dashboard and Workspace queues, the Change window in Calendar Agenda, retrospective review visibility and submission, focus after review, and Problem and Change detail reflow in both themes at 375, 768 and 1440 px.

The [isolated Service Management review application](http://127.0.0.1:5176/) uses synthetic accounts and temporary PostgreSQL storage. Health and readiness returned HTTP 200. Existing environments were preserved. Review artifacts remain ignored under `.ai-local/`. Application corrections and focused re-verification are pending.

### Final independent acceptance, 2026-12-17

**Passed independent acceptance and ready for manual review.** Completion checks the server-recorded upload timestamp against the actual implementation start. Earlier files remain visible but cannot satisfy completion. The form explains the rule. The 872,416-byte JSON limit applies to Problem and Change create and update routes and covers fully escaped Unicode at the documented field limits.

The original live evidence and HTTP 413 reproduction were retained. In the same Chrome review environment, the form rejected completion with a planning attachment, accepted validation evidence uploaded during implementation, and returned focus to the record heading. Requests with whitespace-only validation failed. Documented validation alone completed successfully. The original multilingual request and an 868,627-byte fully escaped request succeeded. An overlong field returned HTTP 400 and an oversized body returned HTTP 413.

The final regression passed **66 cases, 0 failed, 0 skipped** across 38 Rust/PostgreSQL, five frontend unit, 13 synthetic Chrome UI and ten live Chrome/HTTP cases. Ticket audit assertions, Rust and frontend formatting, strict Clippy, lint, type checking, both builds, OpenAPI reference validation and `git diff --check` passed.

The private persistent development backup restored into a temporary database inside the existing isolated review PostgreSQL instance. All 18 pre-existing relation fingerprints matched after restoration, after migration rehearsal, and after SQLx applied `0008` to persistent development. The migration checksums match in both databases and persistent runtime grants passed inspection. The [existing review app](http://127.0.0.1:5176/) returned HTTP 200 for health and readiness. Browser verification used Chrome. The original synthetic reproduction record remains available as local evidence.

### Formal development acceptance and phase completion, 2026-12-17

**Service Management V1 is formally accepted for development, and the Service Management phase is complete.** Problems and Changes passed independent verification and manual usability review. The publication checkpoint uses baseline `d27793290d0f3cfcfe7e1185a971c0a84b05bfbd` and reuses **66 passed, 0 failed, 0 skipped**. Both acceptance defects were corrected and live-verified. Migration `0008` succeeded after verified backup restoration and rehearsal, with all 18 existing relation fingerprints matching.

Standard procedure references rely on staff confirmation. Emergency retrospective reviews remain outstanding when no independent reviewer is eligible. Production deployment and the next development package require separate approval.

## Daily Operations Slice 5 — Dashboard and My Workspace, 2026-12-16

Implemented the approved plan against published `main` commit `e87b40f55676f95c5a58fcd9e697904477efcc47`. Dashboard is the default authenticated landing page and Development overview remains available. Staff-only Dashboard and Workspace reads use the existing schema. Workspace uses the authenticated identity for assignments and contribution history. Department counts deduplicate joint work, separate tasks and subtasks, and show current accomplishments separately from recorded historical actions. The views include Manila deadline queues, quick actions, source links and exact workload drilldowns.

Verification passed 33 Rust and PostgreSQL tests, five frontend unit tests, and 12 automated Chrome UI tests using synthetic API responses. Rust formatting, strict Clippy, both builds, frontend formatting, lint and type checking passed. On a disposable dataset with about 4,000 tasks and 12,000 history rows, the Dashboard and Workspace queries took about 70 ms and 35 ms respectively. No dependency, schema or index changes were added.

### Independent acceptance, 2026-12-16

**Passed independent acceptance and ready for manual usability review.** Live Chrome verified the default landing page, Development overview, two staff workspaces, joint assignment totals, milestone context, actor attribution after reopening and resolving again, and eight-row previews with continuation. Verified source edits and return, existing quick actions and creation, filtered drilldowns, loading, empty, offline and stale states, and both themes at 375, 768 and 1440 CSS pixels.

Corrected keyboard focus on navigation from Dashboard or Workspace to source and filtered module headings. Added regression coverage for focus, real joint assignment and reopening across two signed-in accounts, and exact Manila history-window boundaries. The complete runner passed **60 tests, 0 failed, 0 skipped** across 33 Rust and PostgreSQL, five frontend unit, 12 synthetic-response UI, and ten live browser and HTTP cases. Ticket audit assertions, formatting, strict Clippy, lint, type checking and both builds passed. The synthetic queries took about 66 ms for Dashboard and 34 ms for Workspace. Browser verification covered Chrome. Existing account and source-form identifier warnings remain outside the new views.

The [isolated Slice 5 review application](http://127.0.0.1:5175/) remains available with synthetic data in temporary PostgreSQL storage. Health and readiness returned 200. The existing development and Calendar review environments were preserved. Publication-candidate checks excluded reviewer credentials, browser artifacts and database contents. No migrations or dependency changes were required.

### Formal development acceptance and phase completion, 2026-12-16

**Daily Operations Slice 5 — Dashboard and My Workspace is formally accepted for development** following successful independent verification and satisfactory manual usability review. The publication checkpoint uses baseline `e87b40f55676f95c5a58fcd9e697904477efcc47` and the existing result of **60 passed, 0 failed, 0 skipped**. Browser verification covered Chrome. Existing account and source-form identifier warnings remain outside the new views.

**The Daily Operations development phase is complete.** All five slices are accepted, covering Standalone Tasks, Subtasks and Dependencies, Projects and Milestones, Calendar, and Dashboard and My Workspace. Production deployment and the next development phase require separate approval.

## Daily Operations Slice 4 — Calendar, 2026-12-16

Implemented the approved Calendar plan on published `main` commit `1f3d81c38b6ea4062a15daf8f9611d4cc25d5b80`. Month, Monday-first Week and 30-day Agenda share staff, status and record-type filters, with date-only Asia/Manila handling. Entries distinguish starts, deadlines and terminal states, link to the source details, and keep dense dates compact. The read-only staff API uses the existing schema and a single statement per page. Subtasks show inherited membership, and milestones use their project's assignments for filtering. No migrations or dependencies were added.

Verification passed 30 Rust and PostgreSQL tests, five frontend unit tests, and ten headless Chrome UI tests with synthetic responses (three Calendar and seven Ticket). Rust formatting, strict Clippy, both builds, frontend formatting, lint and type checking passed. The isolated PostgreSQL resources were removed. A synthetic 42-day query over 4,000 tasks took about 6–7 ms with and without the assignee filter. No date index was added.

### Independent acceptance, 2026-12-16

**Passed independent acceptance and ready for manual usability review.** Chrome DevTools verified all three views, period navigation, shared filters, 258 entries on one date, source-date edits, terminal and empty states, and offline recovery. All three views fit at 375, 768 and 1440 CSS pixels in both themes. Corrected two focus losses. Returning from a source record now focuses the Calendar heading, and retry keeps focus on the results status. Added automated coverage for both and a live Calendar source-edit workflow. Existing account form identifier warnings remain outside Calendar. Browser verification used Chrome.

Final results were **54 passed, 0 failed, 0 skipped** across 30 Rust and PostgreSQL cases, five frontend unit cases, ten UI cases with synthetic responses, and nine live browser and HTTP cases. The live rerun passed after the new test limited its date assertion to Task Details. Ticket audit assertions, formatting, strict Clippy, lint, type checking and both builds passed. The 42-day query ran in about 6–7 ms on 4,000 synthetic tasks. The authenticated API returned 200 with `no-store`, anonymous access returned 401, and invalid ranges and write attempts returned 400 and 405 respectively.

The [isolated Calendar review application](http://127.0.0.1:5174/#calendar) remained available with synthetic data. Health and readiness returned 200. The prior development application and database stayed in place, and the disposable regression resources were removed.

### Formal development acceptance, 2026-12-16

**Daily Operations Slice 4 — Calendar is formally accepted for development** following successful independent verification and satisfactory manual usability review. The publication checkpoint is based on `1f3d81c38b6ea4062a15daf8f9611d4cc25d5b80` and reuses the accepted results of **54 passed, 0 failed, 0 skipped**. Browser verification covered Chrome, and existing account form identifier warnings remain outside Calendar. Production deployment and Slice 5 require separate approval.

## Daily Operations Slice 3 — Projects and Milestones, 2026-12-15

Implemented the approved slice on the published Slice 2 baseline `eaa4759d53f14926e9c79d73feb13badb8871024`. Projects have stable references, assignments, dates and a manual lifecycle. Milestones have their own deadlines, lifecycle and activity. Active top-level tasks can join, move or leave a project and optional milestone. Subtasks inherit membership. Project and milestone progress counts non-cancelled top-level work, and empty scopes show No eligible tasks.

Migration `0007` leaves existing tasks unassociated. Task, Project and Milestone mutations share the transaction lock. Membership and lifecycle validation, version updates, history and audit commit together. Project screens link to the shared Task List and Kanban filters. Task dependencies and prior completion attribution are preserved.

The full isolated runner passed **44 leaf tests, 0 failed, 0 skipped** (27 Rust and PostgreSQL, two frontend probes, seven Ticket UI and eight live Chrome and HTTP tests). The live Ticket audit assertions also passed. Rust formatting, strict Clippy, frontend formatting, lint, type checking and both builds passed. The automated regression identified and then verified the fix for membership selector labels.

During implementation, migration `0007` was exercised in disposable databases. The test resources were removed.

### Independent acceptance review, 2026-12-15

**Ready for manual usability review.** Chrome DevTools reproduced horizontal overflow from a long project breadcrumb in milestone details and stale results after a failed project search. The breadcrumb now wraps and a failed search hides the previous results. Both corrections passed live rechecks and automated browser assertions.

Authenticated synthetic workflows covered project and milestone lifecycle and reopening, task membership and inheritance, List and Kanban parity, progress and overdue indicators, keyboard focus, and loading, empty, failed-search and stale-edit recovery. Project and milestone screens and both task views fit at 375, 768 and 1440 CSS pixels in light and dark themes. The console recorded the expected anonymous 401 and stale-edit 409, plus existing field identifier warnings.

The final isolated runner passed **44 leaf tests, 0 failed, 0 skipped**, including the populated Slice 2 upgrade and live Ticket audit assertions. Rust formatting, strict Clippy, frontend formatting, lint, type checking and both builds passed. The development runtime role can append activity and cannot modify it, delete audit or projects, or reparent milestones.

A private backup outside the checkout restored successfully in a network-isolated container. Fingerprints of 14 existing relations matched after restore, after the migration rehearsal and after applying `0007` to the isolated development database, before synthetic review activity. Health and readiness returned HTTP 200. The [development application](http://127.0.0.1:5173/#projects) remained available for manual review.

### Formal development acceptance, 2026-12-15

Manual usability feedback was satisfactory. **Daily Operations Slice 3 — Projects and Milestones is formally accepted for development.** The publication checkpoint uses the final independent verification record of **44 passed, 0 failed, 0 skipped**. Browser verification covered Chrome, and existing form-field identifier warnings remain open. Production deployment and Slice 4 require separate approval.

## Development browser smoke, 2026-12-15

The isolated sign-in page passed live browser checks for control interaction, keyboard focus, accessibility tree inspection, and layout at 375, 768 and 1440 CSS pixels. Both API probes returned 200. Existing probe tests and live probe tests each passed 2/2.

The smoke reproduced a missing favicon, two sign-in fields without an `id` or `name`, and a missing main landmark. The corrective review below records the fixes. Authenticated flows were outside this smoke.

## Daily Operations Slice 1 — Standalone Tasks, 2026-12-15

Implemented standalone task creation, editing, actor-attributed history, unassigned or individual and joint assignment, independent manual priorities, all-day Asia/Manila deadlines, and derived overdue state. The backend enforces explicit transitions, requires a reason for cancellation, and preserves completion history on reopen. Cancelled tasks remain readable. List and Kanban share the same filtered records and a distinct count of Done tasks. No individual performance credit is inferred from assignment.

Migration `0005_tasks.sql` adds task, assignment and history tables with restricted runtime grants and transactional audit. The protected task API retains the existing admin and operator permissions, session actor and browser-origin checks. Version checks protect concurrent edits. No dependencies were added.

The full isolated regression suite passed **31 tests, 0 failed, 0 skipped**, including a Ticket-schema upgrade and live Chrome verification of tasks and tickets. Format, strict Clippy, lint, type checking and both builds passed. Used a separate build target after the running development executable blocked the default target. No production or existing development data was migrated during verification.

The [task guide](TASK_TESTING.md) documents the transition matrix, API and implementation-stage verification.

### Independent development acceptance review, 2026-12-15

**Not Ready.** At 375 CSS px, opening a task history snapshot containing a valid 4,000-character unbroken description causes horizontal overflow in both themes. List, Kanban and the create form fit at 375, 768 and 1440 px. Task saves lose focus when the form is removed. Chrome also flags task fields without an `id` or `name`. The three known sign-in defects were reproduced separately and their local tests were preserved.

The final isolated runner executed 33 leaf tests with **32 passed, 1 failed and 0 skipped**. The failure is the new expanded-history reflow regression. The independent baseline passed 31/31, including the live Ticket audit assertions. The final run passed the full Task HTTP transition matrix, completion history and attribution, audit rollback, Manila midnight, filters and pagination, the Ticket-schema upgrade, and the existing Ticket cases. Formatting, strict Clippy, frontend lint and type checking, and both builds passed. The final browser wrapper exited before its follow-up Ticket database assertions because of the reflow failure. Authenticated Chrome DevTools checks used synthetic fixtures against the disposable backend. The test environments were removed.

The review called for correcting task history reflow and the keyboard and form-field findings, then rerunning acceptance.

A clean, locked offline Windows GNU build passed in an ignored alternate target directory after the sandbox denied `dlltool`. The reviewed changes and local checkpoint snapshots contained no identified credentials, operational data or tracked AI artifacts. Existing services were outside the test environment.

### Slice 1 UI corrections, 2026-12-15

Task history wraps long snapshot values and preserves their full text. Successful task creation and editing focus the task heading. Task form controls, including each assignee checkbox, have stable identifiers. The application serves a favicon, and the sign-in page has a main landmark and stable username and password identifiers.

The original history regression passed with its assertion intact. Added checks cover focus after both saves, stable task form identifiers, and full history values. Chrome DevTools verified keyboard create and edit, accessible form labels, the sign-in landmark and favicon, and expanded history at 375, 768 and 1440 px in both themes against the isolated application. The three original local sign-in assertions passed unchanged.

The complete Task and Ticket runner passed **33 leaf tests, 0 failed, 0 skipped**. The live Ticket wrapper completed its PostgreSQL activity, audit, and outcome assertions. Rust formatting, strict Clippy, frontend formatting, lint and type checking, and both builds passed. The disposable database and browser fixtures were removed. Chrome still reports field identifier warnings outside the corrected forms.

### Manual usability environment, 2026-12-15

The existing isolated PostgreSQL volume received the additive Task migration. Account, Ticket, and Ticket history counts matched before and after migration. The loopback frontend, API health, and database readiness returned HTTP 200, and Chrome showed the sign-in page at the Tasks link. The protected Task endpoint required sign-in. The environment is running for manual review with existing development accounts and MFA. Use synthetic task data only. No sample tasks were inserted, and the full regression suite was not rerun.

A synthetic operator was provisioned for manual review with an audit entry. Sign-in reached MFA enrollment. Review credentials stayed local.

Manual usability feedback was positive, with no defects reported. The review clarified that Standalone Tasks use a single **New task** form. The Quick and Standard forms belong to Ticket Management.

### Development acceptance, 2026-12-15

**Standalone Task Management (Daily Operations Slice 1) is accepted for development.** The independent review findings within scope were corrected, the full regression run passed, and manual usability review reported no defects. Browser verification covered Chrome. The existing development environment remains available. Production deployment and Slice 2 require separate approval.

### Daily Operations Slice 2 — Subtasks and Dependencies, 2026-12-15

Implemented one-level subtasks, derived parent progress, manual parent completion, and finish-to-start prerequisites with a derived blocked indicator. Task Details, List and Kanban show relationship state. Shared filters cover task type and blocked state. The completion counter counts matching Done top-level tasks and subtask completion attribution stays in Task history.

Migration `0006` preserves existing records. Task writes acquire a transaction-scoped lock before task row locks and commit relationship changes, activity and audit together. The backend checks cycles across both dependency and hierarchy edges. The frontend keeps Slice 1 controls available with the older development API.

The complete Task and Ticket runner passed **38 leaf tests, 0 failed, 0 skipped**, including the populated Slice 1 upgrade and live Ticket database audit assertions. Rust formatting, strict Clippy, frontend formatting, lint and type checking, and both builds passed. Official Chrome DevTools verified relationship actions, blocker links, keyboard focus, and shared List/Kanban results at 375, 768 and 1440 px in both themes. Existing field identifier warnings outside the Task views remain open. Verification used disposable data and Chrome. Migration `0006` was applied only to verification databases. Slice 2 awaits independent acceptance review.

### Slice 2 independent acceptance and manual review environment

**Ready for development acceptance.** The independent browser regression reproduced lost keyboard focus on prerequisite pagination, stale candidates after a failed search, and task editing remaining available during a prerequisite write. The corrections focus the new results, clear candidates when a new search begins, and prevent overlapping task edits. Added API assertions for cancelled prerequisites remaining blocked and for a prerequisite write racing with task start.

The final complete runner passed **38 leaf tests, 0 failed, 0 skipped**, including live Ticket audit assertions. Rust formatting, strict Clippy, frontend formatting, lint, type checking and both builds passed. Chrome DevTools verified authenticated relationship workflows, keyboard focus and named blockers, and matching List and Kanban results and layout at 375, 768 and 1440 px in both themes. Browser verification used Chrome. Existing field identifier warnings outside Tasks remain open.

Restored the pre-migration backup into a network-isolated container and verified matching record fingerprints before applying migration `0006` to the existing isolated development database. Account, Task, Ticket, history, attachment and audit records matched after migration. The private backup is outside the checkout. The isolated development environment remains available.

### Slice 2 development acceptance, 2026-12-15

Manual usability feedback was satisfactory. **Daily Operations Slice 2 — Subtasks and Dependencies is formally accepted for development.** The acceptance is based on the completed independent verification and manual usability review. The publication checkpoint uses the final verification record of **38 passed, 0 failed, 0 skipped**.

Browser verification covered Chrome. Existing field identifier warnings outside Tasks remain open. Slice 3 and production deployment require separate approval.

## Public repository publication policy

Agent-only instructions, skills and kickoff prompts are now local-only. The ignore rules cover nested agent artifacts, and the publication policy requires reviewing staged files and complete outgoing commit snapshots. Application code, requirements, architecture, installation guides and tests continue to be version-controlled. Company data remains separate from source.

The retained Foundation A, Foundation B and Ticket Management snapshots exclude the former agent-only files. Existing copies in clones, forks or caches may outlive a Git history rewrite.

## Ticket regression verification, 2026-12-14

Added a disposable PostgreSQL runner, focused Rust regressions, controlled Vue UI checks, and a live Chrome journey with genuine MFA, audit verification and completion evidence. After the two fixes, all 24 leaf tests passed with zero failures and zero skips. Formatting, Clippy, lint, type checking and builds passed. Chrome passed the live lifecycle, download integrity, keyboard navigation and light/dark reflow at 375, 768 and 1440 px. Transformed ticket JavaScript coverage was 92.9% of measured code units. The installed Rust GNU toolchain lacks the coverage profiler runtime.

Successful account provisioning now refreshes eligible assignees during the session. Pagination uses the last applied filter snapshot. Both focused tests reproduced the original failures and then passed with their assertions unchanged. The runner removed the isolated test data and volume. The Foundation B milestone was preserved.

Ticket Management is accepted for development. Production deployment remains pending. Public-source preparation generalized internal references and preserved the Foundation A, Foundation B and Ticket Management milestones. Source and operational data must remain separate for every module. See [test commands, coverage matrix and reproduction steps](TICKET_TESTING.md).

At Ticket Management acceptance, Daily Operations was the next roadmap milestone.

## Ticket Management, 2026-12-14

Implemented shared quick and standard tickets, unique `IT-000001` references, classification, requester and department, a fixed category list, up to two assignees, priority calculation and audited overrides, lifecycle validation, optional manual asset references, comments and work updates, activity history, and authenticated attachments. The Vue shell provides responsive list, search, filter, sort, pagination, creation and detail views. Quick tickets start Resolved with P4 by default and can be expanded and reopened on the same record.

Backend authorization reuses verified IT accounts and the origin check. Core edits use optimistic versions and transactional history and audit. Work updates and resolution events preserve actor attribution independently of assignments. The test verifies that two contributing actors still produce one eligible ticket outcome and that a cancelled ticket produces none. No reporting endpoints were added.

- Rust format, strict Clippy, locked build and all 4 tests passed. PostgreSQL coverage included invalid inputs, the restricted runtime role, priority, lifecycle, search and pagination, parallel edit conflicts, contributions, audit, protected downloads, and the 25 MiB attachment boundary.
- Frontend format, lint, type checking, production build and both Node tests passed. Live Chrome using actual signed-in test accounts verified quick creation and reopening, standard pending and resolution, joint assignment, priority override, conflict recovery, work and comments, file upload and byte-for-byte download, search and empty states. Keyboard focus and navigation passed. Light and dark layouts passed overflow checks at 375, 768 and 1440 px.

Categories are fixed for this slice. Binary attachments live in PostgreSQL for transactional persistence, with a provisional allowlist and content checks. Retention, scanning and production storage policy remain open.

Daily Operations follows Ticket Management in the roadmap.

## Foundation B completion review, 2026-12-14

- Confirmed that the API used the development database owner, expired-session cleanup ran under an account lock and the login throttle distinguished existing names from unknown ones. The API now connects only as the restricted runtime role. Migration and bootstrap commands retain owner credentials. Cleanup acquires expired rows in bounded batches outside account transactions. Login applies the same attempt policy to existing and unknown names.
- Added audited authenticator reset using a password challenge, an existing TOTP or recovery code, and proof of possession of the replacement authenticator. Successful reset rotates recovery codes and revokes other sessions. Recovery-code regeneration requires the account password and a fresh TOTP, and invalidates all old codes in the same transaction. Ordinary sign-in preserves the final recovery code for reset. Administrators cannot disable, delete, or change roles of existing accounts through the API. The runtime role also cannot delete accounts, update their roles, modify audit rows or run migrations.
- Rust formatting, strict Clippy, locked build and all 3 tests passed. PostgreSQL integration ran application routes under the restricted role and covered concurrent reset, regeneration and recovery-code use, final-code preservation, prior-session revocation, origin checks, uniform throttling and denied database operations. Frontend formatting, lint, type checking, build and both Node tests passed.
- Interactive bootstrap succeeded. Live Chrome at 375 and 1440 CSS pixels exercised enrollment, TOTP and recovery sign-in, code replacement, reset, revocation, anonymous and operator denial, and equal administrator provisioning. The follow-up final-code browser test confirmed that ordinary redemption was refused, abandoning a reset preserved the code, and a verified reset restored ten codes. PostgreSQL confirmed all three migrations and the API connection as `itoms_runtime` without superuser, database creation or role creation rights.

The development login limits are shared within the instance, so sustained traffic can still delay another login for a minute. Account recovery requires a password and a surviving authenticator or recovery code. Total credential loss requires a separately approved operational recovery process. Verify HTTPS and operational key custody during deployment.

Foundation B was accepted and checkpointed locally.

## Foundation B authentication, 2026-12-14

Implemented local accounts, one-time interactive administrator bootstrap, equal administrator roles, Argon2id passwords, encrypted TOTP seeds with replay protection, and hashed single-use recovery codes. Password verification issues a five-minute MFA challenge. Successful MFA rotates it into a revocable eight-hour session. Logout revokes the current session and password changes revoke all sessions for the account. Authentication POSTs enforce the configured browser origin. PostgreSQL tracks rate limits and append-only audit events. The Vue shell includes sign-in, MFA, recovery-code display and account security.

- Rust formatting, strict Clippy and locked build passed with the existing GNU setup. Rust tests passed 3/3, including the migration and auth workflow against a fresh synthetic PostgreSQL schema. Verified concurrent bootstrap and recovery-code use, TOTP enrollment and replay rejection, missing and foreign origin rejection, administrator parity, operator denial, logout, password change, throttling and audit protection.
- Frontend formatting, lint, type checking and build passed. Node tests passed 2/2. Headless Chrome passed form workflows at 375 and 1440 CSS pixels using stubbed responses. The PostgreSQL integration suite exercised the real Axum routes separately.
- Foundation B dependencies are locked. Migration and provisioning commands are documented in README.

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
