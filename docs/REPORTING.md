# Reports and Analytics V1

Reports are available to verified staff. Each view and export calculates its own PostgreSQL statement snapshot and uses the same criteria. Current workload and current completion reflect the time of that request. Historical workload, historical assignments and past status distributions are unavailable. Opening a new page or exporting reruns the query against current data. Returning from a source record with the browser Back control restores the report filters and page.

## Categories

| Category | Scope |
|---|---|
| Department Summary | Module outcomes, recorded activity, current workload, overdue work, risk reviews, maintenance and contributions to knowledge |
| Individual Accomplishments | Explicit actions and outcomes for the selected staff member, with current workload based on their assignments |
| Service Management | Tickets, Problems and Changes, with current status and priority distributions and elapsed duration samples |
| Work Management | Separate top-level Tasks, Subtasks, Projects and Milestones, including blocked work and deadlines |
| Infrastructure Governance | Findings, treatment and assessment activity, current risk classifications and review deadlines |
| Preventive Maintenance | Generated occurrences, skips, eligible completions, forecast dates and current obligations |
| Workload | Current active work, assigned and unassigned work, joint assignments, blocked work and deadlines |
| Operational Trends | Outcome and action counts grouped by Manila day, Monday-start week or month |

## Time and filters

Daily, weekly, monthly, quarterly and annual presets include the anchor date. Weeks begin Monday. A custom period accepts two inclusive Manila dates. The query uses local midnight on the first date and an exclusive local midnight after the last date, converted to PostgreSQL timestamps with the `Asia/Manila` timezone. A range contains at most 366 dates. Recorded events after the request time are excluded. Trends use days for up to 31 dates, weeks for up to 93 and months thereafter. A partial bucket includes only events inside the selected range.

In a staff report the historical scope is the recorded actor and the current scope is the selected person's assignment. The optional **Assigned staff** and assignment-count selectors always filter current assignments, including when applied to historic event rows. Status, priority and category filters also use current fields. Ticket priorities are P1–P4, Change priority uses risk, Finding priority uses severity and Risk priority uses its residual class, falling back to the initial class. Category applies to Ticket, Finding, Knowledge and Maintenance categories, Change type and Risk strategy. Milestones inherit project assignments for current workload. Task and Subtask assignments are independent of project, milestone and parent task membership.

## Outcome and attribution rules

| Measure | Evidence and date |
|---|---|
| Tickets resolved | Explicit `resolved` activity timestamp and actor. An explicit `work_update` counts as a contribution but creates no resolution. Reopening comes from the first updated snapshot that enters Reopened. |
| Problems resolved and Findings remediated | Explicit `resolved` service activity timestamp and actor. Closing a previously resolved record creates no new resolution. |
| Changes completed | Explicit `completed` service activity timestamp and actor. Implementation start and recorded reviews are separate contributions. A currently completed legacy change with an actual end and missing completion history retains an unattributed outcome. |
| Tasks and Subtasks completed | `completed` task activity for each respective record and actor. Current `completed_at` and `completed_by` are the fallback when that completion history is unavailable. |
| Projects and Milestones completed | `completed` project activity for the corresponding project or milestone and actor. Current completion columns are the fallback for missing history. Completion of a project gives no credit for its milestones or tasks. |
| Risk activity | Recorded assessment, reassessment, treatment start, monitoring and closure events use the corresponding activity timestamp and actor. Closure is the qualifying outcome. Reassessment may reflect revised ratings, review notes or review date. |
| Maintenance completed | Recorded maintenance occurrence completion and actor. The generated Task and occurrence are one unit. Current task completion columns provide the fallback when completion history is unavailable. Skip and reopen events remain available separately. |
| Knowledge contributions | Count distinct articles with a published revision by the recorded editor in range. Publication and substantive updates qualify. No-op re-saves of an already published revision, draft edits and archiving do not qualify. |

Each selected-period outcome and its duration sample are distinct by module and record ID, using the latest qualifying completion in range. Cancelled and skipped current records are excluded from outcome totals. Historical event rows remain visible, including repeat work and reopening. Individual reports give credit to each actual contributor for their own recorded action. Ownership, assignment, and administrative edits alone create no credit. The current completion view shows missing attribution as unavailable and does not infer a historical completion date when qualifying history and timestamps are absent. Reports count operational records within modules. Related linked records remain separate and their sum does not represent unique incidents.

Duration is mean elapsed hours over distinct qualifying records with valid timestamps. Tickets and Problems use creation to the qualifying resolution. Changes use actual start to the qualifying completion. Ticket and Problem duration can include time before earlier reopenings. The report includes the number of usable samples. No SLA target is applied.

Current workload counts active module records and categorizes them by assignment count. Blocked state comes from the Task relationship state. An active deadline before today is overdue. Upcoming means today through the following six Manila dates. Risk review deadlines are separate obligations.

Maintenance shows generated occurrences by immutable original scheduled date and currently projected dates that have yet to be generated. Projections use the existing recurrence function with today's active scheduling rules and cover only future or current dates. The completion-compliance denominator is generated occurrences originally scheduled in the selected period whose current task deadline is through today. Skipped occurrences are excluded. The numerator counts eligible tasks that are currently Done. A zero denominator is shown as unavailable. A rescheduled occurrence uses its original date for the cohort and its current deadline for eligibility. Projections are outside the denominator.

## Export and access

The screen returns 25 detail rows per page. Exports provide the filters, scope, generation time, full summary and first 500 rows of the selected detail view. All four formats state how many detail rows are included and the total matching count. PDF and DOCX lay out summaries, definitions and record details. XLSX uses Summary and Details worksheets. CSV uses rectangular UTF-8 rows labeled by section. XLSX treats record text as inline strings and CSV protects formula-like cells. DOCX text is escaped. No remote resources are referenced by the export packages. PDF embeds a subset of Noto Sans CJK JP, which covers CJK, Latin, Greek and Cyrillic text. Missing glyphs, including unsupported emoji, appear as bracketed Unicode code points such as `[U+1F680]`. DOCX, XLSX and CSV preserve the original Unicode text.

A successful export adds a restricted audit event with actor, time and format, without storing report contents. Reports read operational and published revision history and do not read security audit details. Delivery uses no-store responses, bounded rendering, trusted write origin, verified staff sessions and a session recheck before export delivery. Results can differ between requests when a source record changes.

Migration `0012` adds partial timestamp indexes on existing histories. It changes no records or lifecycle rules. The server uses [Krilla](https://docs.rs/krilla/0.8.2/krilla/) for PDF, its existing [skrifa](https://docs.rs/skrifa/0.42.1/skrifa/) dependency for glyph coverage, and [zip](https://docs.rs/zip/9.10.0/zip/) for the OpenXML packages. ZIP features are disabled and only stored entries are written. Krilla enables simple text shaping and omits the optional image features. RustSec lists maintenance advisories for its transitive [rustybuzz](https://rustsec.org/advisories/RUSTSEC-2026-0206.html) and [ttf-parser](https://rustsec.org/advisories/RUSTSEC-2026-0192.html) dependencies. Reports only parse the fixed bundled font. The bundled [Noto Sans CJK JP](https://github.com/notofonts/noto-cjk/releases/tag/Sans2.004) v2.004, copyright 2014–2021 Adobe, is distributed under the adjacent SIL Open Font License.

The Rust export fixture can write its four synthetic exports into an existing ignored directory specified by `ITOMS_REPORT_TEST_OUTPUT`. Use `python tests/reports/verify_formats.py <directory>` with pypdf, openpyxl and python-docx installed to parse those exports independently.
