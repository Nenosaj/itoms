use crate::{
    auth::{Auth, Staff},
    tasks::{Error, Priority, Result, valid_date, write_transaction},
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::StatusCode,
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use std::sync::Arc;

pub(crate) fn routes() -> Router<Arc<Auth>> {
    Router::new()
        .route("/api/projects", get(list).post(create))
        .route("/api/projects/{id}", get(detail).put(update))
        .route(
            "/api/projects/{id}/milestones",
            axum::routing::post(create_milestone),
        )
        .route(
            "/api/projects/{id}/milestones/{milestone}",
            get(milestone_detail).put(update_milestone),
        )
        .layer(DefaultBodyLimit::max(64 * 1024))
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Status {
    Planned,
    InProgress,
    OnHold,
    Completed,
    Cancelled,
}

impl Status {
    fn key(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::InProgress => "in_progress",
            Self::OnHold => "on_hold",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }

    fn from_db(value: String) -> Result<Self> {
        serde_json::from_value(Value::String(value)).map_err(|_| Error::Internal)
    }

    fn active(self) -> bool {
        matches!(self, Self::Planned | Self::InProgress | Self::OnHold)
    }

    fn candidates(self, milestone: bool) -> &'static [Self] {
        use Status::*;
        match (self, milestone) {
            (Planned, false) => &[Planned, InProgress, OnHold, Completed, Cancelled],
            (InProgress, false) => &[InProgress, OnHold, Completed, Cancelled],
            (OnHold, false) => &[OnHold, InProgress, Completed, Cancelled],
            (Planned, true) => &[Planned, InProgress, Completed, Cancelled],
            (InProgress, true) => &[InProgress, Completed, Cancelled],
            (Completed, _) => &[InProgress],
            _ => &[],
        }
    }

    fn event(self, next: Self) -> &'static str {
        match (self, next) {
            (old, new) if old == new => "edited",
            (_, Self::Completed) => "completed",
            (_, Self::Cancelled) => "cancelled",
            (Self::Completed, _) => "reopened",
            _ => "status_changed",
        }
    }
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) struct Membership {
    pub(crate) project_id: Option<i64>,
    pub(crate) milestone_id: Option<i64>,
}

impl Membership {
    pub(crate) async fn check(self, conn: &mut PgConnection) -> Result<()> {
        if let Some(project) = self.project_id {
            require_active_project(conn, project).await?;
            if let Some(milestone) = self.milestone_id {
                let (_, status) = lock_milestone(conn, project, milestone).await?;
                if !status.active() {
                    return Err(Error::Invalid("Choose an active milestone."));
                }
            }
        } else if self.milestone_id.is_some() {
            return Err(Error::Invalid(
                "Choose a project before choosing a milestone.",
            ));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct WorkFields {
    title: String,
    #[serde(default)]
    description: String,
    deadline: Option<String>,
}

impl WorkFields {
    fn validate(&mut self) -> Result<()> {
        self.title = self.title.trim().into();
        self.description = self.description.trim().into();
        if self.title.is_empty() || self.title.chars().count() > 160 || self.title.contains('\0') {
            return Err(Error::Invalid("Enter a title up to 160 characters."));
        }
        if self.description.chars().count() > 8000 || self.description.contains('\0') {
            return Err(Error::Invalid(
                "Enter a description up to 8,000 characters.",
            ));
        }
        if self
            .deadline
            .as_deref()
            .is_some_and(|value| !valid_date(value))
        {
            return Err(Error::Invalid("Enter a valid deadline as YYYY-MM-DD."));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct ProjectFields {
    #[serde(flatten)]
    work: WorkFields,
    priority: Priority,
    start_date: Option<String>,
    #[serde(default)]
    assignee_ids: Vec<i64>,
}

impl ProjectFields {
    fn validate(&mut self) -> Result<()> {
        self.work.validate()?;
        if let Some(start) = self.start_date.as_deref() {
            if !valid_date(start) {
                return Err(Error::Invalid("Enter a valid start date as YYYY-MM-DD."));
            }
            if self.work.deadline.as_deref().is_some_and(|due| due < start) {
                return Err(Error::Invalid(
                    "The deadline cannot be before the start date.",
                ));
            }
        }
        let ids = &self.assignee_ids;
        if ids.len() > 2
            || ids.iter().any(|&id| id <= 0)
            || matches!(ids.as_slice(), [first, second] if first == second)
        {
            return Err(Error::Invalid(
                "Choose up to two distinct IT staff assignees.",
            ));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct Edit<T> {
    status: Status,
    version: i32,
    cancellation_reason: Option<String>,
    #[serde(flatten)]
    fields: T,
}

impl<T> Edit<T> {
    fn reason(&self) -> Result<Option<&str>> {
        let reason = self
            .cancellation_reason
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty());
        if self.status == Status::Cancelled
            && reason.is_none_or(|v| v.chars().count() > 1000 || v.contains('\0'))
        {
            return Err(Error::Invalid(
                "Enter a cancellation reason up to 1,000 characters.",
            ));
        }
        if self.status != Status::Cancelled && reason.is_some() {
            return Err(Error::Invalid("A reason is only valid when cancelling."));
        }
        Ok(reason)
    }
}

#[derive(Deserialize)]
struct Filters {
    #[serde(default)]
    q: String,
    status: Option<Status>,
    priority: Option<Priority>,
    assignee: Option<String>,
    mine: Option<bool>,
    overdue: Option<bool>,
    active: Option<bool>,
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
        || (filters.mine == Some(true) && filters.assignee.is_some())
    {
        return Err(Error::Invalid("Invalid project filters."));
    }
    let (assignee, unassigned) = match filters.assignee.as_deref() {
        None if filters.mine == Some(true) => (Some(staff.id), false),
        None => (None, false),
        Some("unassigned") => (None, true),
        Some(id) => (
            Some(
                id.parse::<i64>()
                    .ok()
                    .filter(|&id| id > 0)
                    .ok_or(Error::Invalid("Invalid project assignee filter."))?,
            ),
            false,
        ),
    };
    let rows: Vec<Value> = sqlx::query_scalar(
        "SELECT to_jsonb(p) - 'description' FROM project_display p
         WHERE ($1='' OR strpos(lower(concat_ws(' ',p.reference,p.title,p.description)),lower($1))>0)
           AND ($2::text IS NULL OR p.status=$2) AND ($3::text IS NULL OR p.priority=$3)
           AND ($4::bool IS NULL OR p.overdue=$4)
           AND ($5::bool IS NULL OR (p.status IN ('planned','in_progress','on_hold'))=$5)
           AND ($6::bigint IS NULL OR EXISTS(SELECT 1 FROM project_assignments a WHERE a.project_id=p.id AND a.user_id=$6))
           AND (NOT $7 OR NOT EXISTS(SELECT 1 FROM project_assignments a WHERE a.project_id=p.id))
         ORDER BY p.updated_at DESC, p.id DESC LIMIT 26 OFFSET $8",
    ).bind(filters.q.trim()).bind(filters.status.map(Status::key)).bind(filters.priority.map(Priority::as_str))
        .bind(filters.overdue).bind(filters.active).bind(assignee).bind(unassigned)
        .bind(i64::from(page - 1) * 25).fetch_all(&auth.pool).await?;
    let has_next = rows.len() > 25 && page < 10_000;
    Ok(Json(
        json!({"items": rows.into_iter().take(25).collect::<Vec<_>>(), "page": page, "has_next": has_next}),
    ))
}

async fn lock_project(conn: &mut PgConnection, id: i64) -> Result<(i32, Status)> {
    let (version, status): (i32, String) =
        sqlx::query_as("SELECT version,status FROM projects WHERE id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(conn)
            .await?
            .ok_or(Error::MissingProject)?;
    Ok((version, Status::from_db(status)?))
}

async fn lock_milestone(conn: &mut PgConnection, project: i64, id: i64) -> Result<(i32, Status)> {
    let (version, status): (i32, String) = sqlx::query_as(
        "SELECT version,status FROM project_milestones WHERE project_id=$1 AND id=$2 FOR UPDATE",
    )
    .bind(project)
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or(Error::MissingProject)?;
    Ok((version, Status::from_db(status)?))
}

async fn require_active_project(conn: &mut PgConnection, id: i64) -> Result<()> {
    if !lock_project(conn, id).await?.1.active() {
        return Err(Error::Invalid(
            "Reopen the project before changing its milestones or membership.",
        ));
    }
    Ok(())
}

async fn touch_project(conn: &mut PgConnection, id: i64) -> Result<()> {
    sqlx::query("UPDATE projects SET version=version+1,updated_at=clock_timestamp() WHERE id=$1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

async fn assign(conn: &mut PgConnection, project: i64, ids: &[i64]) -> Result<()> {
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth_users WHERE id=ANY($1) AND role IN ('admin','operator')",
    )
    .bind(ids)
    .fetch_one(&mut *conn)
    .await?;
    if count != ids.len() as i64 {
        return Err(Error::Invalid("Choose existing IT staff accounts."));
    }
    sqlx::query("DELETE FROM project_assignments WHERE project_id=$1")
        .bind(project)
        .execute(&mut *conn)
        .await?;
    for (slot, id) in (1i16..).zip(ids) {
        sqlx::query("INSERT INTO project_assignments(project_id,user_id,slot) VALUES ($1,$2,$3)")
            .bind(project)
            .bind(id)
            .bind(slot)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

async fn record(
    conn: &mut PgConnection,
    project: i64,
    milestone: Option<i64>,
    actor: i64,
    event: &str,
    details: &Value,
) -> Result<()> {
    sqlx::query("INSERT INTO project_activity(project_id,milestone_id,actor_id,event,details) VALUES ($1,$2,$3,$4,$5)")
        .bind(project).bind(milestone).bind(actor).bind(event).bind(details).execute(&mut *conn).await?;
    let prefix = if milestone.is_some() {
        "milestone"
    } else {
        "project"
    };
    sqlx::query(
        "INSERT INTO auth_audit(event,actor_id,project_id,milestone_id) VALUES ($1,$2,$3,$4)",
    )
    .bind(format!("{prefix}_{event}"))
    .bind(actor)
    .bind(project)
    .bind(milestone)
    .execute(conn)
    .await?;
    Ok(())
}

pub(crate) fn membership_change(task: i64, before: Membership, after: Membership) -> Value {
    json!({"task_id": task, "previous_membership": before, "new_membership": after})
}

pub(crate) async fn record_membership(
    conn: &mut PgConnection,
    actor: i64,
    before: Membership,
    after: Membership,
    change: &Value,
) -> Result<()> {
    for project in [
        before.project_id,
        after.project_id.filter(|id| Some(*id) != before.project_id),
    ]
    .into_iter()
    .flatten()
    {
        touch_project(conn, project).await?;
        record(
            conn,
            project,
            None,
            actor,
            "task_membership_changed",
            change,
        )
        .await?;
    }
    for membership in [before, after] {
        if let (Some(project), Some(milestone)) = (membership.project_id, membership.milestone_id)
            && before.milestone_id != after.milestone_id
        {
            sqlx::query("UPDATE project_milestones SET version=version+1,updated_at=clock_timestamp() WHERE id=$1")
                .bind(milestone).execute(&mut *conn).await?;
            record(
                conn,
                project,
                Some(milestone),
                actor,
                "task_membership_changed",
                change,
            )
            .await?;
        }
    }
    Ok(())
}

async fn unfinished(conn: &mut PgConnection, project: i64, milestone: Option<i64>) -> Result<bool> {
    Ok(
        sqlx::query_scalar("SELECT project_has_unfinished_work($1,$2)")
            .bind(project)
            .bind(milestone)
            .fetch_one(conn)
            .await?,
    )
}

fn allowed(status: Status, milestone: bool, parent_active: bool, unfinished: bool) -> Vec<Status> {
    status
        .candidates(milestone)
        .iter()
        .copied()
        .filter(|next| parent_active && (!unfinished || next.active()))
        .collect()
}

async fn read(
    conn: &mut PgConnection,
    project: i64,
    milestone: Option<i64>,
) -> Result<Json<Value>> {
    // Detail, available transitions, and history share one SQL statement snapshot.
    let (mut item, has_unfinished, parent_active): (Value, bool, bool) = sqlx::query_as(
        "WITH selected AS (
            SELECT to_jsonb(p) || jsonb_build_object('milestones', COALESCE((
                SELECT jsonb_agg(to_jsonb(m) - 'description' ORDER BY m.id)
                FROM milestone_display m WHERE m.project_id=p.id), '[]'::jsonb)) AS item,
                true AS parent_active
            FROM project_display p WHERE p.id=$1 AND $2::bigint IS NULL
            UNION ALL
            SELECT to_jsonb(m), p.status IN ('planned','in_progress','on_hold')
            FROM milestone_display m JOIN projects p ON p.id=m.project_id
            WHERE m.project_id=$1 AND m.id=$2
         )
         SELECT item || jsonb_build_object('activity', COALESCE((
            SELECT jsonb_agg(to_jsonb(a) || jsonb_build_object('actor', u.username) ORDER BY a.id DESC)
            FROM project_activity a JOIN auth_users u ON u.id=a.actor_id
            WHERE a.project_id=$1 AND a.milestone_id IS NOT DISTINCT FROM $2), '[]'::jsonb)),
            project_has_unfinished_work($1,$2),
            parent_active
         FROM selected",
    ).bind(project).bind(milestone).fetch_optional(conn).await?.ok_or(Error::MissingProject)?;
    let status: Status =
        serde_json::from_value(item["status"].clone()).map_err(|_| Error::Internal)?;
    item["allowed_statuses"] = json!(allowed(
        status,
        milestone.is_some(),
        parent_active,
        has_unfinished
    ));
    item["closure_blocked"] = json!(has_unfinished);
    Ok(Json(item))
}

async fn detail(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path(id): Path<i64>,
) -> Result<Json<Value>> {
    read(&mut *auth.pool.acquire().await?, id, None).await
}

async fn milestone_detail(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path((project, id)): Path<(i64, i64)>,
) -> Result<Json<Value>> {
    read(&mut *auth.pool.acquire().await?, project, Some(id)).await
}

async fn record_edit(
    conn: &mut PgConnection,
    project: i64,
    milestone: Option<i64>,
    actor: i64,
    previous: Option<Status>,
    next: Status,
) -> Result<Json<Value>> {
    let snapshot: Value = sqlx::query_scalar(
        "SELECT to_jsonb(p)-'overdue' FROM project_display p WHERE p.id=$1 AND $2::bigint IS NULL
         UNION ALL
         SELECT to_jsonb(m)-'overdue' FROM milestone_display m WHERE m.project_id=$1 AND m.id=$2",
    )
    .bind(project)
    .bind(milestone)
    .fetch_one(&mut *conn)
    .await?;
    let event = previous.map_or("created", |old| old.event(next));
    record(
        conn,
        project,
        milestone,
        actor,
        event,
        &json!({"previous_status": previous, "snapshot": snapshot}),
    )
    .await?;
    read(conn, project, milestone).await
}

async fn create(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Json(mut fields): Json<ProjectFields>,
) -> Result<(StatusCode, Json<Value>)> {
    fields.validate()?;
    let mut tx = write_transaction(&auth, &staff).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO projects(title,description,priority,start_date,deadline,created_by)
         VALUES ($1,$2,$3,$4::text::date,$5::text::date,$6) RETURNING id",
    )
    .bind(fields.work.title)
    .bind(fields.work.description)
    .bind(fields.priority.as_str())
    .bind(fields.start_date)
    .bind(fields.work.deadline)
    .bind(staff.id)
    .fetch_one(&mut *tx)
    .await?;
    assign(&mut tx, id, &fields.assignee_ids).await?;
    let result = record_edit(&mut tx, id, None, staff.id, None, Status::Planned).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, result))
}

async fn check_edit(
    conn: &mut PgConnection,
    project: i64,
    milestone: Option<i64>,
    current: (i32, Status),
    version: i32,
    next: Status,
) -> Result<()> {
    if current.0 != version {
        return Err(Error::StaleProject);
    }
    if !current.1.candidates(milestone.is_some()).contains(&next) {
        return Err(Error::Invalid("This status transition is unavailable."));
    }
    if !next.active() && unfinished(conn, project, milestone).await? {
        return Err(Error::Invalid(
            "Finish or cancel all member tasks and milestones before closing.",
        ));
    }
    Ok(())
}

async fn update(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(mut input): Json<Edit<ProjectFields>>,
) -> Result<Json<Value>> {
    input.fields.validate()?;
    let reason = input.reason()?;
    let mut tx = write_transaction(&auth, &staff).await?;
    let current = lock_project(&mut tx, id).await?;
    check_edit(&mut tx, id, None, current, input.version, input.status).await?;
    let f = &input.fields;
    sqlx::query(
        "UPDATE projects SET title=$2,description=$3,priority=$4,start_date=$5::text::date,deadline=$6::text::date,
         status=$7,cancellation_reason=$8,version=version+1,updated_at=clock_timestamp(),
         completed_by=CASE WHEN $7='completed' THEN $9 END,
         completed_at=CASE WHEN $7='completed' THEN clock_timestamp() END WHERE id=$1",
    ).bind(id).bind(&f.work.title).bind(&f.work.description).bind(f.priority.as_str()).bind(&f.start_date)
        .bind(&f.work.deadline).bind(input.status.key()).bind(reason).bind(staff.id).execute(&mut *tx).await?;
    assign(&mut tx, id, &f.assignee_ids).await?;
    let result = record_edit(&mut tx, id, None, staff.id, Some(current.1), input.status).await?;
    tx.commit().await?;
    Ok(result)
}

async fn create_milestone(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(project): Path<i64>,
    Json(mut fields): Json<WorkFields>,
) -> Result<(StatusCode, Json<Value>)> {
    fields.validate()?;
    let mut tx = write_transaction(&auth, &staff).await?;
    require_active_project(&mut tx, project).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO project_milestones(project_id,title,description,deadline,created_by)
         VALUES ($1,$2,$3,$4::text::date,$5) RETURNING id",
    )
    .bind(project)
    .bind(fields.title)
    .bind(fields.description)
    .bind(fields.deadline)
    .bind(staff.id)
    .fetch_one(&mut *tx)
    .await?;
    touch_project(&mut tx, project).await?;
    let result = record_edit(&mut tx, project, Some(id), staff.id, None, Status::Planned).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, result))
}

async fn update_milestone(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path((project, id)): Path<(i64, i64)>,
    Json(mut input): Json<Edit<WorkFields>>,
) -> Result<Json<Value>> {
    input.fields.validate()?;
    let reason = input.reason()?;
    let mut tx = write_transaction(&auth, &staff).await?;
    require_active_project(&mut tx, project).await?;
    let current = lock_milestone(&mut tx, project, id).await?;
    check_edit(
        &mut tx,
        project,
        Some(id),
        current,
        input.version,
        input.status,
    )
    .await?;
    sqlx::query(
        "UPDATE project_milestones SET title=$2,description=$3,deadline=$4::text::date,status=$5,cancellation_reason=$6,
         version=version+1,updated_at=clock_timestamp(),completed_by=CASE WHEN $5='completed' THEN $7 END,
         completed_at=CASE WHEN $5='completed' THEN clock_timestamp() END WHERE id=$1",
    ).bind(id).bind(&input.fields.title).bind(&input.fields.description).bind(&input.fields.deadline)
        .bind(input.status.key()).bind(reason).bind(staff.id).execute(&mut *tx).await?;
    touch_project(&mut tx, project).await?;
    let result = record_edit(
        &mut tx,
        project,
        Some(id),
        staff.id,
        Some(current.1),
        input.status,
    )
    .await?;
    tx.commit().await?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::Status::{self, Cancelled, Completed, InProgress, OnHold, Planned};

    #[test]
    fn project_and_milestone_transition_matrices() {
        let statuses = [Planned, InProgress, OnHold, Completed, Cancelled];
        let project = [
            [true, true, true, true, true],
            [false, true, true, true, true],
            [false, true, true, true, true],
            [false, true, false, false, false],
            [false, false, false, false, false],
        ];
        let milestone = [
            [true, true, false, true, true],
            [false, true, false, true, true],
            [false, false, false, false, false],
            [false, true, false, false, false],
            [false, false, false, false, false],
        ];
        for (kind, matrix) in [(false, project), (true, milestone)] {
            for (current, row) in statuses.into_iter().zip(matrix) {
                for (next, expected) in statuses.into_iter().zip(row) {
                    assert_eq!(Status::candidates(current, kind).contains(&next), expected);
                }
            }
        }
    }
}
