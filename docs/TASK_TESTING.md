# Standalone Task Management

This document covers Daily Operations Slice 1. Access Tasks through the authenticated application navigation. Use the same filters and records in List and Kanban. Both views show the current page of up to 25 tasks, ordered by the most recent update. The completion count covers all matching tasks across pages.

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

An optional deadline is stored as a PostgreSQL `date`. A task is overdue only when its deadline is earlier than the current date in Asia/Manila and its status is Open, In Progress or On Hold. The task stays due today through the end of that local day. Event timestamps represent instants and the UI displays them in Asia/Manila. Assign up to two distinct staff accounts or leave the task unassigned. Recording completion attributes that action to the signed-in staff member. Assignment establishes no individual accomplishment credit. The results count includes current Done tasks once per task and excludes reopened and cancelled tasks.

## Database and API

Migration `0005_tasks.sql` adds tasks, assignments, append-only task activity for the runtime role, and a read view. A mutation, its activity snapshot and its auditable task reference are committed in one transaction. Writes use the existing staff session and browser-origin checks. Updates compare the submitted version after locking the task. The runtime role cannot delete tasks or modify prior history.

- `GET /api/tasks` lists tasks and reports the completion count for the applied text, status, priority, assignee or unassigned, and overdue filters.
- `GET /api/tasks/options` lists eligible staff accounts.
- `POST /api/tasks` creates a task. The session provides the creator.
- `GET /api/tasks/{id}` returns task details, permitted statuses, and actor-attributed history.
- `PUT /api/tasks/{id}` edits fields and transitions status. Stale versions return HTTP 409.

See [OpenAPI](openapi.yaml) for field names and response shapes. The slice adds no projects, subtasks, dependencies, scheduling, or cross-module views.

## Requirements-to-test traceability

| Requirement | Evidence |
|---|---|
| Creation, persistence, staff roles, actor identity, CSRF and no normal deletion | `standalone_tasks_authorization_validation_and_rollback` queries persisted results using another staff session, exercises the existing operator role, rejects unsigned and pending-MFA calls, rejects foreign origin and DELETE, and checks the restricted role. Live Chrome signs in with MFA and creates a task. |
| Manual priorities, optional dates, field validation, unassigned and individual assignment | The authorization and validation test covers all four priorities, malformed values, date shapes, no deadline, both assignment modes, duplicate, nonexistent and excessive assignees. `deadline_requires_a_real_calendar_date` covers leap years and invalid calendar dates. |
| Joint assignment and unique team outcomes with no assignment-based credit | `standalone_tasks_lifecycle_stats_and_actor_history` assigns two accounts and checks a count of one, completion by the session actor, preserved attribution during an ordinary edit, count changes on reopen and second completion, and zero count after cancellation. |
| Status transition matrix, cancellation, history and stale edits | The unit test and `standalone_tasks_enforce_every_transition_over_http` check all 25 pairs. The lifecycle integration test covers a competing update with one HTTP 409, cancellation reason validation, completion timestamps, preservation of the original completion snapshot on reopening, and terminal cancellation. |
| Audit integrity and rollback | The validation test uses a disposable database trigger to reject creation of a completion audit event. It checks that the task, assignment and history stay unchanged. It also verifies the runtime role cannot edit activity or delete audit rows. |
| Manila date boundary, overdue rules, filters and pagination | `standalone_tasks_manila_midnight_and_pagination` checks both sides of Manila midnight and excludes Done, Cancelled and missing dates. It verifies pagination boundaries and a count across pages. Lifecycle cases verify that reopening restores overdue status and that cancelled records remain filterable. |
| Upgrade from the accepted Ticket Management schema | `standalone_tasks_upgrade_preserves_an_existing_ticket` applies the original four migrations, creates a ticket, applies the incremental migration and checks the original ticket remains identical and the task API works. |
| Shared List and Kanban, forms, history, stale reload, responsive themes and accessibility | The live Chrome task scenario checks both views, stale edit recovery, loading/empty/error and retry states, required fields, stable field identifiers, focus after save, and assignee refresh after provisioning. It checks that full history values remain visible without horizontal overflow at 375, 768 and 1440 px in both themes. |
| Existing Ticket Management behavior | The existing Rust, Vue and live Ticket Management assertions remain active in the same runner. |

## Running verification

Run `node tests/tickets/run.mjs all --coverage` with the existing Rust toolchain, Chrome and local Docker installed. The runner runs formatting, strict Clippy, builds, lint, type checking, and all backend and browser tests against synthetic accounts and disposable PostgreSQL. It removes its test volume on exit. Use `node tests/tickets/run.mjs rust` or `node tests/tickets/run.mjs browser` for focused runs. See [test environment setup](TICKET_TESTING.md).

If Windows prevents replacing the executable in the default build directory, choose a separate ignored target for verification. Set `$env:CARGO_TARGET_DIR = Join-Path $PWD 'target/tasks-verification'` in the existing GNU toolchain session before running the suite.

### Verification, 2026-12-15

The final full suite passed with **33 passed, 0 failed, 0 skipped**. This counts 18 Rust unit and PostgreSQL integration tests, two frontend probe tests, seven Ticket UI tests, and six live browser and HTTP tests. The live Ticket harness also passed its PostgreSQL audit, activity, and outcome assertions. Rust formatting, strict Clippy, frontend formatting, lint and type checking, and both builds passed. The disposable database container, network and volume were removed.

Browser verification used Chrome, and the Chromium code coverage measurement applies to the Ticket UI modules. The user accepted Slice 1 for development after manual usability review.
