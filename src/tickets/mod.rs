use crate::auth::{self, Auth, Staff};
use axum::{
    Json, Router,
    body::{Body, Bytes, to_bytes},
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use std::sync::Arc;

const FILE_LIMIT: usize = 25 * 1024 * 1024;
static FILE_TRANSFERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

type Result<T> = std::result::Result<T, Error>;

pub(crate) enum Error {
    Auth(auth::Error),
    Invalid(&'static str),
    Missing,
    Stale,
    TooLarge,
    Busy,
    Internal,
}

impl From<sqlx::Error> for Error {
    fn from(_: sqlx::Error) -> Self {
        Self::Internal
    }
}

impl From<auth::Error> for Error {
    fn from(error: auth::Error) -> Self {
        Self::Auth(error)
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, error) = match self {
            Self::Auth(error) => return error.into_response(),
            Self::Invalid(error) => (StatusCode::BAD_REQUEST, error),
            Self::Missing => (StatusCode::NOT_FOUND, "Ticket or attachment not found."),
            Self::Stale => (
                StatusCode::CONFLICT,
                "This ticket changed. Reload it before saving.",
            ),
            Self::TooLarge => (
                StatusCode::PAYLOAD_TOO_LARGE,
                "Attachments may be up to 25 MB.",
            ),
            Self::Busy => (
                StatusCode::SERVICE_UNAVAILABLE,
                "Attachment transfers are busy. Try again.",
            ),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Ticket service unavailable.",
            ),
        };
        (status, Json(json!({ "error": error }))).into_response()
    }
}

pub(crate) fn routes() -> Router<Arc<Auth>> {
    Router::new()
        .route("/api/tickets", get(list).post(create))
        .route("/api/tickets/options", get(options))
        .route("/api/tickets/{id}", get(detail).put(update))
        .route("/api/tickets/{id}/updates", post(add_update))
        .route("/api/tickets/{id}/attachments", post(upload))
        .route("/api/tickets/{id}/attachments/{attachment}", get(download))
        .layer(DefaultBodyLimit::max(96 * 1024))
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Open,
    InProgress,
    Pending,
    Resolved,
    Closed,
    Reopened,
    Cancelled,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::InProgress => "in_progress",
            Self::Pending => "pending",
            Self::Resolved => "resolved",
            Self::Closed => "closed",
            Self::Reopened => "reopened",
            Self::Cancelled => "cancelled",
        }
    }

    fn allowed_from(self, previous: &str) -> bool {
        if self.as_str() == previous {
            return true;
        }
        match previous {
            "open" | "in_progress" | "pending" | "reopened" => {
                matches!(
                    self,
                    Self::InProgress | Self::Pending | Self::Resolved | Self::Cancelled
                )
            }
            "resolved" => matches!(self, Self::Closed | Self::Reopened),
            "closed" | "cancelled" => self == Self::Reopened,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Incident,
    ServiceRequest,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Incident => "incident",
            Self::ServiceRequest => "service_request",
        }
    }
}

#[derive(Deserialize)]
struct Fields {
    title: String,
    description: String,
    kind: Kind,
    requester: String,
    department: String,
    category: String,
    asset_reference: Option<String>,
    impact: Option<i16>,
    urgency: Option<i16>,
    priority_override: Option<i16>,
    override_reason: Option<String>,
    #[serde(default)]
    assignee_ids: Vec<i64>,
    pending_reason: Option<String>,
    resolution_notes: Option<String>,
}

#[derive(Deserialize)]
struct Create {
    quick: bool,
    #[serde(flatten)]
    fields: Fields,
}

#[derive(Deserialize)]
struct Edit {
    version: i32,
    status: Status,
    #[serde(flatten)]
    fields: Fields,
}

fn required(value: &mut String, max: usize, error: &'static str) -> Result<()> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > max || trimmed.contains('\0') {
        return Err(Error::Invalid(error));
    }
    *value = trimmed.to_owned();
    Ok(())
}

fn optional(value: &mut Option<String>, max: usize, error: &'static str) -> Result<()> {
    if value.as_ref().is_some_and(|text| text.trim().is_empty()) {
        *value = None;
    }
    if let Some(text) = value {
        required(text, max, error)?;
    }
    Ok(())
}

impl Fields {
    fn validate(&mut self, quick: bool, status: Status) -> Result<()> {
        required(
            &mut self.title,
            160,
            "Enter a title of up to 160 characters.",
        )?;
        required(
            &mut self.description,
            8000,
            "Enter a description of up to 8,000 characters.",
        )?;
        required(
            &mut self.requester,
            120,
            "Enter a requester name of up to 120 characters.",
        )?;
        required(
            &mut self.department,
            120,
            "Enter a department of up to 120 characters.",
        )?;
        required(&mut self.category, 64, "Select a ticket category.")?;
        optional(
            &mut self.asset_reference,
            300,
            "Asset references may be up to 300 characters.",
        )?;
        match (self.impact, self.urgency) {
            (Some(1..=3), Some(1..=3)) => {}
            (None, None) if quick => {}
            _ => return Err(Error::Invalid("Select both impact and urgency.")),
        }
        optional(
            &mut self.override_reason,
            1000,
            "Priority justification may be up to 1,000 characters.",
        )?;
        match (self.priority_override, self.override_reason.as_ref()) {
            (None, None) | (Some(1..=4), Some(_)) => {}
            _ => {
                return Err(Error::Invalid(
                    "Select a priority and give a reason for the override.",
                ));
            }
        }
        let assignees = &self.assignee_ids;
        if assignees.len() > 2
            || assignees.iter().any(|&id| id <= 0)
            || matches!(assignees.as_slice(), [a, b] if a == b)
        {
            return Err(Error::Invalid("Choose up to two distinct assignees."));
        }
        if status == Status::Pending {
            optional(
                &mut self.pending_reason,
                1000,
                "Pending reasons may be up to 1,000 characters.",
            )?;
            if self.pending_reason.is_none() {
                return Err(Error::Invalid("Provide a reason for the pending status."));
            }
        } else {
            self.pending_reason = None;
        }
        if matches!(status, Status::Resolved | Status::Closed) {
            optional(
                &mut self.resolution_notes,
                4000,
                "Resolution notes may be up to 4,000 characters.",
            )?;
            if self.resolution_notes.is_none() {
                return Err(Error::Invalid("Describe the resolution."));
            }
        } else {
            self.resolution_notes = None;
        }
        Ok(())
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Sort {
    #[default]
    Updated,
    Newest,
    Oldest,
    Priority,
}

#[derive(Deserialize)]
struct Filters {
    #[serde(default)]
    q: String,
    status: Option<Status>,
    kind: Option<Kind>,
    category: Option<String>,
    priority: Option<i16>,
    assignee: Option<i64>,
    mine: Option<bool>,
    active: Option<bool>,
    #[serde(default)]
    sort: Sort,
    page: Option<i32>,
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
        || filters
            .category
            .as_ref()
            .is_some_and(|name| name.len() > 64 || name.contains('\0'))
        || filters
            .priority
            .is_some_and(|value| !(1..=4).contains(&value))
        || filters.assignee.is_some_and(|value| value <= 0)
        || (filters.mine == Some(true) && filters.assignee.is_some())
    {
        return Err(Error::Invalid("Invalid ticket filters."));
    }
    let order = match filters.sort {
        Sort::Updated => "t.updated_at DESC, t.id DESC",
        Sort::Newest => "t.id DESC",
        Sort::Oldest => "t.id ASC",
        Sort::Priority => "t.priority ASC, t.id DESC",
    };
    let query = format!(
        "SELECT to_jsonb(t)::text FROM ticket_display t
         WHERE ($1 = '' OR strpos(lower(concat_ws(' ', t.reference, t.title, t.description,
             t.requester, t.department, t.category, t.asset_reference)), lower($1)) > 0)
         AND ($2::text IS NULL OR t.status = $2)
         AND ($3::text IS NULL OR t.kind = $3)
         AND ($4::text IS NULL OR t.category = $4)
         AND ($5::smallint IS NULL OR t.priority = $5)
         AND ($6::bigint IS NULL OR EXISTS (
            SELECT 1 FROM ticket_assignments a WHERE a.ticket_id = t.id AND a.user_id = $6
         ))
         AND ($8::bool IS NULL OR (t.status IN ('open','in_progress','pending','reopened')) = $8)
         ORDER BY {order} LIMIT 26 OFFSET $7"
    );
    let mut rows = sqlx::query_scalar::<_, String>(&query)
        .bind(filters.q.trim())
        .bind(filters.status.map(Status::as_str))
        .bind(filters.kind.map(Kind::as_str))
        .bind(filters.category)
        .bind(filters.priority)
        .bind(if filters.mine == Some(true) {
            Some(staff.id)
        } else {
            filters.assignee
        })
        .bind(i64::from(page - 1) * 25)
        .bind(filters.active)
        .fetch_all(&auth.pool)
        .await?;
    let has_next = rows.len() > 25 && page < 10_000;
    rows.truncate(25);
    let items = rows.into_iter().map(parse).collect::<Result<Vec<_>>>()?;
    Ok(Json(
        json!({ "items": items, "page": page, "has_next": has_next }),
    ))
}

async fn options(State(auth): State<Arc<Auth>>, _staff: Staff) -> Result<Json<Value>> {
    let row: String = sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'categories', (SELECT jsonb_agg(name ORDER BY name) FROM ticket_categories),
            'assignees', coalesce((SELECT jsonb_agg(jsonb_build_object('id', id, 'username', username)
                ORDER BY username) FROM auth_users WHERE role IN ('admin', 'operator')), '[]'::jsonb)
        )::text",
    ).fetch_one(&auth.pool).await?;
    Ok(Json(parse(row)?))
}

fn parse(row: String) -> Result<Value> {
    serde_json::from_str(&row).map_err(|_| Error::Internal)
}

async fn get_ticket(pool: &PgPool, id: i64) -> Result<Json<Value>> {
    let row: String = sqlx::query_scalar(
        "SELECT (to_jsonb(t) || jsonb_build_object(
            'activity', coalesce((SELECT jsonb_agg(to_jsonb(h) || jsonb_build_object('actor', u.username)
                ORDER BY h.id DESC) FROM ticket_activity h JOIN auth_users u ON u.id = h.actor_id
                WHERE h.ticket_id = t.id), '[]'::jsonb),
            'attachments', coalesce((SELECT jsonb_agg(jsonb_build_object('id', a.id, 'filename', a.filename,
                'size', a.size, 'created_at', a.created_at, 'actor', u.username) ORDER BY a.id)
                FROM ticket_attachments a JOIN auth_users u ON u.id = a.actor_id WHERE a.ticket_id = t.id),
                '[]'::jsonb)
        ))::text FROM ticket_display t WHERE id = $1",
    ).bind(id).fetch_optional(pool).await?.ok_or(Error::Missing)?;
    Ok(Json(parse(row)?))
}

async fn detail(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path(id): Path<i64>,
) -> Result<Json<Value>> {
    get_ticket(&auth.pool, id).await
}

async fn validate_references(conn: &mut PgConnection, fields: &Fields) -> Result<()> {
    let category: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT FROM ticket_categories WHERE name = $1)")
            .bind(&fields.category)
            .fetch_one(&mut *conn)
            .await?;
    if !category {
        return Err(Error::Invalid("Select an existing ticket category."));
    }
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth_users WHERE id = ANY($1) AND role IN ('admin', 'operator')",
    )
    .bind(&fields.assignee_ids)
    .fetch_one(conn)
    .await?;
    if count != fields.assignee_ids.len() as i64 {
        return Err(Error::Invalid("Select existing IT staff accounts."));
    }
    Ok(())
}

async fn set_assignees(conn: &mut PgConnection, id: i64, assignees: &[i64]) -> Result<()> {
    sqlx::query("DELETE FROM ticket_assignments WHERE ticket_id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    for (slot, &user) in (1i16..).zip(assignees) {
        sqlx::query("INSERT INTO ticket_assignments(ticket_id, user_id, slot) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(user)
            .bind(slot)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

async fn activity(
    conn: &mut PgConnection,
    id: i64,
    actor: i64,
    kind: &str,
    note: Option<&str>,
    snapshot: bool,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO ticket_activity(ticket_id, actor_id, kind, note, snapshot)
         VALUES ($1, $2, $3, $4, CASE WHEN $5 THEN (
            SELECT to_jsonb(t) FROM ticket_display t WHERE id = $1
         ) END)",
    )
    .bind(id)
    .bind(actor)
    .bind(kind)
    .bind(note)
    .bind(snapshot)
    .execute(conn)
    .await?;
    Ok(())
}

async fn audit(conn: &mut PgConnection, event: &str, staff: &Staff, ticket_id: i64) -> Result<()> {
    sqlx::query("INSERT INTO auth_audit(event, actor_id, ticket_id) VALUES ($1, $2, $3)")
        .bind(event)
        .bind(staff.id)
        .bind(ticket_id)
        .execute(conn)
        .await?;
    Ok(())
}

async fn create(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Json(mut input): Json<Create>,
) -> Result<(StatusCode, Json<Value>)> {
    let status = if input.quick {
        Status::Resolved
    } else {
        Status::Open
    };
    let fields = &mut input.fields;
    fields.validate(input.quick, status)?;
    let mut tx = auth.pool.begin().await?;
    staff.recheck(&mut tx).await?;
    validate_references(&mut tx, fields).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO tickets(created_by, quick, title, description, kind, requester, department,
            category, asset_reference, impact, urgency, priority_override, override_reason,
            status, resolution_notes)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15) RETURNING id",
    )
    .bind(staff.id)
    .bind(input.quick)
    .bind(&fields.title)
    .bind(&fields.description)
    .bind(fields.kind.as_str())
    .bind(&fields.requester)
    .bind(&fields.department)
    .bind(&fields.category)
    .bind(&fields.asset_reference)
    .bind(fields.impact)
    .bind(fields.urgency)
    .bind(fields.priority_override)
    .bind(&fields.override_reason)
    .bind(status.as_str())
    .bind(&fields.resolution_notes)
    .fetch_one(&mut *tx)
    .await?;
    set_assignees(&mut tx, id, &fields.assignee_ids).await?;
    activity(&mut tx, id, staff.id, "created", None, true).await?;
    if status == Status::Resolved {
        activity(
            &mut tx,
            id,
            staff.id,
            "resolved",
            fields.resolution_notes.as_deref(),
            false,
        )
        .await?;
    }
    audit(&mut tx, "ticket_created", &staff, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, get_ticket(&auth.pool, id).await?))
}

async fn update(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(mut input): Json<Edit>,
) -> Result<Json<Value>> {
    let mut tx = auth.pool.begin().await?;
    staff.recheck(&mut tx).await?;
    let (version, quick, old): (i32, bool, String) =
        sqlx::query_as("SELECT version, quick, status FROM tickets WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Error::Missing)?;
    if input.version != version {
        return Err(Error::Stale);
    }
    if !input.status.allowed_from(&old) {
        return Err(Error::Invalid("This status transition is unavailable."));
    }
    let fields = &mut input.fields;
    fields.validate(quick, input.status)?;
    validate_references(&mut tx, fields).await?;
    sqlx::query(
        "UPDATE tickets SET title=$2, description=$3, kind=$4, requester=$5, department=$6,
            category=$7, asset_reference=$8, impact=$9, urgency=$10, priority_override=$11,
            override_reason=$12, status=$13, pending_reason=$14, resolution_notes=$15,
            version=version+1, updated_at=clock_timestamp() WHERE id=$1",
    )
    .bind(id)
    .bind(&fields.title)
    .bind(&fields.description)
    .bind(fields.kind.as_str())
    .bind(&fields.requester)
    .bind(&fields.department)
    .bind(&fields.category)
    .bind(&fields.asset_reference)
    .bind(fields.impact)
    .bind(fields.urgency)
    .bind(fields.priority_override)
    .bind(&fields.override_reason)
    .bind(input.status.as_str())
    .bind(&fields.pending_reason)
    .bind(&fields.resolution_notes)
    .execute(&mut *tx)
    .await?;
    set_assignees(&mut tx, id, &fields.assignee_ids).await?;
    activity(&mut tx, id, staff.id, "updated", None, true).await?;
    if input.status == Status::Resolved && old != "resolved" {
        activity(
            &mut tx,
            id,
            staff.id,
            "resolved",
            fields.resolution_notes.as_deref(),
            false,
        )
        .await?;
    }
    audit(&mut tx, "ticket_updated", &staff, id).await?;
    tx.commit().await?;
    get_ticket(&auth.pool, id).await
}

#[derive(Deserialize)]
struct Note {
    kind: NoteKind,
    note: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum NoteKind {
    Comment,
    WorkUpdate,
}

async fn touch(conn: &mut PgConnection, id: i64) -> Result<()> {
    let updated = sqlx::query("UPDATE tickets SET updated_at = clock_timestamp() WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::Missing);
    }
    Ok(())
}

async fn add_update(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(mut input): Json<Note>,
) -> Result<Json<Value>> {
    required(
        &mut input.note,
        4000,
        "Enter an update of up to 4,000 characters.",
    )?;
    let kind = match input.kind {
        NoteKind::Comment => "comment",
        NoteKind::WorkUpdate => "work_update",
    };
    let mut tx = auth.pool.begin().await?;
    staff.recheck(&mut tx).await?;
    touch(&mut tx, id).await?;
    activity(&mut tx, id, staff.id, kind, Some(&input.note), false).await?;
    audit(&mut tx, "ticket_note_added", &staff, id).await?;
    tx.commit().await?;
    get_ticket(&auth.pool, id).await
}

#[derive(Deserialize)]
struct UploadName {
    name: String,
}

fn allowed_file(name: &str, bytes: &[u8]) -> bool {
    if name.is_empty()
        || name.len() > 120
        || name.starts_with('.')
        || name.ends_with(' ')
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" ._-()".contains(&b))
        || bytes.is_empty()
    {
        return false;
    }
    match name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("pdf") => bytes.starts_with(b"%PDF-"),
        Some("png") => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        Some("jpg" | "jpeg") => bytes.starts_with(b"\xff\xd8\xff"),
        Some("txt" | "log" | "csv") => {
            std::str::from_utf8(bytes).is_ok()
                && bytes.iter().all(|&b| b >= 32 || b"\t\r\n".contains(&b))
        }
        _ => false,
    }
}

async fn upload(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Query(input): Query<UploadName>,
    request: Request,
) -> Result<(StatusCode, Json<Value>)> {
    let (_permit, bytes) = read_attachment(&input.name, request).await?;
    let mut tx = auth.pool.begin().await?;
    staff.recheck(&mut tx).await?;
    touch(&mut tx, id).await?;
    sqlx::query("INSERT INTO ticket_attachments(ticket_id, actor_id, filename, file_bytes) VALUES ($1,$2,$3,$4)")
        .bind(id).bind(staff.id).bind(&input.name).bind(bytes.as_ref()).execute(&mut *tx).await?;
    activity(
        &mut tx,
        id,
        staff.id,
        "attachment",
        Some(&input.name),
        false,
    )
    .await?;
    audit(&mut tx, "ticket_attachment_added", &staff, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, get_ticket(&auth.pool, id).await?))
}

pub(crate) fn transfer_slot() -> Result<tokio::sync::SemaphorePermit<'static>> {
    FILE_TRANSFERS.try_acquire().map_err(|_| Error::Busy)
}

pub(crate) async fn read_attachment(
    name: &str,
    request: Request,
) -> Result<(tokio::sync::SemaphorePermit<'static>, Bytes)> {
    let permit = transfer_slot()?;
    let bytes = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        to_bytes(request.into_body(), FILE_LIMIT),
    )
    .await
    .map_err(|_| Error::Invalid("Upload timed out."))?
    .map_err(|error| {
        if std::error::Error::source(&error)
            .is_some_and(|cause| cause.is::<http_body_util::LengthLimitError>())
        {
            Error::TooLarge
        } else {
            Error::Invalid("The upload could not be read.")
        }
    })?;
    if !allowed_file(name, &bytes) {
        return Err(Error::Invalid(
            "Use a safe filename and a matching PDF, PNG, JPEG, TXT, LOG or CSV file.",
        ));
    }
    Ok((permit, bytes))
}

async fn download(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path((id, attachment)): Path<(i64, i64)>,
) -> Result<Response> {
    let permit = transfer_slot()?;
    let (name, bytes): (String, Vec<u8>) = sqlx::query_as(
        "SELECT filename, file_bytes FROM ticket_attachments WHERE ticket_id = $1 AND id = $2",
    )
    .bind(id)
    .bind(attachment)
    .fetch_optional(&auth.pool)
    .await?
    .ok_or(Error::Missing)?;
    attachment_response(name, bytes, permit)
}

pub(crate) fn attachment_response(
    name: String,
    bytes: Vec<u8>,
    permit: tokio::sync::SemaphorePermit<'static>,
) -> Result<Response> {
    let disposition = HeaderValue::from_str(&format!("attachment; filename=\"{name}\""))
        .map_err(|_| Error::Internal)?;
    // Hold the transfer slot while the response body is buffered for the client.
    let body = Body::from(Bytes::from_owner(FileBytes {
        bytes,
        _permit: permit,
    }));
    let mut response = Response::new(body);
    response
        .headers_mut()
        .insert(header::CONTENT_DISPOSITION, disposition);
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(response)
}

struct FileBytes {
    bytes: Vec<u8>,
    _permit: tokio::sync::SemaphorePermit<'static>,
}

impl AsRef<[u8]> for FileBytes {
    fn as_ref(&self) -> &[u8] {
        &self.bytes
    }
}
