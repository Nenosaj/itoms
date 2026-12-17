use super::{Common, Error, Kind, Result, lock, read, record, set_assignees, trim, write};
use crate::auth::{Auth, Staff};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use std::sync::Arc;

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Status {
    Open,
    Investigating,
    KnownError,
    Resolved,
    Closed,
    Reopened,
    Cancelled,
}

impl Status {
    fn key(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Investigating => "investigating",
            Self::KnownError => "known_error",
            Self::Resolved => "resolved",
            Self::Closed => "closed",
            Self::Reopened => "reopened",
            Self::Cancelled => "cancelled",
        }
    }
    fn allows(self, next: Self) -> bool {
        use Status::*;
        match self {
            Open | Investigating | KnownError | Reopened => {
                self == next || matches!(next, Investigating | KnownError | Resolved | Cancelled)
            }
            Resolved => matches!(next, Closed | Reopened),
            Closed | Cancelled => next == Reopened,
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Fields {
    #[serde(flatten)]
    common: Common,
    priority: String,
    #[serde(default)]
    root_cause: String,
    #[serde(default)]
    investigation: String,
    #[serde(default)]
    workaround: String,
    #[serde(default)]
    resolution: String,
    #[serde(default)]
    reason: String,
}

impl Fields {
    fn validate(&mut self, status: Status) -> Result<()> {
        self.common.validate()?;
        if !matches!(self.priority.as_str(), "low" | "medium" | "high" | "urgent") {
            return Err(Error::Invalid("Choose a problem priority."));
        }
        if status == Status::KnownError
            && (self.root_cause.trim().is_empty() || self.workaround.trim().is_empty())
        {
            return Err(Error::Invalid(
                "Record a root cause and workaround before marking a known error.",
            ));
        }
        if matches!(status, Status::Resolved | Status::Closed) && self.resolution.trim().is_empty()
        {
            return Err(Error::Invalid("Document the resolution first."));
        }
        if matches!(status, Status::Reopened | Status::Cancelled) && self.reason.trim().is_empty() {
            return Err(Error::Invalid(
                "Enter a reason for reopening or cancellation.",
            ));
        }
        for value in [
            &mut self.root_cause,
            &mut self.investigation,
            &mut self.workaround,
            &mut self.resolution,
            &mut self.reason,
        ] {
            trim(value, 8000, false)?;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
pub(super) struct Update {
    version: i32,
    status: Status,
    #[serde(flatten)]
    fields: Fields,
}

pub(super) async fn create(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Json(mut fields): Json<Fields>,
) -> Result<(StatusCode, Json<Value>)> {
    fields.validate(Status::Open)?;
    let mut tx = write(&auth.pool, &staff).await?;
    let id:i64=sqlx::query_scalar("INSERT INTO problems(title,description,priority,root_cause,investigation,workaround,created_by)
        VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING id")
        .bind(&fields.common.title).bind(&fields.common.description).bind(&fields.priority).bind(&fields.root_cause)
        .bind(&fields.investigation).bind(&fields.workaround).bind(staff.id).fetch_one(&mut *tx).await?;
    set_assignees(&mut tx, Kind::Problem, id, &fields.common.assignee_ids).await?;
    log(&mut tx, id, staff.id, "created", Value::Null).await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(read(&auth.pool, Kind::Problem, id, staff.id).await?),
    ))
}

pub(super) async fn update(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(mut action): Json<Update>,
) -> Result<Json<Value>> {
    let mut tx = write(&auth.pool, &staff).await?;
    let before = lock(&mut tx, Kind::Problem, id, action.version).await?;
    let previous: Status =
        serde_json::from_value(before["status"].clone()).map_err(|_| Error::Internal)?;
    if !previous.allows(action.status) {
        return Err(Error::Invalid(
            "This problem status transition is unavailable.",
        ));
    }
    let f = &mut action.fields;
    if action.status == Status::Closed {
        f.resolution = before["resolution"]
            .as_str()
            .ok_or(Error::Internal)?
            .to_owned();
    }
    if action.status == Status::Reopened && previous != Status::Reopened {
        f.resolution.clear();
    }
    f.validate(action.status)?;
    sqlx::query("UPDATE problems SET title=$2,description=$3,priority=$4,status=$5,root_cause=$6,investigation=$7,
        workaround=$8,resolution=$9,reason=$10,version=version+1,updated_at=clock_timestamp() WHERE id=$1")
        .bind(id).bind(&f.common.title).bind(&f.common.description).bind(&f.priority).bind(action.status.key())
        .bind(&f.root_cause).bind(&f.investigation).bind(&f.workaround).bind(&f.resolution).bind(&f.reason).execute(&mut *tx).await?;
    set_assignees(&mut tx, Kind::Problem, id, &f.common.assignee_ids).await?;
    log(
        &mut tx,
        id,
        staff.id,
        if previous == action.status {
            "edited"
        } else {
            action.status.key()
        },
        before,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(read(&auth.pool, Kind::Problem, id, staff.id).await?))
}

async fn log(
    conn: &mut PgConnection,
    id: i64,
    actor: i64,
    event: &str,
    before: Value,
) -> Result<()> {
    let after: Value = sqlx::query_scalar("SELECT to_jsonb(p) FROM problems p WHERE id=$1")
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
    let assignees = super::assigned(conn, Kind::Problem, id).await?;
    record(
        conn,
        Kind::Problem,
        id,
        actor,
        event,
        json!({"previous":before,"record":after,"assignee_ids":assignees}),
    )
    .await
}
