use crate::auth::{self, Auth, Staff};
use crate::projects::{self, Membership};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, put},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgConnection, Postgres, Transaction};
use std::sync::Arc;

mod relationships;
use relationships::RelationshipState;

#[cfg(test)]
mod tests;

pub(crate) type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub(crate) enum Error {
    Auth(auth::Error),
    Invalid(&'static str),
    Blocked(Vec<(i64, String, String)>),
    Missing,
    Stale,
    MissingProject,
    StaleProject,
    Internal,
}

impl From<auth::Error> for Error {
    fn from(error: auth::Error) -> Self {
        Self::Auth(error)
    }
}

impl From<sqlx::Error> for Error {
    fn from(_: sqlx::Error) -> Self {
        Self::Internal
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, error) = match self {
            Self::Auth(error) => return error.into_response(),
            Self::Invalid(error) => (StatusCode::BAD_REQUEST, error),
            Self::Blocked(tasks) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({
                        "error": relationships::Restriction::Blocked.message(),
                        "blocked_by": tasks.into_iter().map(|(id, title, status)| json!({
                            "id": id, "title": title, "status": status,
                        })).collect::<Vec<_>>()
                    })),
                )
                    .into_response();
            }
            Self::Missing => (StatusCode::NOT_FOUND, "Task not found."),
            Self::MissingProject => (StatusCode::NOT_FOUND, "Project or milestone not found."),
            Self::StaleProject => (
                StatusCode::CONFLICT,
                "This project or milestone changed. Reload before saving.",
            ),
            Self::Stale => (
                StatusCode::CONFLICT,
                "This task changed. Reload it before saving.",
            ),
            Self::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "Service unavailable."),
        };
        (status, Json(json!({ "error": error }))).into_response()
    }
}

pub(crate) fn routes() -> Router<Arc<Auth>> {
    Router::new()
        .route("/api/tasks", get(list).post(create))
        .route("/api/tasks/options", get(options))
        .route("/api/tasks/{id}", get(detail).put(update))
        .route("/api/tasks/{id}/membership", put(update_membership))
        .route(
            "/api/tasks/{id}/prerequisites",
            put(relationships::update_prerequisites),
        )
        .layer(DefaultBodyLimit::max(128 * 1024))
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    Open,
    InProgress,
    OnHold,
    Done,
    Cancelled,
}

impl Status {
    pub(crate) fn is_active(self) -> bool {
        matches!(self, Self::Open | Self::InProgress | Self::OnHold)
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::InProgress => "in_progress",
            Self::OnHold => "on_hold",
            Self::Done => "done",
            Self::Cancelled => "cancelled",
        }
    }

    fn allowed(self) -> &'static [Self] {
        use Status::{Cancelled, Done, InProgress, OnHold, Open};
        match self {
            Open => &[Open, InProgress, OnHold, Done, Cancelled],
            InProgress => &[InProgress, OnHold, Done, Cancelled],
            OnHold => &[OnHold, InProgress, Done, Cancelled],
            Done => &[Done, Open],
            Cancelled => &[],
        }
    }

    fn change_event(self, next: Self) -> &'static str {
        match (self, next) {
            (old, new) if old == new => "edited",
            (_, Self::Done) => "completed",
            (Self::Done, Self::Open) => "reopened",
            (_, Self::Cancelled) => "cancelled",
            _ => "status_changed",
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Priority {
    Low,
    Medium,
    High,
    Urgent,
}

impl Priority {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Urgent => "urgent",
        }
    }
}

#[derive(Deserialize)]
struct Fields {
    title: String,
    #[serde(default)]
    description: String,
    priority: Priority,
    deadline: Option<String>,
    #[serde(default)]
    assignee_ids: Vec<i64>,
}

impl Fields {
    fn validate(&mut self) -> Result<()> {
        self.title = self.title.trim().to_owned();
        self.description = self.description.trim().to_owned();
        if self.title.is_empty() || self.title.chars().count() > 160 || self.title.contains('\0') {
            return Err(Error::Invalid("Enter a task title up to 160 characters."));
        }
        if self.description.chars().count() > 8000 || self.description.contains('\0') {
            return Err(Error::Invalid(
                "Enter a description up to 8,000 characters.",
            ));
        }
        if self
            .deadline
            .as_deref()
            .is_some_and(|date| !valid_date(date))
        {
            return Err(Error::Invalid("Enter a valid deadline as YYYY-MM-DD."));
        }
        if self.assignee_ids.len() > 2
            || self.assignee_ids.iter().any(|&id| id <= 0)
            || matches!(self.assignee_ids.as_slice(), [a, b] if a == b)
        {
            return Err(Error::Invalid(
                "Choose up to two distinct IT staff assignees.",
            ));
        }
        Ok(())
    }
}

pub(crate) fn valid_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || ![&bytes[..4], &bytes[5..7], &bytes[8..]]
            .iter()
            .all(|part| part.iter().all(u8::is_ascii_digit))
    {
        return false;
    }
    let Ok(year) = value[..4].parse::<u16>() else {
        return false;
    };
    let Ok(month) = value[5..7].parse::<u8>() else {
        return false;
    };
    let Ok(day) = value[8..].parse::<u8>() else {
        return false;
    };
    if year == 0 {
        return false;
    }
    let last_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        _ => return false,
    };
    (1..=last_day).contains(&day)
}

#[derive(Deserialize)]
struct Edit {
    version: i32,
    status: Status,
    cancellation_reason: Option<String>,
    #[serde(flatten)]
    fields: Fields,
}

#[derive(Deserialize)]
struct Create {
    parent_id: Option<i64>,
    parent_version: Option<i32>,
    #[serde(flatten)]
    membership: Membership,
    #[serde(flatten)]
    fields: Fields,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TaskKind {
    Standalone,
    Parent,
    Subtask,
    TopLevel,
}

#[derive(Deserialize)]
struct Filters {
    #[serde(default)]
    q: String,
    status: Option<Status>,
    priority: Option<Priority>,
    assignee: Option<String>,
    mine: Option<bool>,
    active: Option<bool>,
    overdue: Option<bool>,
    blocked: Option<bool>,
    kind: Option<TaskKind>,
    project_id: Option<i64>,
    milestone_id: Option<i64>,
    page: Option<i32>,
}

fn decode(value: String) -> Result<Value> {
    serde_json::from_str(&value).map_err(|_| Error::Internal)
}

async fn options(State(auth): State<Arc<Auth>>, _staff: Staff) -> Result<Json<Value>> {
    let value: String = sqlx::query_scalar(
        "SELECT jsonb_build_object('task_relationships', true, 'task_projects', true, 'assignees', COALESCE(
            jsonb_agg(jsonb_build_object('id', id, 'username', username) ORDER BY username, id),
            '[]'::jsonb))::text FROM auth_users WHERE role IN ('admin', 'operator')",
    )
    .fetch_one(&auth.pool)
    .await?;
    Ok(Json(decode(value)?))
}

async fn list(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Query(filters): Query<Filters>,
) -> Result<Json<Value>> {
    let page = filters.page.unwrap_or(1);
    if !(1..=10_000).contains(&page)
        || filters.q.chars().count() > 160
        || filters.q.contains('\0')
        || filters.project_id.is_some_and(|id| id <= 0)
        || filters.milestone_id.is_some_and(|id| id <= 0)
        || (filters.mine == Some(true) && filters.assignee.is_some())
    {
        return Err(Error::Invalid("Invalid task filters."));
    }
    let (assignee, unassigned) = match filters.assignee.as_deref() {
        None if filters.mine == Some(true) => (Some(staff.id), false),
        None => (None, false),
        Some("unassigned") => (None, true),
        Some(value) => {
            let id = value
                .parse::<i64>()
                .ok()
                .filter(|&id| id > 0)
                .ok_or(Error::Invalid("Invalid task assignee filter."))?;
            (Some(id), false)
        }
    };
    let value: String = sqlx::query_scalar(
        "WITH filtered AS (
            SELECT t.id, t.status, t.updated_at, r.parent_id, r.blocked,
                   r.child_count, r.eligible_children, r.done_children, m.project, m.milestone
            FROM tasks t JOIN task_relationship_state r USING (id)
            JOIN task_project_membership m USING (id)
            WHERE ($1 = '' OR strpos(lower(concat_ws(' ', t.title, t.description)), lower($1)) > 0)
            AND ($2::text IS NULL OR t.status = $2)
            AND ($3::text IS NULL OR t.priority = $3)
            AND ($4::bigint IS NULL OR EXISTS (
                SELECT 1 FROM task_assignments a WHERE a.task_id = t.id AND a.user_id = $4))
            AND (NOT $5 OR NOT EXISTS (SELECT 1 FROM task_assignments a WHERE a.task_id = t.id))
            AND ($6::boolean IS NULL OR task_is_overdue(t.status, t.deadline, statement_timestamp()) = $6)
            AND ($9::boolean IS NULL OR r.blocked = $9)
            AND ($10::text IS NULL OR ($10 = 'top_level' AND r.parent_id IS NULL)
                 OR CASE WHEN r.parent_id IS NOT NULL THEN 'subtask'
                                          WHEN r.child_count > 0 THEN 'parent'
                                          ELSE 'standalone' END = $10)
            AND ($11::bigint IS NULL OR m.project_id=$11)
            AND ($12::bigint IS NULL OR m.milestone_id=$12)
            AND ($13::bool IS NULL OR (t.status IN ('open','in_progress','on_hold')) = $13)
        ), paged_window AS (
            SELECT * FROM filtered ORDER BY updated_at DESC, id DESC LIMIT 26 OFFSET $7
        ), page_rows AS (
            SELECT * FROM paged_window ORDER BY updated_at DESC, id DESC LIMIT 25
        )
        SELECT jsonb_build_object(
            'items', COALESCE((SELECT jsonb_agg((to_jsonb(t) - 'description') || jsonb_build_object(
                 'parent_id', p.parent_id, 'blocked', p.blocked, 'child_count', p.child_count,
                 'eligible_children', p.eligible_children, 'done_children', p.done_children,
                 'project', p.project, 'milestone', p.milestone)
                 ORDER BY p.updated_at DESC, p.id DESC)
                 FROM page_rows p JOIN task_display t ON t.id = p.id), '[]'::jsonb),
            'completed_count', (SELECT count(*) FROM filtered WHERE status = 'done' AND parent_id IS NULL),
            'has_next', (SELECT count(*) > 25 FROM paged_window) AND $8::integer < 10000,
            'page', $8::integer
        )::text",
    ).bind(filters.q.trim()).bind(filters.status.map(Status::as_str))
        .bind(filters.priority.map(Priority::as_str)).bind(assignee).bind(unassigned)
        .bind(filters.overdue).bind(i64::from(page - 1) * 25).bind(page)
        .bind(filters.blocked)
        .bind(filters.kind.map(|kind| match kind {
            TaskKind::Standalone => "standalone",
            TaskKind::Parent => "parent",
            TaskKind::Subtask => "subtask",
            TaskKind::TopLevel => "top_level",
        }))
        .bind(filters.project_id).bind(filters.milestone_id)
        .bind(filters.active)
        .fetch_one(&auth.pool).await?;
    Ok(Json(decode(value)?))
}

pub(crate) async fn read_detail(conn: &mut PgConnection, id: i64) -> Result<Json<Value>> {
    let row: String = sqlx::query_scalar(
        "SELECT (to_jsonb(t) || (to_jsonb(r) - 'id' - 'parent_status' - 'active_children') || jsonb_build_object(
            'relationship_state', to_jsonb(r) || jsonb_build_object(
                'project_status', m.project_status, 'milestone_status', m.milestone_status),
            'project', m.project, 'milestone', m.milestone,
            'parent', (SELECT jsonb_build_object('id', p.id, 'title', p.title, 'status', p.status)
                       FROM tasks p WHERE p.id=r.parent_id),
            'children', COALESCE((
                SELECT jsonb_agg(jsonb_build_object('id', c.id, 'title', c.title, 'status', c.status) ORDER BY c.id)
                FROM tasks c WHERE c.parent_id=t.id
            ), '[]'::jsonb),
            'prerequisites', COALESCE((
                SELECT jsonb_agg(jsonb_build_object('id', p.id, 'title', p.title, 'status', p.status) ORDER BY p.id)
                FROM task_dependencies d JOIN tasks p ON p.id=d.prerequisite_id WHERE d.task_id=t.id
            ), '[]'::jsonb),
            'activity', COALESCE((
            SELECT jsonb_agg(to_jsonb(h) || jsonb_build_object('actor', u.username) ORDER BY h.id DESC)
            FROM task_activity h JOIN auth_users u ON u.id = h.actor_id WHERE h.task_id = t.id
        ), '[]'::jsonb)))::text FROM task_display t JOIN task_relationship_state r USING (id)
            JOIN task_project_membership m USING (id) WHERE t.id = $1",
    ).bind(id).fetch_optional(&mut *conn).await?.ok_or(Error::Missing)?;
    let mut task = decode(row)?;
    let status: Status =
        serde_json::from_value(task["status"].clone()).map_err(|_| Error::Internal)?;
    let state: RelationshipState = serde_json::from_value(
        task.as_object_mut()
            .and_then(|object| object.remove("relationship_state"))
            .ok_or(Error::Internal)?,
    )
    .map_err(|_| Error::Internal)?;
    let mut allowed = Vec::new();
    let mut reasons = serde_json::Map::new();
    let maintenance = crate::maintenance::execution::detail(conn, id).await?;
    for &next in status.allowed() {
        if maintenance.is_some()
            && (next == Status::Cancelled || (status == Status::Done && next == Status::Open))
        {
            reasons.insert(
                next.as_str().into(),
                json!("Use the maintenance actions for this task."),
            );
        } else if maintenance.is_some()
            && status != Status::Done
            && next == Status::Done
            && !crate::maintenance::execution::completion_ready(conn, id).await?
        {
            reasons.insert(
                next.as_str().into(),
                json!("Complete required checklist items and enter completion notes."),
            );
        } else if let Some(reason) = state.restriction(status, next) {
            reasons.insert(next.as_str().into(), json!(reason.message()));
        } else {
            allowed.push(next);
        }
    }
    task["allowed_statuses"] = json!(allowed);
    task["transition_reasons"] = Value::Object(reasons);
    task["maintenance"] = json!(maintenance);
    Ok(Json(task))
}

async fn detail(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path(id): Path<i64>,
) -> Result<Json<Value>> {
    read_detail(&mut *auth.pool.acquire().await?, id).await
}

pub(crate) async fn assign(conn: &mut PgConnection, id: i64, assignees: &[i64]) -> Result<()> {
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth_users WHERE id = ANY($1) AND role IN ('admin', 'operator')",
    )
    .bind(assignees)
    .fetch_one(&mut *conn)
    .await?;
    if count != assignees.len() as i64 {
        return Err(Error::Invalid("Choose existing IT staff accounts."));
    }
    sqlx::query("DELETE FROM task_assignments WHERE task_id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    for (slot, &user) in (1i16..).zip(assignees) {
        sqlx::query("INSERT INTO task_assignments(task_id, user_id, slot) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(user)
            .bind(slot)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

pub(crate) async fn record(
    conn: &mut PgConnection,
    id: i64,
    actor: i64,
    event: &str,
    previous: Option<Status>,
    relationship_change: Option<Value>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO task_activity(task_id, actor_id, event, previous_status, snapshot, relationship_change)
         SELECT t.id, $2, $3, $4, (to_jsonb(t) - 'overdue') || jsonb_build_object(
            'parent_id', base.parent_id, 'project_id', m.project_id, 'milestone_id', m.milestone_id), $5
         FROM task_display t JOIN tasks base USING (id) JOIN task_project_membership m USING (id) WHERE t.id = $1",
    )
    .bind(id)
    .bind(actor)
    .bind(event)
    .bind(previous.map(Status::as_str))
    .bind(relationship_change)
    .execute(&mut *conn)
    .await?;
    sqlx::query("INSERT INTO auth_audit(event, actor_id, task_id) VALUES ($1, $2, $3)")
        .bind(format!("task_{event}"))
        .bind(actor)
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

pub(crate) async fn write_transaction<'a>(
    auth: &'a Auth,
    staff: &Staff,
) -> Result<Transaction<'a, Postgres>> {
    let mut tx = auth.pool.begin().await?;
    // Task and Project writes share this lock before taking any row locks.
    sqlx::query("SELECT pg_advisory_xact_lock(484850509, 1)")
        .execute(&mut *tx)
        .await?;
    staff.recheck(&mut tx).await?;
    Ok(tx)
}

pub(crate) struct LockedTask {
    pub(crate) status: Status,
    parent_id: Option<i64>,
    membership: Membership,
}

pub(crate) async fn lock_task(
    conn: &mut PgConnection,
    id: i64,
    version: i32,
) -> Result<LockedTask> {
    let (current, status, parent_id, project_id, milestone_id): (i32, String, Option<i64>, Option<i64>, Option<i64>) =
        sqlx::query_as("SELECT version, status, parent_id, project_id, milestone_id FROM tasks WHERE id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(conn)
            .await?
            .ok_or(Error::Missing)?;
    if version != current {
        return Err(Error::Stale);
    }
    let status = serde_json::from_value(Value::String(status)).map_err(|_| Error::Internal)?;
    Ok(LockedTask {
        status,
        parent_id,
        membership: Membership {
            project_id,
            milestone_id,
        },
    })
}

pub(crate) async fn touch_task(conn: &mut PgConnection, id: i64) -> Result<()> {
    sqlx::query("UPDATE tasks SET version=version+1, updated_at=clock_timestamp() WHERE id=$1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

async fn create(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Json(mut input): Json<Create>,
) -> Result<(StatusCode, Json<Value>)> {
    let fields = &mut input.fields;
    fields.validate()?;
    let membership = input.membership;
    if input.parent_id.is_some() && membership != Membership::default() {
        return Err(Error::Invalid(
            "Subtasks inherit project and milestone membership from their parent.",
        ));
    }
    let mut tx = write_transaction(&auth, &staff).await?;
    membership.check(&mut tx).await?;
    let parent = match (input.parent_id, input.parent_version) {
        (None, None) => None,
        (Some(id), Some(version)) if id > 0 && version > 0 => {
            let parent = lock_task(&mut tx, id, version).await?;
            crate::maintenance::execution::exclude_relationship(&mut tx, id).await?;
            if parent.parent_id.is_some() || !parent.status.is_active() {
                return Err(Error::Invalid(
                    "Add subtasks only to an active top-level task.",
                ));
            }
            Some((id, parent.status))
        }
        _ => {
            return Err(Error::Invalid(
                "A subtask requires a parent and its current version.",
            ));
        }
    };
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO tasks(title, description, priority, deadline, created_by, parent_id, project_id, milestone_id)
         VALUES ($1, $2, $3, $4::text::date, $5, $6, $7, $8) RETURNING id",
    )
    .bind(&fields.title)
    .bind(&fields.description)
    .bind(fields.priority.as_str())
    .bind(&fields.deadline)
    .bind(staff.id)
    .bind(input.parent_id)
    .bind(membership.project_id)
    .bind(membership.milestone_id)
    .fetch_one(&mut *tx)
    .await?;
    assign(&mut tx, id, &fields.assignee_ids).await?;
    let before = Membership::default();
    let change = if before == membership {
        None
    } else {
        let change = projects::membership_change(id, before, membership);
        projects::record_membership(&mut tx, staff.id, before, membership, &change).await?;
        Some(change)
    };
    record(&mut tx, id, staff.id, "created", None, change).await?;
    if let Some((parent_id, status)) = parent {
        touch_task(&mut tx, parent_id).await?;
        record(
            &mut tx,
            parent_id,
            staff.id,
            "subtask_added",
            Some(status),
            Some(json!({ "child_id": id })),
        )
        .await?;
    }
    let task = read_detail(&mut tx, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, task))
}

async fn update(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(mut input): Json<Edit>,
) -> Result<Json<Value>> {
    input.fields.validate()?;
    let reason = input
        .cancellation_reason
        .as_deref()
        .map(str::trim)
        .filter(|reason| !reason.is_empty());
    if input.status == Status::Cancelled
        && reason.is_none_or(|value| value.chars().count() > 1000 || value.contains('\0'))
    {
        return Err(Error::Invalid(
            "Enter a cancellation reason up to 1,000 characters.",
        ));
    }
    if input.status != Status::Cancelled && reason.is_some() {
        return Err(Error::Invalid(
            "A cancellation reason is only valid when cancelling a task.",
        ));
    }
    let mut tx = write_transaction(&auth, &staff).await?;
    let previous = lock_task(&mut tx, id, input.version).await?.status;
    let maintenance = crate::maintenance::execution::is_maintenance(&mut tx, id).await?;
    if maintenance
        && (input.status == Status::Cancelled
            || (previous == Status::Done && input.status == Status::Open))
    {
        return Err(Error::Invalid(
            "Use the maintenance actions to skip or reopen this occurrence.",
        ));
    }
    if !previous.allowed().contains(&input.status) {
        return Err(Error::Invalid(
            "This task status transition is unavailable.",
        ));
    }
    if previous != input.status
        && let Some(reason) = RelationshipState::read(&mut tx, id)
            .await?
            .restriction(previous, input.status)
    {
        return Err(relationships::transition_error(&mut tx, id, reason).await?);
    }
    let fields = input.fields;
    if maintenance {
        let unchanged = sqlx::query_scalar::<_, bool>(
            "SELECT title=$2 AND description=$3 AND priority=$4
            AND deadline IS NOT DISTINCT FROM $5::text::date
            AND ARRAY(SELECT user_id FROM task_assignments WHERE task_id=$1 ORDER BY user_id)
                = ARRAY(SELECT unnest($6::bigint[]) ORDER BY 1) FROM tasks WHERE id=$1",
        )
        .bind(id)
        .bind(&fields.title)
        .bind(&fields.description)
        .bind(fields.priority.as_str())
        .bind(&fields.deadline)
        .bind(&fields.assignee_ids)
        .fetch_one(&mut *tx)
        .await?;
        if !unchanged {
            return Err(Error::Invalid(
                "Generated task details and assignments are snapshots. Reschedule through maintenance actions.",
            ));
        }
        if input.status == Status::Done
            && previous != Status::Done
            && !crate::maintenance::execution::completion_ready(&mut tx, id).await?
        {
            return Err(Error::Invalid(
                "Complete required checklist items and enter completion notes before marking this task Done.",
            ));
        }
    }
    sqlx::query(
        "UPDATE tasks SET title=$2, description=$3, priority=$4, deadline=$5::text::date,
         status=$6, cancellation_reason=$7, version=version+1, updated_at=clock_timestamp(),
         completed_by=CASE WHEN $6='done' THEN COALESCE(completed_by,$8) END,
         completed_at=CASE WHEN $6='done' THEN COALESCE(completed_at,clock_timestamp()) END
         WHERE id=$1",
    )
    .bind(id)
    .bind(fields.title)
    .bind(fields.description)
    .bind(fields.priority.as_str())
    .bind(fields.deadline)
    .bind(input.status.as_str())
    .bind(reason)
    .bind(staff.id)
    .execute(&mut *tx)
    .await?;
    if maintenance {
        if previous != Status::Done && input.status == Status::Done {
            crate::maintenance::execution::record_completion(&mut tx, id, staff.id).await?;
        }
    } else {
        assign(&mut tx, id, &fields.assignee_ids).await?;
    }
    record(
        &mut tx,
        id,
        staff.id,
        previous.change_event(input.status),
        Some(previous),
        None,
    )
    .await?;
    let task = read_detail(&mut tx, id).await?;
    tx.commit().await?;
    Ok(task)
}

#[derive(Deserialize)]
struct MembershipEdit {
    version: i32,
    membership: Membership,
}

async fn update_membership(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(input): Json<MembershipEdit>,
) -> Result<Json<Value>> {
    let mut tx = write_transaction(&auth, &staff).await?;
    let task = lock_task(&mut tx, id, input.version).await?;
    crate::maintenance::execution::exclude_relationship(&mut tx, id).await?;
    if task.parent_id.is_some() || !task.status.is_active() {
        return Err(Error::Invalid(
            "Only active top-level tasks can change project membership.",
        ));
    }
    let next = input.membership;
    if task.membership != next {
        task.membership.check(&mut tx).await?;
        next.check(&mut tx).await?;
        sqlx::query("UPDATE tasks SET project_id=$2, milestone_id=$3, version=version+1, updated_at=clock_timestamp() WHERE id=$1")
            .bind(id).bind(next.project_id).bind(next.milestone_id).execute(&mut *tx).await?;
        let change = projects::membership_change(id, task.membership, next);
        projects::record_membership(&mut tx, staff.id, task.membership, next, &change).await?;
        record(
            &mut tx,
            id,
            staff.id,
            "membership_changed",
            Some(task.status),
            Some(change),
        )
        .await?;
    }
    let result = read_detail(&mut tx, id).await?;
    tx.commit().await?;
    Ok(result)
}
