use super::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Category {
    #[default]
    Department,
    Individual,
    Service,
    Work,
    Governance,
    Maintenance,
    Workload,
    Trends,
}
impl Category {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Department => "department",
            Self::Individual => "individual",
            Self::Service => "service",
            Self::Work => "work",
            Self::Governance => "governance",
            Self::Maintenance => "maintenance",
            Self::Workload => "workload",
            Self::Trends => "trends",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Department => "Department Summary",
            Self::Individual => "Individual Accomplishments",
            Self::Service => "Service Management",
            Self::Work => "Work Management",
            Self::Governance => "Infrastructure Governance",
            Self::Maintenance => "Preventive Maintenance",
            Self::Workload => "Workload",
            Self::Trends => "Operational Trends",
        }
    }
    fn kinds(self) -> &'static [&'static str] {
        match self {
            Self::Service => &["ticket", "problem", "change"],
            Self::Work => &["task", "subtask", "project", "milestone"],
            Self::Governance => &["finding", "risk"],
            Self::Maintenance => &["maintenance"],
            Self::Workload => &[],
            _ => &[
                "ticket",
                "problem",
                "change",
                "task",
                "subtask",
                "project",
                "milestone",
                "finding",
                "risk",
                "maintenance",
            ],
        }
    }
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Period {
    Daily,
    Weekly,
    #[default]
    Monthly,
    Quarterly,
    Annual,
    Custom,
}
impl Period {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Quarterly => "quarterly",
            Self::Annual => "annual",
            Self::Custom => "custom",
        }
    }
}
#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Detail {
    #[default]
    History,
    Current,
}
impl Detail {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::History => "history",
            Self::Current => "current",
        }
    }
}
#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Assignment {
    #[default]
    All,
    Assigned,
    Unassigned,
    Joint,
}
impl Assignment {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Assigned => "assigned",
            Self::Unassigned => "unassigned",
            Self::Joint => "joint",
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Filters {
    pub(super) report: Category,
    pub(super) period: Period,
    pub(super) anchor: Option<String>,
    pub(super) from: Option<String>,
    pub(super) to: Option<String>,
    pub(super) person: Option<i64>,
    pub(super) module: Option<String>,
    pub(super) status: Option<String>,
    pub(super) priority: Option<String>,
    pub(super) category: Option<String>,
    pub(super) assignment: Assignment,
    pub(super) assignee: Option<i64>,
    pub(super) detail: Detail,
    pub(super) page: Option<i64>,
}

impl Filters {
    pub(super) fn validate(&self) -> Result<()> {
        if [&self.anchor, &self.from, &self.to]
            .into_iter()
            .flatten()
            .any(|d| !crate::tasks::valid_date(d))
        {
            return Err(Error::Invalid(
                "Enter valid Asia/Manila calendar dates.".into(),
            ));
        }
        if matches!(self.period, Period::Custom)
            && (self.anchor.is_some() || self.from.is_none() || self.to.is_none())
            || !matches!(self.period, Period::Custom) && (self.from.is_some() || self.to.is_some())
        {
            return Err(Error::Invalid(
                "Use start and end dates for a custom period, or an anchor date for a preset."
                    .into(),
            ));
        }
        if matches!(self.report, Category::Individual) && self.person.is_none() {
            return Err(Error::Invalid(
                "Select a staff member for Individual Accomplishments.".into(),
            ));
        }
        if [self.person, self.assignee]
            .into_iter()
            .flatten()
            .any(|id| id <= 0)
            || self.assignee.is_some() && matches!(self.assignment, Assignment::Unassigned)
        {
            return Err(Error::Invalid(
                "Choose a valid staff and assignment combination.".into(),
            ));
        }
        if self.module.as_deref().is_some_and(|m| {
            !matches!(
                m,
                "tickets"
                    | "problems"
                    | "changes"
                    | "tasks"
                    | "projects"
                    | "findings"
                    | "risks"
                    | "maintenance"
                    | "knowledge"
            )
        }) || self.priority.as_deref().is_some_and(|p| {
            !matches!(
                p,
                "p1" | "p2" | "p3" | "p4" | "low" | "medium" | "high" | "urgent" | "critical"
            )
        }) || self.status.as_deref().is_some_and(|s| {
            s.is_empty() || s.len() > 32 || !s.bytes().all(|c| c.is_ascii_lowercase() || c == b'_')
        }) || self.category.as_deref().is_some_and(|c| {
            c.trim().is_empty() || c.chars().count() > 80 || c.chars().any(char::is_control)
        }) {
            return Err(Error::Invalid(
                "Choose valid module, status, priority and category filters.".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
pub(super) struct Report {
    pub(super) from: String,
    pub(super) to: String,
    period: String,
    time_zone: String,
    grain: String,
    as_of: String,
    pub(super) generated_manila: String,
    person: Option<String>,
    assignee: Option<String>,
    history_totals: BTreeMap<String, i64>,
    activity_totals: BTreeMap<String, i64>,
    knowledge_articles: i64,
    contributed_records: i64,
    current: Vec<Current>,
    maintenance: Maintenance,
    durations: Vec<Duration>,
    pub(super) status_distribution: Vec<Distribution>,
    pub(super) priority_distribution: Vec<Distribution>,
    pub(super) trend: Vec<Trend>,
    pub(super) total: i64,
    pub(super) items: Vec<Row>,
    #[serde(default)]
    pub(super) title: String,
    #[serde(default)]
    pub(super) metadata: Vec<(String, String)>,
    #[serde(default)]
    pub(super) metrics: Vec<Metric>,
    #[serde(skip_deserializing)]
    pub(super) definitions: Vec<&'static str>,
    #[serde(default)]
    page: i64,
    #[serde(default)]
    more: bool,
}

#[derive(Deserialize, Serialize)]
struct Current {
    kind: String,
    active: i64,
    blocked: i64,
    overdue: i64,
    upcoming: i64,
    assigned: i64,
    unassigned: i64,
    joint: i64,
    completed: i64,
    missing_actor: i64,
    elevated_risk: i64,
    review_overdue: i64,
    review_upcoming: i64,
}
#[derive(Deserialize, Serialize)]
struct Maintenance {
    scheduled: i64,
    skipped: i64,
    eligible: i64,
    completed_eligible: i64,
    forecast: i64,
    period_forecast: i64,
}
#[derive(Deserialize, Serialize)]
struct Duration {
    kind: String,
    samples: i64,
    average_hours: f64,
}
#[derive(Deserialize, Serialize)]
pub(super) struct Distribution {
    pub kind: String,
    pub value: String,
    pub total: i64,
}
#[derive(Deserialize, Serialize)]
pub(super) struct Trend {
    pub date: String,
    pub outcomes: i64,
    pub events: i64,
}
#[derive(Serialize, Deserialize)]
pub(super) struct Metric {
    pub group: String,
    pub label: String,
    pub value: String,
}
#[derive(Deserialize, Serialize)]
pub(super) struct Row {
    pub kind: String,
    pub id: i64,
    pub reference: String,
    pub title: String,
    pub module: String,
    pub status: String,
    pub priority: Option<String>,
    pub category: Option<String>,
    pub deadline: Option<String>,
    pub review_day: Option<String>,
    pub project_id: Option<i64>,
    pub parent_id: Option<i64>,
    pub schedule_id: Option<i64>,
    pub scheduled_day: Option<String>,
    pub blocked: bool,
    pub overdue: bool,
    pub actor: Option<String>,
    pub action: Option<String>,
    pub at: Option<String>,
    pub at_manila: Option<String>,
    pub source: String,
    pub links: Vec<Link>,
}
#[derive(Deserialize, Serialize)]
pub(super) struct Link {
    pub kind: String,
    pub id: i64,
}
impl Metric {
    fn new(group: &str, label: impl Into<String>, value: impl ToString) -> Self {
        Self {
            group: group.into(),
            label: label.into(),
            value: value.to_string(),
        }
    }
}

pub(super) fn label(key: &str) -> String {
    match key {
        "work_update" => "Recorded work update".into(),
        "implementation_started" => "Implementation started".into(),
        "knowledge_revision" => "Published article contribution".into(),
        "reviewed" => "Recorded change review".into(),
        "reassessed" => "Risk review or reassessment".into(),
        "monitoring" => "Risk moved to monitoring".into(),
        "treatment_in_progress" => "Risk treatment started".into(),
        _ => key
            .replace('_', " ")
            .split_whitespace()
            .map(|word| {
                let mut chars = word.chars();
                chars.next().map_or_else(String::new, |c| {
                    c.to_uppercase().collect::<String>() + chars.as_str()
                })
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}
fn outcome(kind: &str) -> &'static str {
    match kind {
        "ticket" => "Tickets resolved",
        "problem" => "Problems resolved",
        "change" => "Changes completed",
        "task" => "Top-level tasks completed",
        "subtask" => "Subtasks completed",
        "project" => "Projects completed",
        "milestone" => "Milestones completed",
        "finding" => "Findings remediated",
        "risk" => "Risks closed",
        "maintenance" => "Maintenance completed",
        _ => "Completed records",
    }
}

impl Report {
    pub(super) fn describe(&mut self, f: &Filters, offset: i64, limit: i64) {
        self.title = f.report.title().into();
        self.page = offset / limit + 1;
        self.more = offset + (self.items.len() as i64) < self.total;
        self.metadata = vec![
            (
                "Scope".into(),
                self.person.clone().unwrap_or("Department".into()),
            ),
            (
                "Reporting period".into(),
                format!(
                    "{} through {} ({}, Asia/Manila)",
                    self.from,
                    self.to,
                    label(&self.period)
                ),
            ),
            (
                "Generated".into(),
                format!("{} Asia/Manila", self.generated_manila),
            ),
            (
                "Detail dataset".into(),
                if matches!(f.detail, Detail::History) {
                    "Historical events"
                } else {
                    "Current records"
                }
                .into(),
            ),
            (
                "Module".into(),
                f.module
                    .as_deref()
                    .map(label)
                    .unwrap_or("All applicable modules".into()),
            ),
            (
                "Current status".into(),
                f.status.as_deref().map(label).unwrap_or("All".into()),
            ),
            (
                "Current priority, severity or risk".into(),
                f.priority.as_deref().map(label).unwrap_or("All".into()),
            ),
            (
                "Current category, type or strategy".into(),
                f.category.clone().unwrap_or("All".into()),
            ),
            ("Current assignment".into(), label(f.assignment.key())),
            (
                "Assigned staff".into(),
                self.assignee.clone().unwrap_or("All".into()),
            ),
        ];
        let historical = "Selected period";
        let active = "Current workload";
        let current_total = "Current completion";
        let relevant = |kind: &str| {
            f.module.as_deref().is_none_or(|m| match m {
                "tasks" => matches!(kind, "task" | "subtask"),
                "projects" => matches!(kind, "project" | "milestone"),
                "knowledge" | "maintenance" => m == kind,
                _ => m.strip_suffix('s') == Some(kind),
            })
        };
        let mut metrics: Vec<_> = f
            .report
            .kinds()
            .iter()
            .filter(|kind| relevant(kind))
            .map(|kind| {
                Metric::new(
                    historical,
                    outcome(kind),
                    self.history_totals.get(*kind).copied().unwrap_or(0),
                )
            })
            .collect();
        if matches!(
            f.report,
            Category::Department | Category::Individual | Category::Trends
        ) && relevant("knowledge")
        {
            metrics.push(Metric::new(
                historical,
                "Knowledge articles contributed",
                self.knowledge_articles,
            ));
        }
        if matches!(f.report, Category::Individual) {
            metrics.push(Metric::new(
                historical,
                "Distinct records with contributions",
                self.contributed_records,
            ));
        }
        for (action, n) in &self.activity_totals {
            metrics.push(Metric::new("Recorded events", label(action), n));
        }
        for (name, pick) in [
            (
                "Active records",
                (|c: &Current| c.active) as fn(&Current) -> i64,
            ),
            ("Assigned active records", |c: &Current| c.assigned),
            ("Unassigned active records", |c: &Current| c.unassigned),
            ("Jointly assigned active records", |c: &Current| c.joint),
            ("Blocked tasks and subtasks", |c: &Current| c.blocked),
            ("Overdue obligations", |c: &Current| c.overdue),
            ("Due today through next six days", |c: &Current| c.upcoming),
        ] {
            metrics.push(Metric::new(
                active,
                name,
                self.current.iter().map(pick).sum::<i64>(),
            ));
        }
        for c in &self.current {
            if c.completed > 0 || c.missing_actor > 0 {
                metrics.push(Metric::new(current_total, label(&c.kind), c.completed));
                if c.missing_actor > 0 {
                    metrics.push(Metric::new(
                        current_total,
                        format!("{} with unavailable attribution", label(&c.kind)),
                        c.missing_actor,
                    ));
                }
            }
            if c.kind == "risk" {
                metrics.push(Metric::new(
                    active,
                    "Outstanding high or critical risks",
                    c.elevated_risk,
                ));
                metrics.push(Metric::new(
                    active,
                    "Overdue risk reviews",
                    c.review_overdue,
                ));
                metrics.push(Metric::new(
                    active,
                    "Risk reviews due today through next six days",
                    c.review_upcoming,
                ));
            }
        }
        let m = &self.maintenance;
        if relevant("maintenance")
            && matches!(
                f.report,
                Category::Department
                    | Category::Maintenance
                    | Category::Workload
                    | Category::Trends
            )
        {
            metrics.extend([
                Metric::new(
                    "Maintenance due cohort",
                    "Generated scheduled occurrences",
                    m.scheduled,
                ),
                Metric::new(
                    "Maintenance due cohort",
                    "Forecast dates in the selected period",
                    m.period_forecast,
                ),
                Metric::new("Maintenance due cohort", "Skipped occurrences", m.skipped),
                Metric::new(
                    "Maintenance due cohort",
                    "Eligible due occurrences",
                    m.eligible,
                ),
                Metric::new(
                    "Maintenance due cohort",
                    "Eligible occurrences currently done",
                    m.completed_eligible,
                ),
                Metric::new(
                    "Maintenance due cohort",
                    "Completion compliance",
                    if m.eligible == 0 {
                        "Unavailable".into()
                    } else {
                        format!(
                            "{:.1}%",
                            100.0 * m.completed_eligible as f64 / m.eligible as f64
                        )
                    },
                ),
                Metric::new(
                    active,
                    "Upcoming maintenance dates awaiting generation",
                    m.forecast,
                ),
            ]);
        }
        for d in &self.durations {
            let basis = if d.kind == "change" {
                "implementation"
            } else {
                "creation to resolution"
            };
            metrics.push(Metric::new(
                "Selected-period duration",
                format!("{} {basis} average ({} records)", label(&d.kind), d.samples),
                format!("{:.2} hours", d.average_hours),
            ));
        }
        self.metrics = metrics;
        self.definitions = vec![
            "Selected-period outcomes count each module and record once using its latest matching completion in the inclusive Manila dates. Current cancelled and skipped records are excluded from unique outcomes. Reopened records retain historical events.",
            "Historical staff scope uses the recorded actor. Current staff scope uses current assignments. Joint assignment alone gives no credit. Each recorded contributor can appear individually while department outcomes remain distinct by module and record.",
            "Current status, priority, category, and assignment filters use state when the report runs. Workload and current completion are current snapshots. Historical workload cannot be reconstructed. Upcoming means today through the next six Manila dates.",
            "Maintenance uses the generated task only as the occurrence. Compliance uses generated occurrences originally scheduled in the period with a current due date through today, excludes skipped occurrences, and counts those currently done in the numerator. Forecast dates are separate.",
            "Durations are elapsed hours for the latest qualifying outcome per record. Tickets and problems run from creation to resolution. Changes run from actual implementation start to recorded completion. Missing or reversed timestamps are excluded. No SLA is implied.",
            "Only explicit work, lifecycle, review and published knowledge revision events contribute. Source records remain distinct across modules. Totals do not measure unique incidents. Application shortcuts and administrative edits are excluded.",
        ];
    }
}
