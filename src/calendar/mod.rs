use crate::{
    auth::{Auth, Staff},
    tasks::{Error, Result, valid_date},
};
use axum::{
    Json, Router,
    extract::{Query, State, rejection::QueryRejection},
    routing::get,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;

pub(crate) const QUERY: &str = include_str!("entries.sql");

pub(crate) fn routes() -> Router<Arc<Auth>> {
    Router::new().route("/api/calendar", get(list))
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum RecordType {
    Task,
    Subtask,
    Project,
    Milestone,
    Change,
    Finding,
    Risk,
    MaintenanceTask,
    MaintenanceSchedule,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum StatusFilter {
    #[default]
    ActiveOrCompleted,
    Active,
    Completed,
    Cancelled,
    All,
}

impl RecordType {
    fn key(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Subtask => "subtask",
            Self::Project => "project",
            Self::Milestone => "milestone",
            Self::Change => "change",
            Self::Finding => "finding",
            Self::Risk => "risk",
            Self::MaintenanceTask => "maintenance_task",
            Self::MaintenanceSchedule => "maintenance_schedule",
        }
    }
}

impl StatusFilter {
    fn key(self) -> &'static str {
        match self {
            Self::ActiveOrCompleted => "active_or_completed",
            Self::Active => "active",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
            Self::All => "all",
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    TaskDeadline,
    SubtaskDeadline,
    ProjectStart,
    ProjectDeadline,
    MilestoneDeadline,
    ChangeWindow,
    RemediationDeadline,
    TreatmentDeadline,
    RiskReview,
    MaintenanceOccurrence,
    MaintenanceSchedule,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Self::TaskDeadline => "task_deadline",
            Self::SubtaskDeadline => "subtask_deadline",
            Self::ProjectStart => "project_start",
            Self::ProjectDeadline => "project_deadline",
            Self::MilestoneDeadline => "milestone_deadline",
            Self::ChangeWindow => "change_window",
            Self::RemediationDeadline => "remediation_deadline",
            Self::TreatmentDeadline => "treatment_deadline",
            Self::RiskReview => "risk_review",
            Self::MaintenanceOccurrence => "maintenance_occurrence",
            Self::MaintenanceSchedule => "maintenance_schedule",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Open,
    Planned,
    InProgress,
    OnHold,
    Done,
    Completed,
    Cancelled,
    Failed,
    RolledBack,
    Resolved,
    Closed,
    Reopened,
    Identified,
    Assessed,
    TreatmentInProgress,
    Monitoring,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filters {
    from: String,
    to: String,
    record_type: Option<RecordType>,
    #[serde(default)]
    status: StatusFilter,
    assignee: Option<String>,
    cursor: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct Cursor {
    scope: String,
    date: String,
    kind: Kind,
    source_id: i64,
}

#[derive(Deserialize, Serialize)]
struct Entry {
    id: String,
    record_type: RecordType,
    kind: Kind,
    date: String,
    source_id: i64,
    project_id: Option<i64>,
    project_title: Option<String>,
    milestone_id: Option<i64>,
    milestone_title: Option<String>,
    starts_at: Option<String>,
    ends_at: Option<String>,
    title: String,
    status: Status,
    overdue: bool,
}

#[derive(Deserialize)]
struct RangeResult {
    valid_range: bool,
    today: String,
    items: Vec<Entry>,
}

#[derive(Serialize)]
struct CalendarPage {
    from: String,
    to: String,
    today: String,
    time_zone: &'static str,
    items: Vec<Entry>,
    next_cursor: Option<String>,
}

const PAGE_SIZE: usize = 250;

async fn list(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    query: std::result::Result<Query<Filters>, QueryRejection>,
) -> Result<Json<CalendarPage>> {
    let Query(filters) = query.map_err(|_| Error::Invalid("Invalid calendar filters."))?;
    let invalid_dates =
        Error::Invalid("Choose a calendar range of 1 to 42 days using YYYY-MM-DD dates.");
    if !valid_date(&filters.from) || !valid_date(&filters.to) || filters.from >= filters.to {
        return Err(invalid_dates);
    }
    // Zero is reserved for the unassigned filter. Account IDs are positive.
    let assignee = match filters.assignee.as_deref() {
        None => None,
        Some("unassigned") => Some(0),
        Some(value) => Some(
            value
                .parse::<i64>()
                .ok()
                .filter(|id| *id > 0)
                .ok_or(Error::Invalid("Invalid calendar assignee filter."))?,
        ),
    };
    let record_type = filters.record_type.map(RecordType::key);
    let status = filters.status.key();
    let scope = hex::encode(Sha256::digest(format!(
        "{}|{}|{}|{}|{}",
        filters.from,
        filters.to,
        record_type.unwrap_or(""),
        status,
        assignee.map(|id| id.to_string()).unwrap_or_default()
    )));
    let cursor = filters
        .cursor
        .as_deref()
        .map(|value| {
            let invalid = Error::Invalid("Invalid calendar continuation cursor.");
            if value.len() > 512 {
                return Err(invalid);
            }
            let cursor: Cursor = hex::decode(value)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .ok_or(Error::Invalid("Invalid calendar continuation cursor."))?;
            if cursor.scope != scope
                || !valid_date(&cursor.date)
                || cursor.date < filters.from
                || cursor.date >= filters.to
                || cursor.source_id <= 0
            {
                return Err(invalid);
            }
            Ok(cursor)
        })
        .transpose()?;

    let result: String = sqlx::query_scalar(QUERY)
        .bind(&filters.from)
        .bind(&filters.to)
        .bind(record_type)
        .bind(status)
        .bind(assignee)
        .bind(cursor.as_ref().map(|c| c.date.as_str()))
        .bind(cursor.as_ref().map(|c| c.kind.key()))
        .bind(cursor.as_ref().map(|c| c.source_id))
        .bind((PAGE_SIZE + 1) as i64)
        .fetch_one(&auth.pool)
        .await?;
    let RangeResult {
        valid_range,
        today,
        mut items,
    } = serde_json::from_str(&result).map_err(|_| Error::Internal)?;
    if !valid_range {
        return Err(invalid_dates);
    }
    let next_cursor = if items.len() > PAGE_SIZE {
        items.truncate(PAGE_SIZE);
        let last = items.last().ok_or(Error::Internal)?;
        let cursor = Cursor {
            scope,
            date: last.date.clone(),
            kind: last.kind,
            source_id: last.source_id,
        };
        Some(hex::encode(
            serde_json::to_vec(&cursor).map_err(|_| Error::Internal)?,
        ))
    } else {
        None
    };
    Ok(Json(CalendarPage {
        from: filters.from,
        to: filters.to,
        today,
        time_zone: "Asia/Manila",
        items,
        next_cursor,
    }))
}
