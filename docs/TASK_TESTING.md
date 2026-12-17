# Standalone Task Management

Access Tasks through the authenticated application navigation. List and Kanban share the filters and records. Both views show the current page of up to 25 tasks, ordered by the most recent update. With Slice 2, the completion count covers matching Done top-level tasks across all pages.

## Lifecycle

Create starts in **Open**. A same-status edit can change task fields without recording a second completion. **Done → Open** reopens the task and preserves the prior completion actor and instant in history. Cancelled tasks are read-only history. To cancel a completed task, first reopen it. There is no task deletion route.

| Current status | May save as |
|---|---|
| Open | Open, In Progress, On Hold, Done, Cancelled |
| In Progress | In Progress, On Hold, Done, Cancelled |
| On Hold | In Progress, On Hold, Done, Cancelled |
| Done | Done, Open |
| Cancelled | None |

Cancellation requires a trimmed reason of 1–1,000 characters. Task priority is manually selected from Low, Medium, High and Urgent. Task creation does not apply the Ticket impact or urgency formula.

An optional deadline is stored as a PostgreSQL `date`. A task is overdue only when its deadline is earlier than the current date in Asia/Manila and its status is Open, In Progress or On Hold. The task stays due today through the end of that local day. Event timestamps represent instants and the UI displays them in Asia/Manila. Assign up to two distinct staff accounts or leave the task unassigned. Recording completion attributes that action to the signed-in staff member. Assignment establishes no individual accomplishment credit.

## Database and API

Migration `0005_tasks.sql` adds tasks, assignments, append-only task activity for the runtime role, and a read view. A mutation, its activity snapshot and its auditable task reference are committed in one transaction. Writes use the existing staff session and browser-origin checks. Updates compare the submitted version after locking the task. The runtime role cannot delete tasks or modify prior history.

- `GET /api/tasks` lists tasks and reports the completion count for the applied text, status, priority, assignee or unassigned, and overdue filters.
- `GET /api/tasks/options` lists eligible staff accounts.
- `POST /api/tasks` creates a task. The session provides the creator.
- `GET /api/tasks/{id}` returns task details, permitted statuses, and actor-attributed history.
- `PUT /api/tasks/{id}` edits fields and transitions status. Stale versions return HTTP 409.

See [OpenAPI](openapi.yaml) for field names and response shapes.

## Subtasks and dependencies

Create a subtask from an active top-level task; its fields and completion attribution are independent. A parent can complete or cancel after all direct children become Done or Cancelled. The parent remains active until explicitly transitioned. Reopen a Done parent before reopening a child. A child of a Cancelled parent cannot reopen. The progress denominator excludes cancelled children, and all-cancelled children show no percentage.

Add one or more prerequisites while a task is Open. Remove links while it is active. Each prerequisite must be Done before a dependent can change to In Progress or Done. If a prerequisite reopens, unfinished dependents show as blocked without changing status. Ordinary edits, holding and cancellation remain available under the lifecycle rules. A cancelled prerequisite stays unsatisfied until removed. A completed dependent keeps its completion unless explicitly reopened.

- `POST /api/tasks` accepts `parent_id` with `parent_version` when creating a subtask.
- `PUT /api/tasks/{id}/prerequisites` accepts the current version and replacement set of prerequisite IDs.
- `GET /api/tasks` accepts `kind=standalone|parent|subtask` and `blocked=true|false`. Detail names unsatisfied prerequisites and explains unavailable transitions.
- Relationship changes have actor-attributed activity and audit history. Existing tasks are kept as top-level records by migration `0006`.

## Requirements-to-test traceability

| Requirement | Evidence |
|---|---|
| Creation, persistence, staff roles, actor identity, CSRF and no normal deletion | `standalone_tasks_authorization_validation_and_rollback` queries persisted results using another staff session, exercises the existing operator role, rejects unsigned and pending-MFA calls, rejects foreign origin and DELETE, and checks the restricted role. Live Chrome signs in with MFA and creates a task. |
| Manual priorities, optional dates, field validation, unassigned and individual assignment | The authorization and validation test covers all four priorities, malformed values, date shapes, no deadline, both assignment modes, duplicate, nonexistent and excessive assignees. `deadline_requires_a_real_calendar_date` covers leap years and invalid calendar dates. |
| Joint assignment and unique team outcomes with no assignment-based credit | `standalone_tasks_lifecycle_stats_and_actor_history` assigns two accounts and checks a count of one, completion by the session actor, preserved attribution during an ordinary edit, count changes on reopen and second completion, and zero count after cancellation. |
| Status transition matrix, cancellation, history and stale edits | The unit test and `standalone_tasks_enforce_every_transition_over_http` check all 25 pairs. The lifecycle integration test covers a competing update with one HTTP 409, cancellation reason validation, completion timestamps, preservation of the original completion snapshot on reopening, and terminal cancellation. |
| Audit integrity and rollback | The validation test uses a disposable database trigger to reject creation of a completion audit event. It checks that the task, assignment and history stay unchanged. It also verifies the runtime role cannot edit activity or delete audit rows. |
| Manila date boundary, overdue rules, filters and pagination | `standalone_tasks_manila_midnight_and_pagination` checks both sides of Manila midnight and excludes Done, Cancelled and missing dates. It verifies pagination boundaries and a count across pages. Lifecycle cases verify that reopening restores overdue status and that cancelled records remain filterable. |
| Upgrade from accepted Ticket Management and Task schemas | `task_and_project_migrations_preserve_existing_tasks_tickets_and_relationships` stages a Ticket, a Slice 1 completion with assignment and audit, then a Slice 2 child, dependency and history. It applies `0007` and verifies those records and the Task API. |
| Shared List and Kanban, forms, history, stale reload, responsive themes and accessibility | The live Chrome task scenario checks both views, stale edit recovery, loading/empty/error and retry states, required fields, stable field identifiers, focus after save, and assignee refresh after provisioning. It checks that full history values remain visible without horizontal overflow at 375, 768 and 1440 px in both themes. |
| Existing Ticket Management behavior | The existing Rust, Vue and live Ticket Management assertions remain active in the same runner. |
| Hierarchy, progress and attribution | `task_hierarchy_enforces_lifecycle_and_derives_progress` covers independent child fields, depth, parent version checks, completion and cancellation gates, reopening restrictions and progress with all children cancelled. |
| Dependency enforcement | `task_dependencies_preserve_status_and_enforce_start_and_finish` covers multiple prerequisites, authorization and origin, invalid links, cancelled and reopened prerequisites, ordinary blocked edits and stale replacements. |
| Concurrent writes, audit rollback and pagination | The relationship transaction tests race opposing links and parent and child mutations, reject combined graph cycles, simulate audit failure, and check top-level completion counts across pages. |
| Authenticated relationship UI | The Chrome scenario creates a child by keyboard, adds and removes a prerequisite, checks the blocked and reopened states and parent progress, and compares List, Kanban and detail layouts at 375, 768 and 1440 px in both themes. |

## Running verification

Run `node tests/tickets/run.mjs all --coverage` with the existing Rust toolchain, Chrome and local Docker installed. The runner runs formatting, strict Clippy, builds, lint, type checking, and all backend and browser tests against synthetic accounts and disposable PostgreSQL. It removes its test volume on exit. Use `node tests/tickets/run.mjs rust` or `node tests/tickets/run.mjs browser` for focused runs. See [test environment setup](TICKET_TESTING.md).

If Windows prevents replacing the executable in the default build directory, choose a separate ignored target for verification. Set `$env:CARGO_TARGET_DIR = Join-Path $PWD 'target/tasks-verification'` in the existing GNU toolchain session before running the suite.

### Slice 1 verification, 2026-12-15

The final full suite passed with **33 passed, 0 failed, 0 skipped**. This counts 18 Rust unit and PostgreSQL integration tests, two frontend probe tests, seven Ticket UI tests, and six live browser and HTTP tests. The live Ticket harness also passed its PostgreSQL audit, activity, and outcome assertions. Rust formatting, strict Clippy, frontend formatting, lint and type checking, and both builds passed. The disposable database container, network and volume were removed.

Browser verification used Chrome, and the Chromium code coverage measurement applies to the Ticket UI modules. The user accepted Slice 1 for development after manual usability review.

### Slice 2 verification, 2026-12-15

The full runner passed **38 leaf tests, 0 failed, 0 skipped** (22 Rust and PostgreSQL, two frontend probes, seven Ticket UI, and seven live Chrome and HTTP). The live Ticket wrapper also completed its database audit assertions. Format, strict Clippy, lint, type checks and builds passed. Official Chrome DevTools confirmed keyboard focus after subtask creation and prerequisite editing, accessible blocker links, and List/Kanban/detail reflow at 375, 768 and 1440 px in both themes. The existing development database stayed on Slice 1. Apply migration `0006` before starting a Slice 2 API in a separately approved environment.

Independent acceptance reproduced three prerequisite UI defects before correction. The same browser assertions now pass for pagination focus, failed-search cleanup, and edit locking during an in-flight write. The final complete suite passed **38 leaf tests, 0 failed, 0 skipped**, including the live Ticket audit assertions. After the run, a verified backup preceded migration `0006` on the isolated manual review database.

## Slice 3 Projects and Milestones

- Open Projects to create a project and add milestones. Create a task from either detail page or use **Change project membership** on an existing active top-level task. Use **View tasks** to open the same filtered results in List and Kanban. The project and optional milestone follow a subtask's parent.
- Complete or cancel member tasks before closing a milestone or project. Close all milestones before closing the project. Reopen completed records from the project down through the milestone, parent task and subtask as applicable. Cancelled records remain closed. Use the activity history to inspect completion actors, cancellation reasons and membership moves.
- The project integration tests exercise staff permissions and origin checks, lifecycle and closure, stale edits, membership moves and inheritance, dependency preservation, progress, Asia/Manila midnight, concurrent closure, and transactional rollback. The migration regression seeds Ticket, Task and Slice 2 relationship history before applying `0007`. The automated browser scenario exercises project and milestone creation, context-aware task creation, filtered List and Kanban, and membership removal.
- Run `node tests/tickets/run.mjs all` in an isolated verification environment. Only synthetic fixtures belong in the disposable database. See [OpenAPI](openapi.yaml) for the request and response shapes.

Independent acceptance added two browser regression assertions. A milestone with a long project breadcrumb must reflow at 375 CSS pixels in both themes. A failed project search must show its error and hide the previous results until a search succeeds.

## Slice 4 Calendar

- `node tests/tickets/run.mjs rust` exercises the Calendar API and existing Ticket, Task and Project regressions against disposable PostgreSQL. Calendar coverage includes the five entry kinds, same-day Project markers, exclusive range ends, Manila midnight, status and assignment filtering, inherited membership, source edits, read isolation, staff sessions, and cursor paging.
- `npm --prefix web test` covers date-only arithmetic, Monday-first weeks, year and leap-day boundaries, and the 30-day Agenda. `node --test web/tests/calendar.ui.test.mjs` checks keyboard date selection, filter retention, delayed responses, dense dates, and focus after source navigation and retry using synthetic API responses. The `ui` and `all` runner modes include these cases.
- The live browser suite checks all five entry types, source links, filters across the views, and Calendar focus and data refresh after a real authenticated date edit. Independent Chrome DevTools checks covered period navigation, dense dates, loading and offline recovery, both themes, keyboard focus and accessible names, and reflow at 375, 768 and 1440 CSS pixels. The fixed-time PostgreSQL and JavaScript tests cover Manila midnight. See the [Calendar API contract](openapi.yaml) for date, filter and cursor behavior.

## Slice 5 Dashboard and My Workspace

- `node tests/tickets/run.mjs rust` exercises staff scope, workload and assignment counts, current accomplishments versus actor history, reopen and repeat completion, cancellation, exact Manila deadline and history boundaries, same-statement visibility, filtered source lists and continuation. Synthetic `EXPLAIN (ANALYZE, BUFFERS)` cases use both department and personal snapshots.
- `node tests/tickets/run.mjs ui` includes two overview workflows with synthetic API responses. They verify the dashboard landing, focus on filtered source headings after keyboard navigation, quick-action routes, Workspace deadline and contribution sections, continuation, and recovery after a failed refresh.
- The live browser suite also covers a joint ticket in two MFA-authenticated workspaces, department counts, and retention of the original resolution action after reopening. Independent Chrome DevTools acceptance exercised source changes and refresh, initial and stale error recovery, keyboard focus, and reflow in both themes at 375, 768 and 1440 CSS pixels.

## Service Management V1

- `node tests/tickets/run.mjs rust` runs the Problem and Change API cases against disposable PostgreSQL alongside existing module regressions. The upgrade case migrates a populated Daily Operations database through `0008` and checks existing records and history.
- Service cases cover required investigation and resolution documentation, reopen history, bidirectional associations, independent source lifecycles, write-origin and staff authorization, stale writes, evidence access, and audit rollback. Change cases cover Standard and Normal policy, concurrent peer decisions, material approval invalidation, revision author and implementer independence, Emergency review and rollback, validation text or evidence, Manila Calendar windows, and operational review queues.
- `node tests/tickets/run.mjs ui` includes a synthetic-response Change review test. It verifies the visible retrospective obligation, the related Problem link, submission with the displayed version, and refresh to the recorded decision.
- Consolidated independent acceptance should exercise both staff accounts against the real backend, including review queues and revised approvals, reverse links, uploads and downloads, the Calendar window, keyboard focus, responsive layouts, and both themes.
- Completion regression covers a planning-only attachment, empty and whitespace-only validation, a validation attachment uploaded during implementation, and documented results without an attachment. Record request-size regression covers maximum-length multilingual and fully escaped JSON, overlong fields and HTTP 413 for oversized bodies.

## Infrastructure Governance V1

- Rust regression verifies all 25 likelihood and impact combinations in both score fields, classification cutoff values, partial and invalid residual assessment, required treatment and closure documentation, acceptance review arrangements, stale versions and concurrent writes. It checks that the runtime role cannot update or delete assessment history or update its audit events.
- The same suite verifies independent linked lifecycles and assignments, actor-attributed history, audit rollback, evidence access, generated references, Manila Calendar entries, Workspace scope, distinct Dashboard totals, and multilingual or oversized requests.
- The populated migration test applies `0009` to a database with existing Service Management assignments, links, evidence and history, and checks that those records remain accessible after the upgrade.
- Fixed-clock SQL checks exercise Manila midnight for the Calendar and operational views. They verify the transition from due today to overdue and which review dates fall inside the Dashboard window or remain outstanding in My Workspace. The request-size regression sends maximum-length escaped Unicode through both Governance create and edit routes. A browser regression verifies that a rejected save focuses the error, preserves draft input and restores heading focus after reloading a stale record.

## Preventive Maintenance V1

- Disposable PostgreSQL regression exercises every recurrence frequency and custom interval unit, month-end clipping and leap years without anchor drift, generation lead times, missed-date catch-up and concurrent generation. An injected audit failure checks that a Task and occurrence roll back together and that retry uses the unchanged cursor.
- The API regression covers template snapshots, pause and resume, Task completion rules through the normal Task endpoint, stale edits, explicit skip/reschedule/reopen, prior completion history, evidence authorization, formal Task actor attribution, independent Risk links, Calendar de-duplication, and Dashboard and Workspace counts.
- The populated upgrade runs migration `0010` with existing Service and Governance records and verifies their relationships and history. Maintenance template JSON tests cover the maximum escaped Unicode request, overlong text and oversized bodies.
- Independent regression starts the real worker loop with a short test interval, verifies startup, periodic generation and restart, and forces 20 schedules to fail audit writes in one tick. The following tick reaches a healthy schedule, and an additional sweep recovers all previously failed dates without duplicate Tasks. Rescheduling is followed by a fresh scheduler pass that verifies the original occurrence identity remains unique.
