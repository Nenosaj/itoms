# Requirements baseline — condensed
Confirmed scope: comprehensive, phased internal ITOMS for two equal IT operators, both administrators. Employees report through existing group chat; IT manually records concerns initially. Optional chat integration later. Existing applications remain independent; no initial API integrations.

| Module | Required behavior |
|---|---|
| Dashboard | Operational overview from real records |
| My Workspace | Personal and joint assignments, pending work |
| Calendar | Deadlines, changes, maintenance and scheduled activities |
| Tickets | Quick and standard forms on same record; incidents/service requests; individual or joint assignments; comments, attachments, history; quick defaults resolved and can reopen |
| Problems | Investigations, root causes and linked tickets; detailed workflow pending |
| Changes | Standard, normal, emergency; risk-based peer review, implementation/rollback plans, validation evidence, history |
| Tasks | Standalone or project tasks, subtasks, dependencies, deadlines, priorities, list/Kanban |
| Projects | Milestones, progress, assignments, related records |
| Preventive Maintenance | Recurring templates/checklists, generated occurrences, evidence, reminders, skip/reschedule reasons; reconcile downtime without duplicates |
| Findings | Track assessment findings, remediation and verification evidence |
| Risks | Separate linked risks; likelihood × impact 1–5, initial/residual risk, treatment, owners, review dates |
| Knowledge Base | Searchable SOPs, troubleshooting, known issues, revisions and references to authoritative docs |
| Application Hub | Configurable names, descriptions, icons, categories and URLs opening new tabs |
| Reports & Analytics | Individual and department, daily/weekly/monthly/quarterly/annual/custom; contribution tracking and exports |
| Activity Logs | Read-only operational audit and authorized security events, with date, actor, module and action filters |
| Settings | Account security, staff administration, theme preference and safe system information |

Ticket states: Open, In Progress, Pending, Resolved, Closed, Reopened, Cancelled. Quick priority defaults P4; standard uses impact/urgency matrix (high/medium/low rows and columns: P1/P2/P3; P2/P3/P4; P3/P4/P4). Overrides require reason/history. Pending reason and resolution notes required as applicable. Cancelled tickets do not count as resolved.

Assignments may be individual or joint. Attribute actual contributions, not assignment alone. Department totals count each eligible outcome once; do not blindly sum linked module metrics. Exact eligibility and report templates pending.

### Knowledge and Administration V1

- All staff can draft, publish and archive knowledge articles under stable KB references. Search covers the current revision. Restoring an earlier revision preserves the current lifecycle state, operational links and attachments. Article content and external references remain available in immutable revisions.
- The Application Hub groups HTTP(S) shortcuts by category and display order. It accepts private hosts, opens active shortcuts in new tabs, and records versioned changes. Archived shortcuts remain visible in a separate filter. The server never contacts destinations.
- Activity Logs expose operational audit metadata to staff and restrict account administration and security events to administrators. Dates are inclusive Manila dates. Legacy events retain their captured metadata and link to the source workflow for more detail.
- Settings use existing password, authenticator, recovery and provisioning controls. Staff can edit their display name, revoke other sessions and choose a browser-local theme. An administrator must reauthenticate with a password and fresh TOTP before activating or deactivating another account. Deactivation revokes its sessions. Self-deactivation and deactivation of the last active administrator are blocked. System information contains only application identity, timezone and existing health/readiness states.

### Standalone Tasks, Daily Operations Slice 2

- Create one level of subtasks under an active top-level task. Each child keeps its own assignments, priority, all-day deadline, lifecycle, and completion attribution. Creating a child establishes a permanent parent link.
- Parent progress counts Done children out of non-cancelled direct children. Parent completion is manual. Completion and cancellation require all children to be Done or Cancelled. Reopen a Done parent before reopening its child. Children of a Cancelled parent remain closed to reopening.
- Finish-to-start dependencies require all direct prerequisites to be Done before a task can move to In Progress or Done. Active tasks with unsatisfied prerequisites show as blocked and remain editable. Reopening a prerequisite changes blocking without changing dependent statuses. A cancelled prerequisite stays unsatisfied until the link is removed. Self-links and cycles across dependency and hierarchy edges are prohibited.
- List and Kanban use the same records and filters. The completion counter counts matching Done top-level tasks across pages. Subtask completion attribution remains available for future reporting.

### Projects and Milestones, Daily Operations Slice 3

- Projects have a stable reference, title, description, priority, up to two independent IT staff assignees, and optional all-day start and deadline dates. Milestones belong to one project and have a title, description and optional deadline. Project, milestone and task dates are independent.
- Projects start Planned and can move to In Progress or On Hold. In Progress and On Hold allow movement between them. Milestones start Planned and can move to In Progress. Planned and On Hold projects permit task and milestone work.
- Active projects and milestones can complete or cancel manually after all member top-level tasks are Done or Cancelled. Project closure also requires all milestones to be Completed or Cancelled. Cancellation requires a reason. Completed scopes reopen to In Progress in project, milestone, task and subtask order where applicable. Cancelled records are terminal. Record actors and timestamps for completion and preserve prior history.
- Only active top-level tasks can join, move within or between, or leave active project and milestone scopes. Subtasks inherit membership and keep their own assignments. Membership changes preserve Task dependencies and completion attribution. Prerequisites can cross projects.
- Progress counts Done top-level tasks among non-cancelled top-level tasks. Completed tasks belonging to a milestone contribute once to each relevant rollup. Empty and all-cancelled scopes display No eligible tasks and can be completed manually. Overdue indicators use Asia/Manila dates.
- Project listing and details expose status, priority, assignment, deadlines, progress and history as applicable. Task Details, List and Kanban show effective membership. Membership and lifecycle changes commit with actor-attributed activity and audit.

### Calendar, Daily Operations Slice 4

- Calendar shows Task, Subtask, Project and Milestone deadlines and separate Project start markers. It reads the current source records. Date editing stays in source detail screens. Dates are all-day Asia/Manila dates. Only active deadlines before the current date are overdue.
- Month opens to the current Manila month. Weeks start Monday. Agenda covers 30 days. All types and assignments are shown by default, with active and completed work visible. Cancelled work is available through the status filter.
- Task and Subtask filters use each record's own assignments. A Milestone uses its Project's assignments for filtering. Joint assignments match either staff member without duplicating entries or attributing contributions. Subtasks show their inherited Project and Milestone context.

### Dashboard and My Workspace, Daily Operations Slice 5

- Dashboard is the default authenticated landing page. It shows active department workload, blocked tasks, project progress, deadlines, operational activity and current accomplishments. Tickets, tasks, subtasks and projects each count once per relevant measure. Current accomplishments use the latest eligible resolution or completion and leave the current view on reopening.
- My Workspace shows work directly assigned to the authenticated staff account, including joint assignments, and labels milestones from assigned projects as context. A project or parent task assignment grants no task or subtask assignment. Historical contributions use the recorded actor and retain explicit actions after reopening.
- Upcoming deadlines cover today through the following six Asia/Manila calendar dates. Workspace shows due today and the next six days separately from overdue work. Activity, accomplishments and contributions use today and the previous six Manila dates. The screens link to existing creation forms, records and filtered workload lists. Development service checks remain available under Development overview.

### Service Management V1

- Problems track investigation, root cause, workarounds, known errors, and resolution with optional evidence. A known error requires a documented cause and workaround. Resolving requires resolution notes, and reopening or cancelling requires a reason. Reopening preserves earlier resolutions in history. Ticket, corrective task and Change links preserve independent lifecycles.
- Changes track justification, risk level and assessment notes, impact, implementation and rollback plans, Manila schedule, actual implementation timestamps, validation and outcomes. Completed Changes require an outcome and either non-blank validation results or validation evidence recorded at or after the server-recorded start of implementation. Earlier attachments remain available as reference. Failed and rolled-back Changes require an outcome. Cancelling requires a reason.
- Standard Changes require low risk and confirmation of a documented, repeatable, pre-authorized procedure reference. Normal High and Critical Changes require approval before implementation. Emergency Changes can start immediately with documented justification and plans, with a retrospective decision required after implementation.
- Peer reviewers must be independent of submission, the current submitted revision, assignments and implementation actions. Material revisions to a reviewed plan require fresh approval where applicable. Outstanding obligations remain visible to the department, including when no independent reviewer is currently eligible.
- Both modules are staff-only. Records, links, evidence and review decisions retain actor-attributed history. Tickets, Tasks and Projects show linked records. Dashboard and My Workspace show Service Management workload and applicable reviews. Calendar shows scheduled Change windows in Asia/Manila.

### Infrastructure Governance V1

- Findings document source, severity and recommended remediation. Resolving requires remediation results. Reopening a resolved or closed finding and cancelling an active finding require a reason. Earlier resolutions remain in history.
- Risks record initial and optional residual likelihood and impact from 1 to 5. The server multiplies the ratings and classifies scores of 1–4 as Low, 5–11 as Medium, 12–19 as High, and 20–25 as Critical. Both ratings are required to calculate residual exposure. The initial ratings become immutable when formally assessed. Residual changes and review notes remain in actor-attributed history.
- Treatment requires a documented assessment and plan. Acceptance requires a justification and review date once assessed and leaves the risk open. Closing requires a documented outcome and both residual ratings. Reopening requires a reason and returns the risk to assessment before treatment can resume. Cancelled records are terminal.
- Findings and Risks have independent assignments, evidence and linked-record lifecycles. The Dashboard counts unresolved Findings, active Risks, current High and Critical exposure, overdue Finding remediation, and upcoming risk reviews. My Workspace shows assigned work and upcoming or overdue risk reviews. Calendar shows all-day Manila remediation, treatment and risk review dates.

### Preventive Maintenance V1

- Active templates store an ordered checklist, required items, procedure reference, category, default IT staff assignment, and Task priority. Generated Tasks retain the template content and assignment in effect at generation. A schedule can inherit assignment or name up to two staff members. Archiving a template requires archiving its remaining schedules first.
- Schedules use Manila dates and an immutable recurrence anchor and cadence. Daily and weekly rules use days. Monthly, quarterly, and annual dates use the original day and clip to the last valid day of each target month, including February 29. Custom intervals repeat every 1–366 days, weeks, or months. End dates are inclusive. Lead time ranges from 0 through 90 days.
- Pausing or archiving a schedule leaves generated Tasks available. Resuming generates missed dates from the existing cursor, including dates missed during the pause. Archive is terminal. Use a new schedule for a different cadence or anchor.
- Each occurrence generates one top-level Task. The Task's current deadline is authoritative after rescheduling, and the original date stays in occurrence history. Skipping, rescheduling, and reopening require a reason. Reopening clears current checks and notes, keeping evidence and earlier completion history. Done requires all mandatory checks and documented results. Generated Tasks have immutable snapshot fields and use schedule links for Findings, Risks, Projects and Changes.
- Dashboard and Workspace show upcoming and overdue maintenance, with recent completions on Dashboard. Calendar projects dates not yet generated and shows generated occurrences on their Task deadline. These maintenance views use the same underlying Tasks as normal workload and accomplishment reporting. Upcoming and overdue alerts appear in Dashboard and Workspace.

Nonfunctional baseline:
- Local individual accounts, TOTP MFA, recovery codes, Argon2id, RBAC; both staff administrators and operators; backend permission checks; no self-approval when independent review required.
- Internal HTTPS, authorized IT clients only, no internet exposure; dedicated database and persistent volumes.
- Automated encrypted local and off-host backups, integrity checks and isolated restore tests; off-host destination pending.
- Automated recovery after restart, health checks, durable scheduling and no duplicate occurrences. No HA requirement.
- Comprehensive security and audit: protected append-only application audit, safe uploads, rate limiting, secure cookies, CSRF, secret handling, dependency checks.
- Managed retention and archiving; attachments maximum 25 MB per file; authenticated downloads; exact retention/allowlist pending.
- Balanced performance and resource usage; measure in the deployment environment before setting limits.
- Comprehensive in-app notification center, persistent read history, preferences, critical alerts, reminders, deduplication and record links. Browser notifications optional; no external delivery initially.
- Basic maintainability: manual authorized releases, versioned images, backup before risky updates, documented recovery and verification. No automatic production upgrades.

Existing services remain independent. Any later import of company records requires separate review and approval. Keep operational inventories and source records in authorized company storage.
