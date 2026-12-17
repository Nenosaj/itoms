use crate::{
    auth::{self, Auth, Staff},
    tickets,
};
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use std::sync::Arc;

mod change;
mod problem;

#[derive(Debug)]
pub(crate) enum Error {
    Auth(auth::Error),
    Invalid(&'static str),
    Forbidden,
    Missing,
    Stale,
    Internal,
}
type Result<T> = std::result::Result<T, Error>;

impl From<auth::Error> for Error {
    fn from(value: auth::Error) -> Self {
        Self::Auth(value)
    }
}
impl From<sqlx::Error> for Error {
    fn from(_: sqlx::Error) -> Self {
        Self::Internal
    }
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::Auth(error) => return error.into_response(),
            Self::Invalid(message) => (StatusCode::BAD_REQUEST, message),
            Self::Forbidden => (
                StatusCode::FORBIDDEN,
                "An independent staff member must perform this review or implementation action.",
            ),
            Self::Missing => (
                StatusCode::NOT_FOUND,
                "Service record or related item not found.",
            ),
            Self::Stale => (
                StatusCode::CONFLICT,
                "This record changed. Reload it before saving.",
            ),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Service management is unavailable.",
            ),
        };
        (status, Json(json!({"error":message}))).into_response()
    }
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Problem,
    Change,
    Ticket,
    Task,
    Project,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Self::Problem => "problem",
            Self::Change => "change",
            Self::Ticket => "ticket",
            Self::Task => "task",
            Self::Project => "project",
        }
    }
    fn table(self) -> &'static str {
        match self {
            Self::Problem => "problems",
            Self::Change => "changes",
            Self::Ticket => "tickets",
            Self::Task => "tasks",
            Self::Project => "projects",
        }
    }
    fn column(self) -> &'static str {
        match self {
            Self::Problem => "problem_id",
            Self::Change => "change_id",
            Self::Ticket => "ticket_id",
            Self::Task => "task_id",
            Self::Project => "project_id",
        }
    }
    fn ids(self, id: i64) -> (Option<i64>, Option<i64>) {
        (
            (self == Self::Problem).then_some(id),
            (self == Self::Change).then_some(id),
        )
    }
}

// A Change can contain nine 8,000-character fields. A JSON-escaped
// supplementary Unicode scalar occupies 12 bytes as a surrogate pair.
const RECORD_JSON_LIMIT: usize = 12 * (9 * 8_000 + 160 + 200) + 4 * 1024;

pub(crate) fn routes() -> Router<Arc<Auth>> {
    Router::new()
        .nest(
            "/api/problems",
            common(Kind::Problem)
                .route(
                    "/",
                    post(problem::create).layer(DefaultBodyLimit::max(RECORD_JSON_LIMIT)),
                )
                .route(
                    "/{id}",
                    put(problem::update).layer(DefaultBodyLimit::max(RECORD_JSON_LIMIT)),
                ),
        )
        .nest(
            "/api/changes",
            common(Kind::Change)
                .route(
                    "/",
                    post(change::create).layer(DefaultBodyLimit::max(RECORD_JSON_LIMIT)),
                )
                .route(
                    "/{id}",
                    put(change::update).layer(DefaultBodyLimit::max(RECORD_JSON_LIMIT)),
                )
                .route("/{id}/reviews", post(change::review)),
        )
        .route("/api/service-links/{kind}/{id}", get(source_links))
        .layer(DefaultBodyLimit::max(96 * 1024))
}

fn common(kind: Kind) -> Router<Arc<Auth>> {
    Router::new()
        .route("/", get(list))
        .route("/{id}", get(detail))
        .route("/{id}/links", put(link))
        .route("/{id}/history", get(history))
        .route("/{id}/evidence", post(upload))
        .route("/{id}/evidence/{attachment}", get(download))
        .layer(Extension(kind))
}

#[derive(Deserialize)]
struct Filters {
    #[serde(default)]
    q: String,
    status: Option<String>,
    priority: Option<String>,
    change_type: Option<String>,
    mine: Option<bool>,
    assignee: Option<i64>,
    page: Option<i64>,
    active: Option<bool>,
    review: Option<bool>,
    upcoming: Option<bool>,
    eligible: Option<bool>,
}

async fn list(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Extension(kind): Extension<Kind>,
    Query(filters): Query<Filters>,
) -> Result<Json<Value>> {
    let page = filters.page.unwrap_or(1);
    if !(1..=10_000).contains(&page)
        || filters.q.chars().count() > 160
        || filters.assignee.is_some_and(|id| id <= 0)
        || (filters.mine == Some(true) && filters.assignee.is_some())
    {
        return Err(Error::Invalid("Invalid service list filters."));
    }
    let rows:Vec<Value>=sqlx::query_scalar("SELECT to_jsonb(c)-'description' || jsonb_build_object('review',r.outstanding) FROM service_catalog c
        LEFT JOIN current_change_review r ON c.kind='change' AND r.id=c.id
        LEFT JOIN changes w ON c.kind='change' AND w.id=c.id
        WHERE c.kind=$1 AND ($2='' OR strpos(lower(concat_ws(' ',c.reference,c.title,c.description)),lower($2))>0)
        AND ($3::text IS NULL OR c.status=$3) AND ($4::text IS NULL OR c.priority=$4) AND ($5::text IS NULL OR c.change_type=$5)
        AND ($6::bigint IS NULL OR EXISTS (SELECT 1 FROM service_assignments a WHERE a.user_id=$6 AND
            CASE WHEN c.kind='problem' THEN a.problem_id=c.id ELSE a.change_id=c.id END))
        AND (NOT $8 OR c.status NOT IN ('resolved','closed','cancelled','completed','failed','rolled_back'))
        AND (NOT $9 OR r.outstanding IS NOT NULL) AND (NOT $10 OR (w.status IN ('planned','in_progress')
            AND w.planned_end>statement_timestamp()
            AND w.planned_start<(((statement_timestamp() AT TIME ZONE 'Asia/Manila')::date+7)::timestamp AT TIME ZONE 'Asia/Manila')))
        AND (NOT $11 OR (r.outstanding IS NOT NULL AND NOT ($12::bigint=ANY(r.ineligible_reviewers))))
        ORDER BY c.updated_at DESC,c.id DESC LIMIT 26 OFFSET $7")
        .bind(kind.key()).bind(filters.q.trim()).bind(filters.status).bind(filters.priority).bind(filters.change_type)
        .bind(if filters.mine==Some(true){Some(staff.id)}else{filters.assignee}).bind((page-1)*25)
        .bind(filters.active.unwrap_or(false)).bind(filters.review.unwrap_or(false)).bind(filters.upcoming.unwrap_or(false))
        .bind(filters.eligible.unwrap_or(false)).bind(staff.id).fetch_all(&auth.pool).await?;
    let has_next = rows.len() > 25 && page < 10_000;
    Ok(Json(
        json!({"items":rows.into_iter().take(25).collect::<Vec<_>>(),"page":page,"has_next":has_next}),
    ))
}

#[derive(Deserialize)]
struct Common {
    title: String,
    description: String,
    #[serde(default)]
    assignee_ids: Vec<i64>,
}

fn trim(value: &mut String, max: usize, required: bool) -> Result<()> {
    *value = value.trim().to_owned();
    if (required && value.is_empty()) || value.chars().count() > max || value.contains('\0') {
        return Err(Error::Invalid(
            "Enter the required text within the field limits.",
        ));
    }
    Ok(())
}

impl Common {
    fn validate(&mut self) -> Result<()> {
        trim(&mut self.title, 160, true)?;
        trim(&mut self.description, 8000, true)?;
        self.assignee_ids.sort_unstable();
        if self.assignee_ids.len() > 2
            || self.assignee_ids.iter().any(|&id| id <= 0)
            || self.assignee_ids.windows(2).any(|ids| ids[0] == ids[1])
        {
            return Err(Error::Invalid("Choose up to two distinct staff assignees."));
        }
        Ok(())
    }
}

async fn assigned(conn: &mut PgConnection, kind: Kind, id: i64) -> Result<Vec<i64>> {
    let query = format!(
        "SELECT user_id FROM service_assignments WHERE {}=$1 ORDER BY user_id",
        kind.column()
    );
    Ok(sqlx::query_scalar(&query).bind(id).fetch_all(conn).await?)
}

async fn set_assignees(conn: &mut PgConnection, kind: Kind, id: i64, ids: &[i64]) -> Result<()> {
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth_users WHERE id=ANY($1) AND role IN ('admin','operator')",
    )
    .bind(ids)
    .fetch_one(&mut *conn)
    .await?;
    if count != ids.len() as i64 {
        return Err(Error::Invalid("Choose existing staff assignees."));
    }
    let query = format!("DELETE FROM service_assignments WHERE {}=$1", kind.column());
    sqlx::query(&query).bind(id).execute(&mut *conn).await?;
    let (problem, change) = kind.ids(id);
    for (slot, user) in (1_i16..).zip(ids) {
        sqlx::query("INSERT INTO service_assignments(problem_id,change_id,user_id,slot) VALUES ($1,$2,$3,$4)")
            .bind(problem).bind(change).bind(user).bind(slot).execute(&mut *conn).await?;
    }
    Ok(())
}

async fn write(pool: &PgPool, staff: &Staff) -> Result<Transaction<'static, Postgres>> {
    let mut tx = pool.begin().await?;
    staff.recheck(&mut tx).await?;
    Ok(tx)
}

async fn lock(conn: &mut PgConnection, kind: Kind, id: i64, version: i32) -> Result<Value> {
    let query = format!(
        "SELECT to_jsonb(r) FROM {} r WHERE id=$1 FOR UPDATE",
        kind.table()
    );
    let row: Value = sqlx::query_scalar(&query)
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(Error::Missing)?;
    if row["version"] != version {
        return Err(Error::Stale);
    }
    Ok(row)
}

async fn record(
    conn: &mut PgConnection,
    kind: Kind,
    id: i64,
    actor: i64,
    event: &str,
    details: Value,
) -> Result<()> {
    let (problem, change) = kind.ids(id);
    sqlx::query("INSERT INTO service_activity(problem_id,change_id,actor_id,event,details) VALUES ($1,$2,$3,$4,$5)")
        .bind(problem).bind(change).bind(actor).bind(event).bind(details).execute(&mut *conn).await?;
    sqlx::query("INSERT INTO auth_audit(event,actor_id,problem_id,change_id) VALUES ($1,$2,$3,$4)")
        .bind(format!("{}_{event}", kind.key()))
        .bind(actor)
        .bind(problem)
        .bind(change)
        .execute(conn)
        .await?;
    Ok(())
}

async fn bump(conn: &mut PgConnection, kind: Kind, id: i64) -> Result<()> {
    let query = format!(
        "UPDATE {} SET version=version+1,updated_at=clock_timestamp() WHERE id=$1",
        kind.table()
    );
    sqlx::query(&query).bind(id).execute(conn).await?;
    Ok(())
}

async fn detail(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Extension(kind): Extension<Kind>,
    Path(id): Path<i64>,
) -> Result<Json<Value>> {
    Ok(Json(read(&auth.pool, kind, id, staff.id).await?))
}

async fn read(pool: &PgPool, kind: Kind, id: i64, viewer: i64) -> Result<Value> {
    let scheduled = if kind == Kind::Change {
        ", 'planned_start_local',to_char(t.planned_start AT TIME ZONE 'Asia/Manila','YYYY-MM-DD\"T\"HH24:MI'),
        'planned_end_local',to_char(t.planned_end AT TIME ZONE 'Asia/Manila','YYYY-MM-DD\"T\"HH24:MI')"
    } else {
        ""
    };
    let review = if kind == Kind::Change {
        "(SELECT jsonb_build_object('outstanding',r.outstanding,'decision',r.decision,'can_review',
        r.outstanding IS NOT NULL AND NOT ($2::bigint=ANY(r.ineligible_reviewers)),
        'history',coalesce((SELECT jsonb_agg(to_jsonb(cr)||jsonb_build_object('reviewer',u.username) ORDER BY cr.id DESC)
          FROM change_reviews cr JOIN auth_users u ON u.id=cr.reviewer_id WHERE cr.change_id=t.id),'[]'))
        FROM current_change_review r WHERE r.id=t.id)"
    } else {
        "NULL::jsonb"
    };
    let query=format!("SELECT jsonb_build_object('record',to_jsonb(t)||jsonb_build_object('reference',c.reference{scheduled}),
        'assignees',coalesce((SELECT jsonb_agg(jsonb_build_object('id',u.id,'username',u.username) ORDER BY a.slot)
           FROM service_assignments a JOIN auth_users u ON u.id=a.user_id WHERE a.{column}=t.id),'[]'),
        'evidence',coalesce((SELECT jsonb_agg(jsonb_build_object('id',e.id,'filename',e.filename,'actor',u.username,'uploaded_at',e.uploaded_at) ORDER BY e.id DESC)
           FROM service_evidence e JOIN auth_users u ON u.id=e.actor_id WHERE e.{column}=t.id),'[]'),
        'review',{review}) FROM {table} t JOIN service_catalog c ON c.kind=$3 AND c.id=t.id
        WHERE t.id=$1 AND $2::bigint>0",column=kind.column(),table=kind.table());
    sqlx::query_scalar(&query)
        .bind(id)
        .bind(viewer)
        .bind(kind.key())
        .fetch_optional(pool)
        .await?
        .ok_or(Error::Missing)
}

#[derive(Deserialize)]
struct HistoryQuery {
    before: Option<i64>,
}

async fn history(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Extension(kind): Extension<Kind>,
    Path(id): Path<i64>,
    Query(query): Query<HistoryQuery>,
) -> Result<Json<Value>> {
    let sql=format!("SELECT to_jsonb(a)||jsonb_build_object('actor',u.username) FROM service_activity a JOIN auth_users u ON u.id=a.actor_id
        WHERE a.{}=$1 AND ($2::bigint IS NULL OR a.id<$2) ORDER BY a.id DESC LIMIT 26",kind.column());
    let mut rows: Vec<Value> = sqlx::query_scalar(&sql)
        .bind(id)
        .bind(query.before)
        .fetch_all(&auth.pool)
        .await?;
    let more = rows.len() > 25;
    rows.truncate(25);
    let before = if more {
        rows.last().and_then(|row| row["id"].as_i64())
    } else {
        None
    };
    Ok(Json(json!({"items":rows,"before":before})))
}

#[derive(Deserialize)]
struct LinkInput {
    version: i32,
    kind: Kind,
    target_id: i64,
    linked: bool,
}

async fn link(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Extension(kind): Extension<Kind>,
    Path(id): Path<i64>,
    Json(input): Json<LinkInput>,
) -> Result<Json<Value>> {
    if input.target_id <= 0
        || input.kind == kind
        || (kind == Kind::Problem && input.kind == Kind::Project)
    {
        return Err(Error::Invalid("Choose an eligible related record."));
    }
    let mut tx = write(&auth.pool, &staff).await?;
    // Both endpoints can edit the same Problem–Change link. Lock in Problem-first order.
    if kind == Kind::Change && input.kind == Kind::Problem {
        lock_related(&mut tx, input.kind, input.target_id).await?;
    }
    lock(&mut tx, kind, id, input.version).await?;
    if kind == Kind::Problem && input.kind == Kind::Change {
        lock_related(&mut tx, input.kind, input.target_id).await?;
    }
    let column = kind.column();
    let target = input.kind.column();
    let exists: bool = sqlx::query_scalar(&format!(
        "SELECT EXISTS (SELECT 1 FROM {} WHERE id=$1)",
        input.kind.table()
    ))
    .bind(input.target_id)
    .fetch_one(&mut *tx)
    .await?;
    if !exists {
        return Err(Error::Missing);
    }
    let sql = if input.linked {
        format!(
            "INSERT INTO service_links ({column},{target}) VALUES ($1,$2) ON CONFLICT DO NOTHING"
        )
    } else {
        format!("DELETE FROM service_links WHERE {column}=$1 AND {target}=$2")
    };
    if sqlx::query(&sql)
        .bind(id)
        .bind(input.target_id)
        .execute(&mut *tx)
        .await?
        .rows_affected()
        != 0
    {
        bump(&mut tx, kind, id).await?;
        let action = if input.linked { "linked" } else { "unlinked" };
        record(
            &mut tx,
            kind,
            id,
            staff.id,
            action,
            json!({"kind":input.kind,"id":input.target_id}),
        )
        .await?;
        if matches!(input.kind, Kind::Problem | Kind::Change) {
            bump(&mut tx, input.kind, input.target_id).await?;
            record(
                &mut tx,
                input.kind,
                input.target_id,
                staff.id,
                action,
                json!({"kind":kind,"id":id}),
            )
            .await?;
        }
    }
    tx.commit().await?;
    Ok(Json(read(&auth.pool, kind, id, staff.id).await?))
}

async fn lock_related(conn: &mut PgConnection, kind: Kind, id: i64) -> Result<()> {
    let query = format!("SELECT id FROM {} WHERE id=$1 FOR UPDATE", kind.table());
    sqlx::query_scalar::<_, i64>(&query)
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(Error::Missing)?;
    Ok(())
}

async fn source_links(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path((kind, id)): Path<(Kind, i64)>,
) -> Result<Json<Value>> {
    let sql=format!("SELECT jsonb_build_object('kind',related.kind,'id',related.id,'title',related.title,'reference',related.reference)
        FROM service_links l CROSS JOIN LATERAL (VALUES ('problem',l.problem_id),('change',l.change_id),('ticket',l.ticket_id),('task',l.task_id),('project',l.project_id)) x(kind,id)
        JOIN LATERAL (
            SELECT kind,id,title,reference FROM service_catalog WHERE kind=x.kind AND id=x.id
            UNION ALL SELECT 'ticket',id,title,reference FROM ticket_display WHERE x.kind='ticket' AND id=x.id
            UNION ALL SELECT 'task',id,title,NULL FROM tasks WHERE x.kind='task' AND id=x.id
            UNION ALL SELECT 'project',id,title,'PRJ-'||lpad(id::text,greatest(6,length(id::text)),'0') FROM projects WHERE x.kind='project' AND id=x.id
        ) related ON true WHERE l.{}=$1 AND x.kind<>$2 ORDER BY related.kind,related.id",kind.column());
    let rows: Vec<Value> = sqlx::query_scalar(&sql)
        .bind(id)
        .bind(kind.key())
        .fetch_all(&auth.pool)
        .await?;
    Ok(Json(json!({"items":rows})))
}

#[derive(Deserialize)]
struct EvidenceInput {
    name: String,
    version: i32,
}

async fn upload(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Extension(kind): Extension<Kind>,
    Path(id): Path<i64>,
    Query(input): Query<EvidenceInput>,
    request: Request,
) -> std::result::Result<(StatusCode, Json<Value>), Response> {
    let (_permit, bytes) = tickets::read_attachment(&input.name, request)
        .await
        .map_err(IntoResponse::into_response)?;
    async {
        let mut tx=write(&auth.pool,&staff).await?;
        lock(&mut tx,kind,id,input.version).await?;
        let (problem,change)=kind.ids(id);
        let evidence:i64=sqlx::query_scalar("INSERT INTO service_evidence(problem_id,change_id,actor_id,filename,file_bytes) VALUES ($1,$2,$3,$4,$5) RETURNING id")
            .bind(problem).bind(change).bind(staff.id).bind(&input.name).bind(bytes.as_ref()).fetch_one(&mut *tx).await?;
        bump(&mut tx,kind,id).await?;
        record(&mut tx,kind,id,staff.id,"evidence_added",json!({"id":evidence,"filename":input.name})).await?;
        tx.commit().await?;
        Ok((StatusCode::CREATED,Json(read(&auth.pool,kind,id,staff.id).await?)))
    }.await.map_err(Error::into_response)
}

async fn download(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Extension(kind): Extension<Kind>,
    Path((id, evidence)): Path<(i64, i64)>,
) -> std::result::Result<Response, Response> {
    let permit = tickets::transfer_slot().map_err(IntoResponse::into_response)?;
    let query = format!(
        "SELECT filename,file_bytes FROM service_evidence WHERE {}=$1 AND id=$2",
        kind.column()
    );
    let (name, bytes) = sqlx::query_as(&query)
        .bind(id)
        .bind(evidence)
        .fetch_optional(&auth.pool)
        .await
        .map_err(|_| Error::Internal.into_response())?
        .ok_or_else(|| Error::Missing.into_response())?;
    tickets::attachment_response(name, bytes, permit).map_err(IntoResponse::into_response)
}
