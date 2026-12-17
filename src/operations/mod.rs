use crate::{
    auth::{Auth, Staff},
    tasks::{Error, Result},
};
use axum::{
    Json, Router,
    extract::{Query, State, rejection::QueryRejection},
    routing::get,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

pub(crate) const QUERY: &str = include_str!("snapshot.sql");
const PREVIEW: usize = 8;
const PAGE: usize = 25;

pub(crate) fn routes() -> Router<Arc<Auth>> {
    Router::new()
        .route("/api/dashboard", get(dashboard))
        .route("/api/workspace", get(workspace))
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Section {
    Overdue,
    DueToday,
    Upcoming,
    Activity,
    Accomplishments,
    Contributions,
    Milestones,
    RiskReviews,
    MaintenanceUpcoming,
    MaintenanceOverdue,
    MaintenanceCompleted,
}

impl Section {
    fn key(self) -> &'static str {
        match self {
            Self::Overdue => "overdue",
            Self::DueToday => "due_today",
            Self::Upcoming => "upcoming",
            Self::Activity => "activity",
            Self::Accomplishments => "accomplishments",
            Self::Contributions => "contributions",
            Self::Milestones => "milestones",
            Self::RiskReviews => "risk_reviews",
            Self::MaintenanceUpcoming => "maintenance_upcoming",
            Self::MaintenanceOverdue => "maintenance_overdue",
            Self::MaintenanceCompleted => "maintenance_completed",
        }
    }

    fn available(self, personal: bool) -> bool {
        match self {
            Self::Overdue
            | Self::Upcoming
            | Self::RiskReviews
            | Self::MaintenanceUpcoming
            | Self::MaintenanceOverdue => true,
            Self::DueToday | Self::Contributions | Self::Milestones => personal,
            Self::Activity | Self::Accomplishments | Self::MaintenanceCompleted => !personal,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filters {
    section: Option<Section>,
    cursor: Option<String>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum RecordType {
    Ticket,
    Task,
    Subtask,
    Project,
    Milestone,
    Problem,
    Change,
    Finding,
    Risk,
    MaintenanceTask,
    MaintenanceSchedule,
}

impl RecordType {
    fn key(self) -> &'static str {
        match self {
            Self::Ticket => "ticket",
            Self::Task => "task",
            Self::Subtask => "subtask",
            Self::Project => "project",
            Self::Milestone => "milestone",
            Self::Problem => "problem",
            Self::Change => "change",
            Self::Finding => "finding",
            Self::Risk => "risk",
            Self::MaintenanceTask => "maintenance_task",
            Self::MaintenanceSchedule => "maintenance_schedule",
        }
    }
}

#[derive(Deserialize, Serialize)]
struct Cursor {
    viewer: Option<i64>,
    section: Section,
    today: String,
    sort_key: i64,
    record_type: RecordType,
    row_id: i64,
}

#[derive(Deserialize, Serialize)]
struct Entry {
    key: String,
    record_type: RecordType,
    id: i64,
    title: String,
    reference: Option<String>,
    status: String,
    priority: Option<String>,
    deadline: Option<String>,
    blocked: bool,
    overdue: bool,
    project_id: Option<i64>,
    project_title: Option<String>,
    progress: Option<Progress>,
    actor: Option<String>,
    action: Option<String>,
    occurred_at: Option<String>,
    scheduled_at: Option<String>,
    #[serde(skip_serializing)]
    sort_key: i64,
    #[serde(skip_serializing)]
    row_id: i64,
}

#[derive(Deserialize, Serialize)]
struct Progress {
    done: i64,
    eligible: i64,
}

#[derive(Deserialize, Serialize)]
struct SectionResult {
    total: i64,
    items: Vec<Entry>,
    next_cursor: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct Snapshot {
    today: String,
    as_of: String,
    time_zone: String,
    ticket_status: BTreeMap<String, i64>,
    ticket_priority: BTreeMap<String, i64>,
    accomplishments_by_type: BTreeMap<String, i64>,
    sections: BTreeMap<String, SectionResult>,
}

async fn dashboard(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    filters: std::result::Result<Query<Filters>, QueryRejection>,
) -> Result<Json<Snapshot>> {
    snapshot(&auth, None, filters).await
}

async fn workspace(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    filters: std::result::Result<Query<Filters>, QueryRejection>,
) -> Result<Json<Snapshot>> {
    snapshot(&auth, Some(staff.id), filters).await
}

async fn snapshot(
    auth: &Auth,
    viewer: Option<i64>,
    filters: std::result::Result<Query<Filters>, QueryRejection>,
) -> Result<Json<Snapshot>> {
    let Query(filters) = filters.map_err(|_| Error::Invalid("Invalid overview filters."))?;
    let invalid = || Error::Invalid("Invalid overview continuation. Refresh to start again.");
    if filters
        .section
        .is_some_and(|section| !section.available(viewer.is_some()))
    {
        return Err(Error::Invalid("This overview section is unavailable."));
    }
    let cursor = filters
        .cursor
        .map(|value| {
            let cursor: Cursor = (value.len() <= 512)
                .then(|| hex::decode(value).ok())
                .flatten()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .ok_or_else(invalid)?;
            if cursor.viewer != viewer
                || Some(cursor.section) != filters.section
                || cursor.row_id <= 0
            {
                return Err(invalid());
            }
            Ok(cursor)
        })
        .transpose()?;
    let limit = if filters.section.is_some() {
        PAGE
    } else {
        PREVIEW
    };
    let result: String = sqlx::query_scalar(QUERY)
        .bind(viewer)
        .bind(filters.section.map(Section::key))
        .bind(cursor.as_ref().map(|c| c.sort_key))
        .bind(cursor.as_ref().map(|c| c.record_type.key()))
        .bind(cursor.as_ref().map(|c| c.row_id))
        .bind((limit + 1) as i64)
        .fetch_one(&auth.pool)
        .await?;
    let mut result: Snapshot = serde_json::from_str(&result).map_err(|_| Error::Internal)?;
    if cursor.is_some_and(|cursor| cursor.today != result.today) {
        return Err(invalid());
    }
    for (name, section) in &mut result.sections {
        if section.items.len() <= limit {
            continue;
        }
        section.items.truncate(limit);
        if let Some(kind) = [
            Section::Overdue,
            Section::DueToday,
            Section::Upcoming,
            Section::Activity,
            Section::Accomplishments,
            Section::Contributions,
            Section::Milestones,
            Section::RiskReviews,
            Section::MaintenanceUpcoming,
            Section::MaintenanceOverdue,
            Section::MaintenanceCompleted,
        ]
        .into_iter()
        .find(|kind| kind.key() == name)
        {
            let last = section.items.last().ok_or(Error::Internal)?;
            let cursor = Cursor {
                viewer,
                section: kind,
                today: result.today.clone(),
                sort_key: last.sort_key,
                record_type: last.record_type,
                row_id: last.row_id,
            };
            section.next_cursor = Some(hex::encode(
                serde_json::to_vec(&cursor).map_err(|_| Error::Internal)?,
            ));
        }
    }
    Ok(Json(result))
}
