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
| Activity Logs | Operational audit, security events, technical troubleshooting visibility |
| Settings | Users, roles, categories, preferences and supported configuration |

Ticket states: Open, In Progress, Pending, Resolved, Closed, Reopened, Cancelled. Quick priority defaults P4; standard uses impact/urgency matrix (high/medium/low rows and columns: P1/P2/P3; P2/P3/P4; P3/P4/P4). Overrides require reason/history. Pending reason and resolution notes required as applicable. Cancelled tickets do not count as resolved.

Assignments may be individual or joint. Attribute actual contributions, not assignment alone. Department totals count each eligible outcome once; do not blindly sum linked module metrics. Exact eligibility and report templates pending.

### Standalone Tasks, Daily Operations Slice 2

- Create one level of subtasks under an active top-level task. Each child keeps its own assignments, priority, all-day deadline, lifecycle, and completion attribution. Creating a child establishes a permanent parent link.
- Parent progress counts Done children out of non-cancelled direct children. Parent completion is manual. Completion and cancellation require all children to be Done or Cancelled. Reopen a Done parent before reopening its child. Children of a Cancelled parent remain closed to reopening.
- Finish-to-start dependencies require all direct prerequisites to be Done before a task can move to In Progress or Done. Active tasks with unsatisfied prerequisites show as blocked and remain editable. Reopening a prerequisite changes blocking without changing dependent statuses. A cancelled prerequisite stays unsatisfied until the link is removed. Self-links and cycles across dependency and hierarchy edges are prohibited.
- List and Kanban use the same records and filters. The completion counter counts matching Done top-level tasks across pages. Subtask completion attribution remains available for future reporting.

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
