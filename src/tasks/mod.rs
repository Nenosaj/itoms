use crate::auth::{self, Auth, Staff};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use std::sync::Arc;

#[cfg(test)]
mod tests;

type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
enum Error {
    Auth(auth::Error),
    Invalid(&'static str),
    Missing,
    Stale,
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
            Self::Missing => (StatusCode::NOT_FOUND, "Task not found."),
            Self::Stale => (
                StatusCode::CONFLICT,
                "This task changed. Reload it before saving.",
            ),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Task service unavailable.",
            ),
        };
        (status, Json(json!({ "error": error }))).into_response()
    }
}

pub(crate) fn routes() -> Router<Arc<Auth>> {
    Router::new()
        .route("/api/tasks", get(list).post(create))
        .route("/api/tasks/options", get(options))
        .route("/api/tasks/{id}", get(detail).put(update))
        .layer(DefaultBodyLimit::max(128 * 1024))
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Status {
    Open,
    InProgress,
    OnHold,
    Done,
    Cancelled,
}

impl Status {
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
enum Priority {
    Low,
    Medium,
    High,
    Urgent,
}

impl Priority {
    fn as_str(self) -> &'static str {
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

fn valid_date(value: &str) -> bool {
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
struct Filters {
    #[serde(default)]
    q: String,
    status: Option<Status>,
    priority: Option<Priority>,
    assignee: Option<String>,
    overdue: Option<bool>,
    page: Option<i32>,
}

fn decode(value: String) -> Result<Value> {
    serde_json::from_str(&value).map_err(|_| Error::Internal)
}

async fn options(State(auth): State<Arc<Auth>>, _staff: Staff) -> Result<Json<Value>> {
    let value: String = sqlx::query_scalar(
        "SELECT jsonb_build_object('assignees', COALESCE(
            jsonb_agg(jsonb_build_object('id', id, 'username', username) ORDER BY username, id),
            '[]'::jsonb))::text FROM auth_users WHERE role IN ('admin', 'operator')",
    )
    .fetch_one(&auth.pool)
    .await?;
    Ok(Json(decode(value)?))
}

async fn list(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Query(filters): Query<Filters>,
) -> Result<Json<Value>> {
    let page = filters.page.unwrap_or(1);
    if !(1..=10_000).contains(&page) || filters.q.chars().count() > 160 || filters.q.contains('\0')
    {
        return Err(Error::Invalid("Invalid task filters."));
    }
    let (assignee, unassigned) = match filters.assignee.as_deref() {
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
            SELECT t.id, t.status, t.updated_at FROM tasks t
            WHERE ($1 = '' OR strpos(lower(concat_ws(' ', t.title, t.description)), lower($1)) > 0)
            AND ($2::text IS NULL OR t.status = $2)
            AND ($3::text IS NULL OR t.priority = $3)
            AND ($4::bigint IS NULL OR EXISTS (
                SELECT 1 FROM task_assignments a WHERE a.task_id = t.id AND a.user_id = $4))
            AND (NOT $5 OR NOT EXISTS (SELECT 1 FROM task_assignments a WHERE a.task_id = t.id))
            AND ($6::boolean IS NULL OR task_is_overdue(t.status, t.deadline, statement_timestamp()) = $6)
        ), paged_window AS (
            SELECT id, updated_at FROM filtered ORDER BY updated_at DESC, id DESC LIMIT 26 OFFSET $7
        ), page_rows AS (
            SELECT id, updated_at FROM paged_window ORDER BY updated_at DESC, id DESC LIMIT 25
        )
        SELECT jsonb_build_object(
            'items', COALESCE((SELECT jsonb_agg(to_jsonb(t) - 'description' ORDER BY p.updated_at DESC, p.id DESC)
                 FROM page_rows p JOIN task_display t ON t.id = p.id), '[]'::jsonb),
            'completed_count', (SELECT count(*) FROM filtered WHERE status = 'done'),
            'has_next', (SELECT count(*) > 25 FROM paged_window) AND $8::integer < 10000,
            'page', $8::integer
        )::text",
    ).bind(filters.q.trim()).bind(filters.status.map(Status::as_str))
        .bind(filters.priority.map(Priority::as_str)).bind(assignee).bind(unassigned)
        .bind(filters.overdue).bind(i64::from(page - 1) * 25).bind(page)
        .fetch_one(&auth.pool).await?;
    Ok(Json(decode(value)?))
}

async fn read_detail(conn: &mut PgConnection, id: i64) -> Result<Json<Value>> {
    let row: String = sqlx::query_scalar(
        "SELECT (to_jsonb(t) || jsonb_build_object('activity', COALESCE((
            SELECT jsonb_agg(to_jsonb(h) || jsonb_build_object('actor', u.username) ORDER BY h.id DESC)
            FROM task_activity h JOIN auth_users u ON u.id = h.actor_id WHERE h.task_id = t.id
        ), '[]'::jsonb)))::text FROM task_display t WHERE t.id = $1",
    ).bind(id).fetch_optional(conn).await?.ok_or(Error::Missing)?;
    let mut task = decode(row)?;
    let status: Status =
        serde_json::from_value(task["status"].clone()).map_err(|_| Error::Internal)?;
    task["allowed_statuses"] = json!(status.allowed());
    Ok(Json(task))
}

async fn detail(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path(id): Path<i64>,
) -> Result<Json<Value>> {
    read_detail(&mut *auth.pool.acquire().await?, id).await
}

async fn assign(conn: &mut PgConnection, id: i64, assignees: &[i64]) -> Result<()> {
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

async fn record(
    conn: &mut PgConnection,
    id: i64,
    actor: i64,
    event: &str,
    previous: Option<Status>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO task_activity(task_id, actor_id, event, previous_status, snapshot)
         SELECT t.id, $2, $3, $4, to_jsonb(t) - 'overdue' FROM task_display t WHERE t.id = $1",
    )
    .bind(id)
    .bind(actor)
    .bind(event)
    .bind(previous.map(Status::as_str))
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

async fn create(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Json(mut fields): Json<Fields>,
) -> Result<(StatusCode, Json<Value>)> {
    fields.validate()?;
    let mut tx = auth.pool.begin().await?;
    staff.recheck(&mut tx).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO tasks(title, description, priority, deadline, created_by)
         VALUES ($1, $2, $3, $4::text::date, $5) RETURNING id",
    )
    .bind(fields.title)
    .bind(fields.description)
    .bind(fields.priority.as_str())
    .bind(fields.deadline)
    .bind(staff.id)
    .fetch_one(&mut *tx)
    .await?;
    assign(&mut tx, id, &fields.assignee_ids).await?;
    record(&mut tx, id, staff.id, "created", None).await?;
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
    let mut tx = auth.pool.begin().await?;
    staff.recheck(&mut tx).await?;
    let (version, old_status): (i32, String) =
        sqlx::query_as("SELECT version, status FROM tasks WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Error::Missing)?;
    if input.version != version {
        return Err(Error::Stale);
    }
    let previous: Status =
        serde_json::from_value(Value::String(old_status)).map_err(|_| Error::Internal)?;
    if !previous.allowed().contains(&input.status) {
        return Err(Error::Invalid(
            "This task status transition is unavailable.",
        ));
    }
    let fields = input.fields;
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
    assign(&mut tx, id, &fields.assignee_ids).await?;
    record(
        &mut tx,
        id,
        staff.id,
        previous.change_event(input.status),
        Some(previous),
    )
    .await?;
    let task = read_detail(&mut tx, id).await?;
    tx.commit().await?;
    Ok(task)
}
