use super::{
    Common, Error, Kind, Result, assigned, lock, read, record, set_assignees, trim, write,
};
use crate::{
    auth::{Auth, Staff},
    tasks::valid_date,
};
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
    Draft,
    PendingReview,
    Planned,
    InProgress,
    Completed,
    Failed,
    RolledBack,
    Cancelled,
}

impl Status {
    fn key(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::PendingReview => "pending_review",
            Self::Planned => "planned",
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::RolledBack => "rolled_back",
            Self::Cancelled => "cancelled",
        }
    }
    fn outcome(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::RolledBack)
    }
    fn allows(self, next: Self, kind: &str, prior: bool) -> bool {
        use Status::*;
        match self {
            Draft => match next {
                Draft | Cancelled => true,
                PendingReview => prior,
                Planned => !prior,
                InProgress => kind == "emergency",
                _ => false,
            },
            PendingReview => {
                matches!(next, PendingReview | Draft | Cancelled) || (next == Planned && !prior)
            }
            Planned => matches!(next, Planned | Draft | InProgress | Cancelled),
            InProgress => next == InProgress || next.outcome(),
            Failed => next == RolledBack,
            Completed | RolledBack | Cancelled => false,
        }
    }
}

#[derive(Deserialize, Serialize)]
struct Plan {
    change_type: String,
    risk: String,
    #[serde(default)]
    justification: String,
    #[serde(default)]
    risk_assessment: String,
    #[serde(default)]
    impact: String,
    #[serde(default)]
    implementation_plan: String,
    #[serde(default)]
    rollback_plan: String,
    #[serde(default)]
    procedure_reference: String,
    #[serde(default)]
    procedure_confirmed: bool,
    planned_start_local: Option<String>,
    planned_end_local: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Fields {
    #[serde(flatten)]
    common: Common,
    #[serde(flatten)]
    plan: Plan,
    #[serde(default)]
    outcome: String,
    #[serde(default)]
    validation: String,
    #[serde(default)]
    reason: String,
}

fn prior(change_type: &str, risk: &str) -> bool {
    change_type == "normal" && matches!(risk, "high" | "critical")
}

fn valid_local(value: &str) -> bool {
    let parts = value.split_once('T');
    parts.is_some_and(|(date, clock)| {
        valid_date(date)
            && clock.len() == 5
            && clock.split_once(':').is_some_and(|(hour, minute)| {
                [hour, minute]
                    .into_iter()
                    .all(|part| part.len() == 2 && part.bytes().all(|c| c.is_ascii_digit()))
                    && hour.parse::<u8>().is_ok_and(|v| v < 24)
                    && minute.parse::<u8>().is_ok_and(|v| v < 60)
            })
    })
}

impl Fields {
    fn validate(&mut self, status: Status) -> Result<()> {
        self.common.validate()?;
        let p = &mut self.plan;
        if !matches!(p.change_type.as_str(), "standard" | "normal" | "emergency")
            || !matches!(p.risk.as_str(), "low" | "medium" | "high" | "critical")
            || (p.change_type == "standard" && p.risk != "low")
        {
            return Err(Error::Invalid(
                "Standard changes must be low risk. Choose a valid change type and risk.",
            ));
        }
        for field in [
            &mut p.justification,
            &mut p.risk_assessment,
            &mut p.impact,
            &mut p.implementation_plan,
            &mut p.rollback_plan,
            &mut self.outcome,
            &mut self.validation,
            &mut self.reason,
        ] {
            trim(field, 8000, false)?;
        }
        trim(&mut p.procedure_reference, 200, false)?;
        let required = !matches!(status, Status::Draft | Status::Cancelled);
        match (
            p.planned_start_local.as_deref(),
            p.planned_end_local.as_deref(),
        ) {
            (Some(start), Some(end)) if valid_local(start) && valid_local(end) && start < end => {}
            (None, None)
                if !required || (p.change_type == "emergency" && status != Status::Planned) => {}
            _ => {
                return Err(Error::Invalid(
                    "Enter a planned start and a later end in Asia/Manila.",
                ));
            }
        }
        if required
            && [
                &p.justification,
                &p.impact,
                &p.implementation_plan,
                &p.rollback_plan,
            ]
            .into_iter()
            .any(String::is_empty)
        {
            return Err(Error::Invalid(
                "Document the justification, impact, implementation plan and rollback plan first. Emergency justification must explain the urgency.",
            ));
        }
        if required
            && p.change_type == "standard"
            && (!p.procedure_confirmed || p.procedure_reference.is_empty())
        {
            return Err(Error::Invalid(
                "Reference and confirm a documented, repeatable, pre-authorized procedure.",
            ));
        }
        if status.outcome() && self.outcome.is_empty() {
            return Err(Error::Invalid(
                "Document implementation or rollback results before closing the change.",
            ));
        }
        if status == Status::Cancelled && self.reason.is_empty() {
            return Err(Error::Invalid("Enter a cancellation reason."));
        }
        Ok(())
    }
}

const SAVE_PLAN:&str="title=$2,description=$3,change_type=$4,risk=$5,justification=$6,impact=$7,implementation_plan=$8,rollback_plan=$9,
        procedure_reference=$10,procedure_confirmed=$11,planned_start=($12::text::timestamp AT TIME ZONE 'Asia/Manila'),
        planned_end=($13::text::timestamp AT TIME ZONE 'Asia/Manila')";

pub(super) async fn create(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Json(mut f): Json<Fields>,
) -> Result<(StatusCode, Json<Value>)> {
    f.validate(Status::Draft)?;
    let p = &f.plan;
    let mut tx = write(&auth.pool, &staff).await?;
    let id:i64=sqlx::query_scalar("INSERT INTO changes(created_by,title,description,change_type,risk,justification,impact,implementation_plan,rollback_plan,
        procedure_reference,procedure_confirmed,planned_start,planned_end,risk_assessment) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,
        ($12::text::timestamp AT TIME ZONE 'Asia/Manila'),($13::text::timestamp AT TIME ZONE 'Asia/Manila'),$14) RETURNING id")
        .bind(staff.id).bind(&f.common.title).bind(&f.common.description).bind(&p.change_type).bind(&p.risk).bind(&p.justification).bind(&p.impact)
        .bind(&p.implementation_plan).bind(&p.rollback_plan).bind(&p.procedure_reference).bind(p.procedure_confirmed)
        .bind(&p.planned_start_local).bind(&p.planned_end_local).bind(&p.risk_assessment).fetch_one(&mut *tx).await?;
    set_assignees(&mut tx, Kind::Change, id, &f.common.assignee_ids).await?;
    log(&mut tx, id, staff.id, "created", json!({})).await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(read(&auth.pool, Kind::Change, id, staff.id).await?),
    ))
}

#[derive(Deserialize)]
pub(super) struct Update {
    version: i32,
    status: Status,
    #[serde(flatten)]
    fields: Fields,
}

pub(super) async fn update(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(mut input): Json<Update>,
) -> Result<Json<Value>> {
    let mut tx = write(&auth.pool, &staff).await?;
    let mut old = lock(&mut tx, Kind::Change, id, input.version).await?;
    let (start,end):(Option<String>,Option<String>)=sqlx::query_as("SELECT to_char(planned_start AT TIME ZONE 'Asia/Manila','YYYY-MM-DD\"T\"HH24:MI'),
        to_char(planned_end AT TIME ZONE 'Asia/Manila','YYYY-MM-DD\"T\"HH24:MI') FROM changes WHERE id=$1").bind(id).fetch_one(&mut *tx).await?;
    old["planned_start_local"] = json!(start);
    old["planned_end_local"] = json!(end);
    let previous: Status =
        serde_json::from_value(old["status"].clone()).map_err(|_| Error::Internal)?;
    let f = &mut input.fields;
    f.validate(input.status)?;
    let p = &f.plan;
    let requires_review = prior(&p.change_type, &p.risk);
    if !previous.allows(input.status, &p.change_type, requires_review) {
        return Err(Error::Invalid(
            "This change status transition is unavailable.",
        ));
    }
    let old_assignees = assigned(&mut tx, Kind::Change, id).await?;
    let plan = serde_json::to_value(p).map_err(|_| Error::Internal)?;
    let material = plan
        .as_object()
        .ok_or(Error::Internal)?
        .iter()
        .any(|(key, value)| old.get(key) != Some(value))
        || old_assignees != f.common.assignee_ids;
    if material && !old["actual_start"].is_null() {
        return Err(Error::Invalid(
            "Keep the reviewed plan, schedule and responsible staff fixed after implementation begins.",
        ));
    }
    let (decision, reviewer) = current_prior(&mut tx, id).await?;
    let starting = input.status == Status::InProgress && previous != Status::InProgress;
    if starting && requires_review && (material || decision.as_deref() != Some("approved")) {
        return Err(Error::Invalid(
            "Obtain independent approval of the current plan before implementation.",
        ));
    }
    if (starting || previous == Status::InProgress || input.status.outcome())
        && requires_review
        && reviewer == Some(staff.id)
    {
        return Err(Error::Forbidden);
    }
    let next = if input.status == Status::Planned && requires_review && material {
        Status::PendingReview
    } else {
        input.status
    };
    if next == Status::Planned && requires_review && decision.as_deref() != Some("approved") {
        return Err(Error::Invalid(
            "Obtain independent approval before planning this change.",
        ));
    }
    if next == Status::Completed && f.validation.is_empty() {
        let evidence: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM service_evidence e JOIN changes c ON c.id=e.change_id
                WHERE c.id=$1 AND e.uploaded_at >= c.actual_start
            )",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if !evidence {
            return Err(Error::Invalid(
                "Document validation results or attach validation evidence recorded after implementation began.",
            ));
        }
    }
    let submit = previous == Status::Draft && !matches!(next, Status::Draft | Status::Cancelled);
    let invalidate = material
        || (submit && decision.is_some())
        || (previous == Status::Failed && next == Status::RolledBack);
    let query=format!("UPDATE changes SET {SAVE_PLAN},status=$14,outcome=$15,validation=$16,reason=$17,
        submitted_by=CASE WHEN $18 THEN $19 ELSE submitted_by END,
        revision_author=CASE WHEN $23 THEN $19 ELSE revision_author END,risk_assessment=$24,
        actual_start=CASE WHEN $20 THEN clock_timestamp() ELSE actual_start END,
        started_by=CASE WHEN $20 THEN $19 ELSE started_by END, actual_end=CASE WHEN $21 THEN clock_timestamp() ELSE actual_end END,
        review_revision=review_revision+($22::bool::int), version=version+1,updated_at=clock_timestamp() WHERE id=$1");
    sqlx::query(&query)
        .bind(id)
        .bind(&f.common.title)
        .bind(&f.common.description)
        .bind(&p.change_type)
        .bind(&p.risk)
        .bind(&p.justification)
        .bind(&p.impact)
        .bind(&p.implementation_plan)
        .bind(&p.rollback_plan)
        .bind(&p.procedure_reference)
        .bind(p.procedure_confirmed)
        .bind(&p.planned_start_local)
        .bind(&p.planned_end_local)
        .bind(next.key())
        .bind(&f.outcome)
        .bind(&f.validation)
        .bind(&f.reason)
        .bind(submit)
        .bind(staff.id)
        .bind(starting)
        .bind(next.outcome())
        .bind(invalidate)
        .bind(submit || (material && next == Status::PendingReview))
        .bind(&p.risk_assessment)
        .execute(&mut *tx)
        .await?;
    if old_assignees != f.common.assignee_ids {
        set_assignees(&mut tx, Kind::Change, id, &f.common.assignee_ids).await?;
    }
    let event = if invalidate && decision.as_deref() == Some("approved") {
        "approval_invalidated"
    } else if next == previous {
        "edited"
    } else {
        next.key()
    };
    log(
        &mut tx,
        id,
        staff.id,
        event,
        json!({"previous_status":previous,"prior_revision":old["review_revision"],
               "implementation_actor":starting || previous == Status::InProgress || next.outcome()}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(read(&auth.pool, Kind::Change, id, staff.id).await?))
}

async fn current_prior(conn: &mut PgConnection, id: i64) -> Result<(Option<String>, Option<i64>)> {
    Ok(sqlx::query_as(
        "SELECT r.decision,r.reviewer_id FROM changes c LEFT JOIN change_reviews r
        ON r.change_id=c.id AND r.revision=c.review_revision AND r.phase='prior' WHERE c.id=$1",
    )
    .bind(id)
    .fetch_one(conn)
    .await?)
}

#[derive(Deserialize)]
pub(super) struct Review {
    version: i32,
    decision: String,
    comment: String,
}

pub(super) async fn review(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(mut input): Json<Review>,
) -> Result<Json<Value>> {
    trim(&mut input.comment, 4000, true)?;
    if !matches!(input.decision.as_str(), "approved" | "rejected") {
        return Err(Error::Invalid("Choose Approve or Reject."));
    }
    let mut tx = write(&auth.pool, &staff).await?;
    let current = lock(&mut tx, Kind::Change, id, input.version).await?;
    let (phase, independent): (Option<String>, bool) = sqlx::query_as(
        "SELECT outstanding,NOT($2=ANY(ineligible_reviewers)) FROM current_change_review WHERE id=$1",
    )
    .bind(id)
    .bind(staff.id)
    .fetch_one(&mut *tx)
    .await?;
    let phase = phase.ok_or(Error::Invalid(
        "This change has no outstanding peer review.",
    ))?;
    if !independent {
        return Err(Error::Forbidden);
    }
    let revision = current["review_revision"]
        .as_i64()
        .and_then(|number| i32::try_from(number).ok())
        .ok_or(Error::Internal)?;
    let review_id: i64 = sqlx::query_scalar(
        "INSERT INTO change_reviews(change_id,revision,reviewer_id,phase,decision,comment)
        VALUES ($1,$2,$3,$4,$5,$6) RETURNING id",
    )
    .bind(id)
    .bind(revision)
    .bind(staff.id)
    .bind(&phase)
    .bind(&input.decision)
    .bind(&input.comment)
    .fetch_one(&mut *tx)
    .await?;
    let next = if input.decision == "approved" {
        "planned"
    } else {
        "draft"
    };
    sqlx::query("UPDATE changes SET status=CASE WHEN $2='prior' THEN $3 ELSE status END,version=version+1,updated_at=clock_timestamp() WHERE id=$1")
        .bind(id).bind(&phase).bind(next).execute(&mut *tx).await?;
    log(
        &mut tx,
        id,
        staff.id,
        "reviewed",
        json!({"review_id":review_id,"phase":phase,"decision":input.decision}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(read(&auth.pool, Kind::Change, id, staff.id).await?))
}

async fn log(
    conn: &mut PgConnection,
    id: i64,
    actor: i64,
    event: &str,
    extra: Value,
) -> Result<()> {
    let record_state: Value = sqlx::query_scalar("SELECT to_jsonb(c) FROM changes c WHERE id=$1")
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
    let assignees = assigned(conn, Kind::Change, id).await?;
    record(
        conn,
        Kind::Change,
        id,
        actor,
        event,
        json!({"record":record_state,"assignee_ids":assignees,"transition":extra}),
    )
    .await
}
