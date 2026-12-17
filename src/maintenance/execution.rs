use super::{Scope, history, record, text};
use crate::{
    auth::{Auth, Staff},
    tasks::{self, Error, Result, Status, valid_date},
    tickets,
};
use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgConnection;
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<Auth>> {
    Router::new()
        .route("/api/maintenance/tasks/{id}", put(progress))
        .route("/api/maintenance/tasks/{id}/disposition", post(disposition))
        .route("/api/maintenance/tasks/{id}/evidence", post(upload))
        .route(
            "/api/maintenance/tasks/{id}/evidence/{attachment}",
            get(download),
        )
}

pub(crate) async fn is_maintenance(conn: &mut PgConnection, id: i64) -> Result<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM maintenance_occurrences WHERE task_id=$1)")
            .bind(id)
            .fetch_one(conn)
            .await?,
    )
}

pub(crate) async fn exclude_relationship(conn: &mut PgConnection, id: i64) -> Result<()> {
    if is_maintenance(conn, id).await? {
        return Err(Error::Invalid(
            "Use the maintenance schedule to link related records. Generated tasks keep their original structure.",
        ));
    }
    Ok(())
}

pub(crate) async fn detail(conn: &mut PgConnection, id: i64) -> Result<Option<Value>> {
    let mut row:Option<Value>=sqlx::query_scalar("SELECT to_jsonb(o)||jsonb_build_object('reference',s.reference,
        'evidence',coalesce((SELECT jsonb_agg(jsonb_build_object('id',e.id,'filename',e.filename,
            'uploaded_at',e.uploaded_at,'actor',u.username) ORDER BY e.id DESC)
            FROM maintenance_evidence e JOIN auth_users u ON u.id=e.actor_id WHERE e.task_id=o.task_id),'[]'))
        FROM maintenance_occurrences o JOIN maintenance_schedule_display s ON s.id=o.schedule_id WHERE o.task_id=$1")
        .bind(id).fetch_optional(&mut *conn).await?;
    if let Some(value) = row.as_mut() {
        value["activity"] = json!(history(conn, Scope::Task(id)).await?);
    }
    Ok(row)
}

pub(crate) async fn completion_ready(conn: &mut PgConnection, id: i64) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT btrim(completion_notes)<>'' AND NOT EXISTS(
        SELECT 1 FROM jsonb_array_elements(checklist) WITH ORDINALITY AS item(value,position)
        WHERE (item.value->>'required')::boolean AND NOT(item.position::int=ANY(completed_items)))
        FROM maintenance_occurrences WHERE task_id=$1",
    )
    .bind(id)
    .fetch_one(conn)
    .await?)
}

pub(crate) async fn record_completion(conn: &mut PgConnection, id: i64, staff: i64) -> Result<()> {
    let details: Value = sqlx::query_scalar(
        "SELECT jsonb_build_object('completed_items',o.completed_items,
        'completion_notes',o.completion_notes,'completed_at',t.completed_at,'date',t.deadline)
        FROM maintenance_occurrences o JOIN tasks t ON t.id=o.task_id WHERE t.id=$1",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    record(conn, Scope::Task(id), Some(staff), "completed", details).await
}

async fn check_task(conn: &mut PgConnection, id: i64, version: i32) -> Result<Status> {
    let task = tasks::lock_task(conn, id, version).await?;
    if !is_maintenance(conn, id).await? {
        return Err(Error::Missing);
    }
    Ok(task.status)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Progress {
    version: i32,
    completed_items: Vec<i32>,
    completion_notes: String,
}

async fn progress(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(mut input): Json<Progress>,
) -> Result<Json<Value>> {
    text(&mut input.completion_notes, 8000, false)?;
    input.completed_items.sort_unstable();
    let mut tx = tasks::write_transaction(&auth, &staff).await?;
    if !check_task(&mut tx, id, input.version).await?.is_active() {
        return Err(Error::Invalid(
            "Only active maintenance tasks can change checklist progress.",
        ));
    }
    let length: i32 = sqlx::query_scalar(
        "SELECT jsonb_array_length(checklist) FROM maintenance_occurrences WHERE task_id=$1",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if input
        .completed_items
        .iter()
        .any(|&item| item < 1 || item > length)
        || input.completed_items.windows(2).any(|a| a[0] == a[1])
    {
        return Err(Error::Invalid(
            "Choose distinct items from the occurrence checklist.",
        ));
    }
    sqlx::query("UPDATE maintenance_occurrences SET completed_items=$2,completion_notes=$3 WHERE task_id=$1")
        .bind(id).bind(&input.completed_items).bind(&input.completion_notes).execute(&mut *tx).await?;
    tasks::touch_task(&mut tx, id).await?;
    record(
        &mut tx,
        Scope::Task(id),
        Some(staff.id),
        "checklist_updated",
        json!({"completed_items":input.completed_items,"completion_notes":input.completion_notes}),
    )
    .await?;
    let value = tasks::read_detail(&mut tx, id).await?;
    tx.commit().await?;
    Ok(value)
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Disposition {
    Skip,
    Reschedule,
    Reopen,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DispositionInput {
    version: i32,
    action: Disposition,
    reason: String,
    date: Option<String>,
}

async fn disposition(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(mut input): Json<DispositionInput>,
) -> Result<Json<Value>> {
    text(&mut input.reason, 1000, true)?;
    let mut tx = tasks::write_transaction(&auth, &staff).await?;
    let previous = check_task(&mut tx, id, input.version).await?;
    let (event, task_event, details) = match input.action {
        Disposition::Skip if previous.is_active() && input.date.is_none() => {
            sqlx::query("UPDATE tasks SET status='cancelled',cancellation_reason=$2 WHERE id=$1")
                .bind(id)
                .bind(&input.reason)
                .execute(&mut *tx)
                .await?;
            ("skipped", "cancelled", json!({"reason":input.reason}))
        }
        Disposition::Reschedule if previous.is_active() => {
            let next = input
                .date
                .as_deref()
                .filter(|date| valid_date(date))
                .ok_or(Error::Invalid("Enter a valid rescheduled date."))?;
            let before: String = sqlx::query_scalar("SELECT deadline::text FROM tasks WHERE id=$1")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
            if next == before {
                return Err(Error::Invalid(
                    "Choose a date different from the current occurrence date.",
                ));
            }
            sqlx::query("UPDATE tasks SET deadline=$2::text::date WHERE id=$1")
                .bind(id)
                .bind(next)
                .execute(&mut *tx)
                .await?;
            (
                "rescheduled",
                "edited",
                json!({"reason":input.reason,"previous_date":before,"date":next}),
            )
        }
        Disposition::Reopen if previous == Status::Done && input.date.is_none() => {
            let saved:Value=sqlx::query_scalar("SELECT jsonb_build_object('completed_by',t.completed_by,'completed_at',t.completed_at,
                'completed_items',o.completed_items,'completion_notes',o.completion_notes)
                FROM tasks t JOIN maintenance_occurrences o ON o.task_id=t.id WHERE t.id=$1")
                .bind(id).fetch_one(&mut *tx).await?;
            sqlx::query(
                "UPDATE tasks SET status='open',completed_by=NULL,completed_at=NULL WHERE id=$1",
            )
            .bind(id)
            .execute(&mut *tx)
            .await?;
            sqlx::query("UPDATE maintenance_occurrences SET completed_items='{}',completion_notes='' WHERE task_id=$1")
                .bind(id).execute(&mut *tx).await?;
            (
                "reopened",
                "reopened",
                json!({"reason":input.reason,"previous_completion":saved}),
            )
        }
        _ => {
            return Err(Error::Invalid(
                "This maintenance action is unavailable in the current task state.",
            ));
        }
    };
    tasks::touch_task(&mut tx, id).await?;
    record(
        &mut tx,
        Scope::Task(id),
        Some(staff.id),
        event,
        details.clone(),
    )
    .await?;
    tasks::record(
        &mut tx,
        id,
        staff.id,
        task_event,
        Some(previous),
        Some(details),
    )
    .await?;
    let value = tasks::read_detail(&mut tx, id).await?;
    tx.commit().await?;
    Ok(value)
}

#[derive(Deserialize)]
struct Upload {
    name: String,
    version: i32,
}

async fn upload(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Query(data): Query<Upload>,
    request: Request,
) -> std::result::Result<(StatusCode, Json<Value>), Response> {
    let (_permit, bytes) = tickets::read_attachment(&data.name, request)
        .await
        .map_err(IntoResponse::into_response)?;
    async {
        let mut tx=tasks::write_transaction(&auth,&staff).await?;
        if !check_task(&mut tx,id,data.version).await?.is_active() {
            return Err(Error::Invalid("Attach evidence while the maintenance task is active."));
        }
        let evidence:i64=sqlx::query_scalar("INSERT INTO maintenance_evidence(task_id,actor_id,filename,file_bytes) VALUES ($1,$2,$3,$4) RETURNING id")
            .bind(id).bind(staff.id).bind(&data.name).bind(bytes.as_ref()).fetch_one(&mut *tx).await?;
        tasks::touch_task(&mut tx,id).await?;
        record(&mut tx,Scope::Task(id),Some(staff.id),"evidence_added",json!({"id":evidence,"filename":data.name})).await?;
        let value=tasks::read_detail(&mut tx,id).await?;
        tx.commit().await?;
        Ok((StatusCode::CREATED,value))
    }.await.map_err(Error::into_response)
}

async fn download(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path((id, attachment)): Path<(i64, i64)>,
) -> std::result::Result<Response, Response> {
    let permit = tickets::transfer_slot().map_err(IntoResponse::into_response)?;
    let (name, bytes): (String, Vec<u8>) = sqlx::query_as(
        "SELECT filename,file_bytes FROM maintenance_evidence WHERE task_id=$1 AND id=$2",
    )
    .bind(id)
    .bind(attachment)
    .fetch_optional(&auth.pool)
    .await
    .map_err(|_| Error::Internal.into_response())?
    .ok_or_else(|| Error::Missing.into_response())?;
    tickets::attachment_response(name, bytes, permit).map_err(IntoResponse::into_response)
}
