use crate::{
    auth::{Auth, Staff},
    tasks::{Error, Priority, Result, valid_date},
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::StatusCode,
    routing::{get, post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgConnection;
use std::sync::Arc;

pub(crate) mod execution;
mod scheduler;
pub(crate) use scheduler::run;
#[cfg(test)]
pub(crate) use scheduler::{batch, run_every};

// Six-byte JSON escapes can combine into a 12-byte surrogate pair.
// Cap the body for 24 240-character checklist items and all template fields.
const JSON_LIMIT: usize = 12 * (24 * 240 + 8000 + 160 + 80 + 240) + 4096;

pub(crate) fn routes() -> Router<Arc<Auth>> {
    Router::new()
        .route("/api/maintenance", get(index))
        .route("/api/maintenance/templates", post(create_template))
        .route(
            "/api/maintenance/templates/{id}",
            get(template_detail).put(update_template),
        )
        .route("/api/maintenance/schedules", post(create_schedule))
        .route(
            "/api/maintenance/schedules/{id}",
            get(schedule_detail).put(update_schedule),
        )
        .route("/api/maintenance/schedules/{id}/links", put(edit_link))
        .merge(execution::routes())
        .layer(DefaultBodyLimit::max(JSON_LIMIT))
}

fn text(value: &mut String, max: usize, required: bool) -> Result<()> {
    *value = value.trim().to_owned();
    if value.chars().count() > max || value.contains('\0') || (required && value.is_empty()) {
        return Err(Error::Invalid(
            "Enter the required maintenance text within the field limits.",
        ));
    }
    Ok(())
}

async fn staff_pair(conn: &mut PgConnection, ids: &[i64]) -> Result<(Option<i64>, Option<i64>)> {
    if ids.len() > 2 || ids.iter().any(|&id| id <= 0) {
        return Err(Error::Invalid(
            "Choose up to two distinct IT staff accounts.",
        ));
    }
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth_users WHERE id=ANY($1) AND role IN ('admin','operator')",
    )
    .bind(ids)
    .fetch_one(conn)
    .await?;
    if count != ids.len() as i64 {
        return Err(Error::Invalid(
            "Choose up to two distinct IT staff accounts.",
        ));
    }
    Ok((ids.first().copied(), ids.get(1).copied()))
}

#[derive(serde::Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChecklistItem {
    label: String,
    required: bool,
}

#[derive(Deserialize)]
struct TemplateInput {
    version: Option<i32>,
    title: String,
    description: String,
    category: String,
    procedure_reference: String,
    checklist: Vec<ChecklistItem>,
    assignee_ids: Vec<i64>,
    priority: Priority,
    archived: bool,
}

impl TemplateInput {
    fn validate(&mut self) -> Result<()> {
        text(&mut self.title, 160, true)?;
        text(&mut self.description, 8000, false)?;
        text(&mut self.category, 80, true)?;
        text(&mut self.procedure_reference, 240, false)?;
        if self.checklist.len() > 24 {
            return Err(Error::Invalid("Use up to 24 checklist items."));
        }
        for item in &mut self.checklist {
            text(&mut item.label, 240, true)?;
        }
        Ok(())
    }
}

const TEMPLATE: &str = "(to_jsonb(t)-'assignee_1'-'assignee_2') || jsonb_build_object(
    'assignee_ids',array_remove(ARRAY[t.assignee_1,t.assignee_2],NULL))";

async fn template(conn: &mut PgConnection, id: i64) -> Result<Value> {
    let query = format!("SELECT {TEMPLATE} FROM maintenance_templates t WHERE id=$1");
    sqlx::query_scalar(&query)
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(Error::Missing)
}

async fn template_detail(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path(id): Path<i64>,
) -> Result<Json<Value>> {
    Ok(Json(template(&mut *auth.pool.acquire().await?, id).await?))
}

async fn create_template(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Json(mut data): Json<TemplateInput>,
) -> Result<(StatusCode, Json<Value>)> {
    data.validate()?;
    let mut tx = auth.pool.begin().await?;
    staff.recheck(&mut tx).await?;
    let (first, second) = staff_pair(&mut tx, &data.assignee_ids).await?;
    let id = sqlx::query_scalar("INSERT INTO maintenance_templates(title,description,category,procedure_reference,checklist,assignee_1,assignee_2,priority,archived)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING id")
        .bind(data.title).bind(data.description).bind(data.category).bind(data.procedure_reference)
        .bind(sqlx::types::Json(data.checklist)).bind(first).bind(second).bind(data.priority.as_str()).bind(data.archived)
        .fetch_one(&mut *tx).await?;
    let value = template(&mut tx, id).await?;
    record(
        &mut tx,
        Scope::Template(id),
        Some(staff.id),
        "created",
        json!({"record":value}),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(value)))
}

async fn update_template(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(mut data): Json<TemplateInput>,
) -> Result<Json<Value>> {
    data.validate()?;
    let mut tx = auth.pool.begin().await?;
    staff.recheck(&mut tx).await?;
    current_version(&mut tx, "maintenance_templates", id, data.version).await?;
    let before = template(&mut tx, id).await?;
    if data.archived && sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM maintenance_schedules WHERE template_id=$1 AND status<>'archived')")
        .bind(id).fetch_one(&mut *tx).await? {
        return Err(Error::Invalid("Archive the template's open schedules before archiving the template."));
    }
    let (first, second) = staff_pair(&mut tx, &data.assignee_ids).await?;
    sqlx::query("UPDATE maintenance_templates SET title=$2,description=$3,category=$4,procedure_reference=$5,
        checklist=$6,assignee_1=$7,assignee_2=$8,priority=$9,archived=$10,version=version+1 WHERE id=$1")
        .bind(id).bind(data.title).bind(data.description).bind(data.category).bind(data.procedure_reference)
        .bind(sqlx::types::Json(data.checklist)).bind(first).bind(second).bind(data.priority.as_str()).bind(data.archived)
        .execute(&mut *tx).await?;
    let after = template(&mut tx, id).await?;
    record(
        &mut tx,
        Scope::Template(id),
        Some(staff.id),
        "edited",
        json!({"previous":before,"record":after}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(after))
}

#[derive(Deserialize)]
struct ScheduleSettings {
    end_date: Option<String>,
    // Omitted/null uses current template defaults. An empty array explicitly unassigns.
    assignee_ids: Option<Vec<i64>>,
    lead_days: i32,
    status: String,
}

impl ScheduleSettings {
    fn validate(&self) -> Result<()> {
        if self
            .end_date
            .as_deref()
            .is_some_and(|date| !valid_date(date))
            || !(0..=90).contains(&self.lead_days)
            || !matches!(self.status.as_str(), "active" | "paused" | "archived")
        {
            return Err(Error::Invalid(
                "Choose a valid schedule state, end date and lead time (0–90 days).",
            ));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct ScheduleInput {
    template_id: i64,
    start_date: String,
    frequency: String,
    interval_unit: Option<String>,
    interval_count: Option<i32>,
    #[serde(flatten)]
    settings: ScheduleSettings,
}

async fn create_schedule(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Json(data): Json<ScheduleInput>,
) -> Result<(StatusCode, Json<Value>)> {
    data.settings.validate()?;
    let custom = data.frequency == "custom";
    let valid_interval = if custom {
        matches!(
            data.interval_unit.as_deref(),
            Some("days" | "weeks" | "months")
        ) && data
            .interval_count
            .is_some_and(|count| (1..=366).contains(&count))
    } else {
        data.interval_unit.is_none() && data.interval_count.is_none()
    };
    if !valid_date(&data.start_date)
        || data
            .settings
            .end_date
            .as_ref()
            .is_some_and(|end| end < &data.start_date)
        || !matches!(
            data.frequency.as_str(),
            "daily" | "weekly" | "monthly" | "quarterly" | "annual" | "custom"
        )
        || !valid_interval
        || data.settings.status == "archived"
    {
        return Err(Error::Invalid(
            "Choose a valid anchor, end date and recurrence for a new schedule.",
        ));
    }
    let mut tx = auth.pool.begin().await?;
    staff.recheck(&mut tx).await?;
    let archived = sqlx::query_scalar::<_, bool>(
        "SELECT archived FROM maintenance_templates WHERE id=$1 FOR SHARE",
    )
    .bind(data.template_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::Missing)?;
    if archived {
        return Err(Error::Invalid("Choose an active maintenance template."));
    }
    let (first, second) = staff_pair(
        &mut tx,
        data.settings.assignee_ids.as_deref().unwrap_or_default(),
    )
    .await?;
    let id = sqlx::query_scalar("INSERT INTO maintenance_schedules(template_id,created_by,inherit_assignment,assignee_1,assignee_2,start_date,
        end_date,frequency,interval_unit,interval_count,lead_days,status,next_date)
        VALUES ($1,$2,$3,$4,$5,$6::text::date,$7::text::date,$8,$9,$10,$11,$12,$6::text::date) RETURNING id")
        .bind(data.template_id).bind(staff.id).bind(data.settings.assignee_ids.is_none()).bind(first).bind(second)
        .bind(data.start_date).bind(data.settings.end_date).bind(data.frequency).bind(data.interval_unit).bind(data.interval_count)
        .bind(data.settings.lead_days).bind(data.settings.status).fetch_one(&mut *tx).await?;
    let value = schedule(&mut tx, id).await?;
    record(
        &mut tx,
        Scope::Schedule(id),
        Some(staff.id),
        "created",
        json!({"record":value}),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(value)))
}

#[derive(Deserialize)]
struct ScheduleEdit {
    version: i32,
    #[serde(flatten)]
    settings: ScheduleSettings,
}

async fn update_schedule(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(data): Json<ScheduleEdit>,
) -> Result<Json<Value>> {
    data.settings.validate()?;
    let mut tx = auth.pool.begin().await?;
    staff.recheck(&mut tx).await?;
    current_version(&mut tx, "maintenance_schedules", id, Some(data.version)).await?;
    let before = schedule(&mut tx, id).await?;
    let start = before["start_date"].as_str().ok_or(Error::Internal)?;
    if before["status"] == "archived"
        || data
            .settings
            .end_date
            .as_deref()
            .is_some_and(|end| end < start)
    {
        return Err(Error::Invalid(
            "Choose an end on or after the anchor on a non-archived schedule.",
        ));
    }
    let (first, second) = staff_pair(
        &mut tx,
        data.settings.assignee_ids.as_deref().unwrap_or_default(),
    )
    .await?;
    sqlx::query("UPDATE maintenance_schedules SET end_date=$2::text::date,inherit_assignment=$3,assignee_1=$4,assignee_2=$5,
        lead_days=$6,status=$7,version=version+1 WHERE id=$1")
        .bind(id).bind(data.settings.end_date).bind(data.settings.assignee_ids.is_none()).bind(first).bind(second)
        .bind(data.settings.lead_days).bind(&data.settings.status).execute(&mut *tx).await?;
    let value = schedule(&mut tx, id).await?;
    let event = if before["status"] == value["status"] {
        "edited"
    } else {
        data.settings.status.as_str()
    };
    record(
        &mut tx,
        Scope::Schedule(id),
        Some(staff.id),
        event,
        json!({"previous":before,"record":value}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(value))
}

async fn current_version(
    conn: &mut PgConnection,
    table: &str,
    id: i64,
    supplied: Option<i32>,
) -> Result<()> {
    let query = format!("SELECT version FROM {table} WHERE id=$1 FOR UPDATE");
    let current = sqlx::query_scalar::<_, i32>(&query)
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(Error::Missing)?;
    if supplied != Some(current) {
        return Err(Error::Stale);
    }
    Ok(())
}

async fn schedule(conn: &mut PgConnection, id: i64) -> Result<Value> {
    sqlx::query_scalar("SELECT to_jsonb(s) FROM maintenance_schedule_display s WHERE id=$1")
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(Error::Missing)
}

#[derive(Deserialize)]
struct Page {
    before: Option<i64>,
    page: Option<i64>,
}

async fn index(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Query(page): Query<Page>,
) -> Result<Json<Value>> {
    let page = page.page.unwrap_or(1);
    if !(1..=10000).contains(&page) {
        return Err(Error::Invalid("Choose a valid maintenance page."));
    }
    let query=format!("SELECT jsonb_build_object(
        'templates',coalesce((SELECT jsonb_agg(v ORDER BY id DESC) FROM (SELECT id,{TEMPLATE} AS v FROM maintenance_templates t ORDER BY id DESC LIMIT 51 OFFSET $1) a),'[]'),
        'schedules',coalesce((SELECT jsonb_agg(to_jsonb(s) ORDER BY id DESC) FROM (SELECT * FROM maintenance_schedule_display ORDER BY id DESC LIMIT 51 OFFSET $1) s),'[]'),
        'scheduler',(SELECT to_jsonb(m)-'singleton' FROM maintenance_scheduler m))");
    let mut result: Value = sqlx::query_scalar(&query)
        .bind((page - 1) * 50)
        .fetch_one(&auth.pool)
        .await?;
    let mut more = false;
    for field in ["templates", "schedules"] {
        if let Some(items) = result[field].as_array_mut() {
            more |= items.len() > 50;
            items.truncate(50);
        }
    }
    result["page"] = json!(page);
    result["has_next"] = json!(more && page < 10000);
    Ok(Json(result))
}

async fn schedule_detail(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path(id): Path<i64>,
    Query(page): Query<Page>,
) -> Result<Json<Value>> {
    let mut conn = auth.pool.acquire().await?;
    let value = schedule(&mut conn, id).await?;
    let occurrences:Vec<Value>=sqlx::query_scalar("SELECT jsonb_build_object('task_id',t.id,'title',t.title,'date',t.deadline,
        'original_date',o.original_date,'status',CASE WHEN t.status='cancelled' THEN 'skipped' ELSE t.status END)
        FROM maintenance_occurrences o JOIN tasks t ON t.id=o.task_id WHERE o.schedule_id=$1 AND ($2::bigint IS NULL OR t.id<$2)
        ORDER BY t.id DESC LIMIT 26").bind(id).bind(page.before).fetch_all(&mut *conn).await?;
    let more = occurrences.len() > 25;
    let items: Vec<_> = occurrences.into_iter().take(25).collect();
    let before = if more {
        items.last().and_then(|row| row["task_id"].as_i64())
    } else {
        None
    };
    let log = history(&mut conn, Scope::Schedule(id)).await?;
    let links:Vec<Value>=sqlx::query_scalar("SELECT jsonb_build_object('kind',x.kind,'id',x.id,'title',coalesce(c.title,p.title),
        'reference',coalesce(c.reference,'PRJ-'||lpad(p.id::text,greatest(6,length(p.id::text)),'0')))
        FROM maintenance_links l CROSS JOIN LATERAL
          (VALUES ('finding',l.finding_id),('risk',l.risk_id),('change',l.change_id),('project',l.project_id)) x(kind,id)
        LEFT JOIN service_catalog c ON c.kind=x.kind AND c.id=x.id
        LEFT JOIN projects p ON x.kind='project' AND p.id=x.id
        WHERE l.schedule_id=$1 AND x.id IS NOT NULL ORDER BY x.kind,x.id")
        .bind(id).fetch_all(&mut *conn).await?;
    Ok(Json(
        json!({"record":value,"activity":log,"occurrences":items,"before":before,"links":links}),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum LinkedKind {
    Finding,
    Risk,
    Change,
    Project,
}
impl LinkedKind {
    fn target(&self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Finding => ("finding", "finding_id", "findings"),
            Self::Risk => ("risk", "risk_id", "risks"),
            Self::Change => ("change", "change_id", "changes"),
            Self::Project => ("project", "project_id", "projects"),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LinkInput {
    version: i32,
    kind: LinkedKind,
    target_id: i64,
    linked: bool,
}

async fn edit_link(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(data): Json<LinkInput>,
) -> Result<Json<Value>> {
    let mut tx = auth.pool.begin().await?;
    staff.recheck(&mut tx).await?;
    current_version(&mut tx, "maintenance_schedules", id, Some(data.version)).await?;
    let (kind, column, table) = data.kind.target();
    let exists =
        sqlx::query_scalar::<_, bool>(&format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE id=$1)"))
            .bind(data.target_id)
            .fetch_one(&mut *tx)
            .await?;
    if !exists {
        return Err(Error::Missing);
    }
    let command = if data.linked {
        format!(
            "INSERT INTO maintenance_links(schedule_id,{column}) VALUES ($1,$2) ON CONFLICT DO NOTHING"
        )
    } else {
        format!("DELETE FROM maintenance_links WHERE schedule_id=$1 AND {column}=$2")
    };
    if sqlx::query(&command)
        .bind(id)
        .bind(data.target_id)
        .execute(&mut *tx)
        .await?
        .rows_affected()
        > 0
    {
        sqlx::query("UPDATE maintenance_schedules SET version=version+1 WHERE id=$1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        record(
            &mut tx,
            Scope::Schedule(id),
            Some(staff.id),
            if data.linked { "linked" } else { "unlinked" },
            json!({"kind":kind,"id":data.target_id}),
        )
        .await?;
    }
    let value = schedule(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(value))
}

#[derive(Clone, Copy)]
enum Scope {
    Template(i64),
    Schedule(i64),
    Task(i64),
}
impl Scope {
    fn columns(self) -> (i64, &'static str, &'static str) {
        match self {
            Self::Template(id) => (id, "template_id", "maintenance_template_id"),
            Self::Schedule(id) => (id, "schedule_id", "maintenance_schedule_id"),
            Self::Task(id) => (id, "task_id", "task_id"),
        }
    }
}

async fn record(
    conn: &mut PgConnection,
    scope: Scope,
    actor: Option<i64>,
    event: &str,
    details: Value,
) -> Result<()> {
    let (id, column, audit_column) = scope.columns();
    sqlx::query(&format!(
        "INSERT INTO maintenance_activity({column},actor_id,event,details) VALUES ($1,$2,$3,$4)"
    ))
    .bind(id)
    .bind(actor)
    .bind(event)
    .bind(details)
    .execute(&mut *conn)
    .await?;
    sqlx::query(&format!(
        "INSERT INTO auth_audit({audit_column},actor_id,event) VALUES ($1,$2,$3)"
    ))
    .bind(id)
    .bind(actor)
    .bind(format!("maintenance_{event}"))
    .execute(conn)
    .await?;
    Ok(())
}

async fn history(conn: &mut PgConnection, scope: Scope) -> Result<Vec<Value>> {
    let (id, column, _) = scope.columns();
    let query = format!(
        "SELECT to_jsonb(a)||jsonb_build_object('actor',coalesce(u.username,'Scheduler'))
        FROM maintenance_activity a LEFT JOIN auth_users u ON u.id=a.actor_id
        WHERE a.{column}=$1 ORDER BY a.id DESC LIMIT 50"
    );
    Ok(sqlx::query_scalar(&query).bind(id).fetch_all(conn).await?)
}
