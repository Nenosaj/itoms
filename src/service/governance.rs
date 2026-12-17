use super::{
    Common, Error, Kind, Result, assigned, common, lock, read, record, set_assignees, trim, write,
};
use crate::{
    auth::{Auth, Staff},
    tasks::valid_date,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::StatusCode,
    routing::{post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgConnection;
use std::sync::Arc;

pub(super) fn finding_routes() -> Router<Arc<Auth>> {
    common(Kind::Finding)
        .route(
            "/",
            post(create_finding).layer(DefaultBodyLimit::max(super::RECORD_JSON_LIMIT)),
        )
        .route(
            "/{id}",
            put(update_finding).layer(DefaultBodyLimit::max(super::RECORD_JSON_LIMIT)),
        )
}

pub(super) fn risk_routes() -> Router<Arc<Auth>> {
    common(Kind::Risk)
        .route(
            "/",
            post(create_risk).layer(DefaultBodyLimit::max(super::RECORD_JSON_LIMIT)),
        )
        .route(
            "/{id}",
            put(update_risk).layer(DefaultBodyLimit::max(super::RECORD_JSON_LIMIT)),
        )
}

#[derive(Deserialize)]
struct FindingFields {
    #[serde(flatten)]
    common: Common,
    category: String,
    severity: String,
    source: String,
    #[serde(default)]
    source_reference: String,
    #[serde(default)]
    recommended_action: String,
    deadline: Option<String>,
    #[serde(default)]
    resolution: String,
    #[serde(default)]
    reason: String,
}

impl FindingFields {
    fn validate(&mut self, status: &str) -> Result<()> {
        self.common.validate()?;
        if !matches!(
            self.category.as_str(),
            "infrastructure" | "security" | "operations" | "documentation" | "other"
        ) || !matches!(
            self.source.as_str(),
            "assessment" | "inspection" | "incident" | "audit" | "other"
        ) || !matches!(
            self.severity.as_str(),
            "low" | "medium" | "high" | "critical"
        ) {
            return Err(Error::Invalid(
                "Choose a valid finding category, source and severity.",
            ));
        }
        date(self.deadline.as_deref())?;
        trim(&mut self.source_reference, 200, false)?;
        trim(&mut self.recommended_action, 8000, false)?;
        trim(&mut self.resolution, 8000, false)?;
        trim(&mut self.reason, 8000, false)?;
        if matches!(status, "resolved" | "closed") && self.resolution.is_empty() {
            return Err(Error::Invalid(
                "Document remediation results before resolving the finding.",
            ));
        }
        reason(status, &self.reason)
    }
}

async fn create_finding(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Json(mut fields): Json<FindingFields>,
) -> Result<(StatusCode, Json<Value>)> {
    fields.validate("open")?;
    let mut tx = write(&auth.pool, &staff).await?;
    let id: i64 = sqlx::query_scalar("INSERT INTO findings(title,description,category,severity,source,source_reference,recommended_action,deadline,created_by)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8::text::date,$9) RETURNING id")
        .bind(&fields.common.title).bind(&fields.common.description).bind(&fields.category).bind(&fields.severity)
        .bind(&fields.source).bind(&fields.source_reference).bind(&fields.recommended_action).bind(&fields.deadline)
        .bind(staff.id).fetch_one(&mut *tx).await?;
    set_assignees(&mut tx, Kind::Finding, id, &fields.common.assignee_ids).await?;
    history(&mut tx, Kind::Finding, id, staff.id, "created", Value::Null).await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(read(&auth.pool, Kind::Finding, id, staff.id).await?),
    ))
}

#[derive(Deserialize)]
struct FindingUpdate {
    version: i32,
    status: String,
    #[serde(flatten)]
    fields: FindingFields,
}

async fn update_finding(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(mut input): Json<FindingUpdate>,
) -> Result<Json<Value>> {
    let mut tx = write(&auth.pool, &staff).await?;
    let old = lock(&mut tx, Kind::Finding, id, input.version).await?;
    let previous = state(&old)?;
    let next = input.status.as_str();
    let allowed = match previous {
        "open" => matches!(next, "open" | "in_progress" | "resolved" | "cancelled"),
        "in_progress" => matches!(next, "in_progress" | "resolved" | "cancelled"),
        "reopened" => matches!(next, "reopened" | "in_progress" | "resolved" | "cancelled"),
        "resolved" => matches!(next, "closed" | "reopened"),
        "closed" => next == "reopened",
        _ => false,
    };
    if !allowed {
        return Err(Error::Invalid(
            "This finding status transition is unavailable.",
        ));
    }
    let fields = &mut input.fields;
    if next == "closed" {
        fields.resolution = old["resolution"]
            .as_str()
            .ok_or(Error::Internal)?
            .to_owned();
    }
    if next == "reopened" && next != previous {
        fields.resolution.clear();
    }
    fields.validate(next)?;
    sqlx::query("UPDATE findings SET title=$2,description=$3,category=$4,severity=$5,source=$6,source_reference=$7,
        recommended_action=$8,deadline=$9::text::date,resolution=$10,reason=$11,status=$12,version=version+1,
        updated_at=clock_timestamp() WHERE id=$1")
        .bind(id).bind(&fields.common.title).bind(&fields.common.description).bind(&fields.category).bind(&fields.severity)
        .bind(&fields.source).bind(&fields.source_reference).bind(&fields.recommended_action).bind(&fields.deadline)
        .bind(&fields.resolution).bind(&fields.reason).bind(next).execute(&mut *tx).await?;
    set_assignees(&mut tx, Kind::Finding, id, &fields.common.assignee_ids).await?;
    history(
        &mut tx,
        Kind::Finding,
        id,
        staff.id,
        event(previous, next),
        old,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(read(&auth.pool, Kind::Finding, id, staff.id).await?))
}

#[derive(Deserialize)]
struct RiskFields {
    #[serde(flatten)]
    common: Common,
    #[serde(default)]
    consequences: String,
    #[serde(default)]
    controls: String,
    initial_likelihood: i32,
    initial_impact: i32,
    residual_likelihood: Option<i32>,
    residual_impact: Option<i32>,
    strategy: String,
    #[serde(default)]
    treatment_plan: String,
    #[serde(default)]
    justification: String,
    deadline: Option<String>,
    review_date: Option<String>,
    #[serde(default)]
    review_notes: String,
    #[serde(default)]
    treatment_outcome: String,
    #[serde(default)]
    reason: String,
}

impl RiskFields {
    fn validate(&mut self, status: &str) -> Result<()> {
        self.common.validate()?;
        for field in [
            &mut self.consequences,
            &mut self.controls,
            &mut self.treatment_plan,
            &mut self.justification,
            &mut self.review_notes,
            &mut self.treatment_outcome,
            &mut self.reason,
        ] {
            trim(field, 8000, false)?;
        }
        if !matches!(
            self.strategy.as_str(),
            "mitigate" | "accept" | "avoid" | "transfer"
        ) {
            return Err(Error::Invalid("Choose a valid treatment strategy."));
        }
        if [
            Some(self.initial_likelihood),
            Some(self.initial_impact),
            self.residual_likelihood,
            self.residual_impact,
        ]
        .into_iter()
        .flatten()
        .any(|rating| !(1..=5).contains(&rating))
        {
            return Err(Error::Invalid(
                "Likelihood and impact must be between 1 and 5.",
            ));
        }
        date(self.deadline.as_deref())?;
        date(self.review_date.as_deref())?;
        if matches!(
            status,
            "assessed" | "treatment_in_progress" | "monitoring" | "closed"
        ) && self.review_notes.is_empty()
        {
            return Err(Error::Invalid(
                "Document the risk assessment in review notes first.",
            ));
        }
        if self.strategy == "accept"
            && !matches!(status, "identified" | "cancelled")
            && (self.justification.is_empty() || self.review_date.is_none())
        {
            return Err(Error::Invalid(
                "Document the acceptance justification and schedule a review date.",
            ));
        }
        if status == "treatment_in_progress" && self.treatment_plan.is_empty() {
            return Err(Error::Invalid(
                "Document the treatment plan before starting treatment.",
            ));
        }
        if status == "closed"
            && (self.treatment_outcome.is_empty()
                || self.residual_likelihood.is_none()
                || self.residual_impact.is_none())
        {
            return Err(Error::Invalid(
                "Document the treatment outcome and both residual ratings before closing.",
            ));
        }
        reason(status, &self.reason)
    }
}

async fn create_risk(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Json(mut fields): Json<RiskFields>,
) -> Result<(StatusCode, Json<Value>)> {
    fields.validate("identified")?;
    let mut tx = write(&auth.pool, &staff).await?;
    let id: i64 = sqlx::query_scalar("INSERT INTO risks(title,description,consequences,controls,initial_likelihood,
        initial_impact,residual_likelihood,residual_impact,strategy,treatment_plan,justification,deadline,review_date,review_notes,created_by)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12::text::date,$13::text::date,$14,$15) RETURNING id")
        .bind(&fields.common.title).bind(&fields.common.description).bind(&fields.consequences).bind(&fields.controls)
        .bind(fields.initial_likelihood).bind(fields.initial_impact).bind(fields.residual_likelihood).bind(fields.residual_impact)
        .bind(&fields.strategy).bind(&fields.treatment_plan).bind(&fields.justification).bind(&fields.deadline)
        .bind(&fields.review_date).bind(&fields.review_notes).bind(staff.id).fetch_one(&mut *tx).await?;
    set_assignees(&mut tx, Kind::Risk, id, &fields.common.assignee_ids).await?;
    history(&mut tx, Kind::Risk, id, staff.id, "created", Value::Null).await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(read(&auth.pool, Kind::Risk, id, staff.id).await?),
    ))
}

#[derive(Deserialize)]
struct RiskUpdate {
    version: i32,
    status: String,
    #[serde(flatten)]
    fields: RiskFields,
}

async fn update_risk(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(mut input): Json<RiskUpdate>,
) -> Result<Json<Value>> {
    let mut tx = write(&auth.pool, &staff).await?;
    let old = lock(&mut tx, Kind::Risk, id, input.version).await?;
    let previous = state(&old)?;
    let next = input.status.as_str();
    let allowed = match previous {
        "identified" => matches!(next, "identified" | "assessed" | "cancelled"),
        "assessed" => matches!(
            next,
            "assessed" | "treatment_in_progress" | "monitoring" | "closed" | "cancelled"
        ),
        "treatment_in_progress" => matches!(
            next,
            "treatment_in_progress" | "monitoring" | "closed" | "cancelled"
        ),
        "monitoring" => matches!(
            next,
            "monitoring" | "treatment_in_progress" | "closed" | "cancelled"
        ),
        "reopened" => matches!(next, "reopened" | "assessed" | "cancelled"),
        "closed" => next == "reopened",
        _ => false,
    };
    if !allowed {
        return Err(Error::Invalid(
            "This risk status transition is unavailable.",
        ));
    }
    let fields = &mut input.fields;
    if !old["assessed_at"].is_null()
        && (old["initial_likelihood"] != fields.initial_likelihood
            || old["initial_impact"] != fields.initial_impact)
    {
        return Err(Error::Invalid(
            "The initial ratings are fixed after assessment. Update residual ratings for reassessment.",
        ));
    }
    if next == "reopened" && next != previous {
        fields.treatment_outcome.clear();
    }
    fields.validate(next)?;
    sqlx::query("UPDATE risks SET title=$2,description=$3,consequences=$4,controls=$5,initial_likelihood=$6,
        initial_impact=$7,residual_likelihood=$8,residual_impact=$9,strategy=$10,treatment_plan=$11,justification=$12,
        deadline=$13::text::date,review_date=$14::text::date,review_notes=$15,treatment_outcome=$16,reason=$17,status=$18,
        assessed_at=CASE WHEN $18='assessed' THEN coalesce(assessed_at,clock_timestamp()) ELSE assessed_at END,
        version=version+1,updated_at=clock_timestamp() WHERE id=$1")
        .bind(id).bind(&fields.common.title).bind(&fields.common.description).bind(&fields.consequences).bind(&fields.controls)
        .bind(fields.initial_likelihood).bind(fields.initial_impact).bind(fields.residual_likelihood).bind(fields.residual_impact)
        .bind(&fields.strategy).bind(&fields.treatment_plan).bind(&fields.justification).bind(&fields.deadline)
        .bind(&fields.review_date).bind(&fields.review_notes).bind(&fields.treatment_outcome).bind(&fields.reason)
        .bind(next).execute(&mut *tx).await?;
    set_assignees(&mut tx, Kind::Risk, id, &fields.common.assignee_ids).await?;
    let action = if previous == next
        && matches!(next, "assessed" | "treatment_in_progress" | "monitoring")
        && (old["review_notes"] != fields.review_notes
            || old["residual_likelihood"] != json!(fields.residual_likelihood)
            || old["residual_impact"] != json!(fields.residual_impact)
            || old["review_date"] != json!(fields.review_date))
    {
        "reassessed"
    } else {
        event(previous, next)
    };
    history(&mut tx, Kind::Risk, id, staff.id, action, old).await?;
    tx.commit().await?;
    Ok(Json(read(&auth.pool, Kind::Risk, id, staff.id).await?))
}

fn date(input: Option<&str>) -> Result<()> {
    if input.is_some_and(|value| !valid_date(value)) {
        return Err(Error::Invalid("Enter a valid calendar date."));
    }
    Ok(())
}

fn reason(status: &str, value: &str) -> Result<()> {
    if matches!(status, "reopened" | "cancelled") && value.is_empty() {
        return Err(Error::Invalid(
            "Enter a reason for reopening or cancellation.",
        ));
    }
    Ok(())
}

fn state(row: &Value) -> Result<&str> {
    row["status"].as_str().ok_or(Error::Internal)
}

fn event<'a>(previous: &str, next: &'a str) -> &'a str {
    if previous == next { "edited" } else { next }
}

async fn history(
    conn: &mut PgConnection,
    kind: Kind,
    id: i64,
    actor: i64,
    event: &str,
    previous: Value,
) -> Result<()> {
    let query = format!("SELECT to_jsonb(t) FROM {} t WHERE id=$1", kind.table());
    let after: Value = sqlx::query_scalar(&query)
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
    let assignees = assigned(conn, kind, id).await?;
    record(
        conn,
        kind,
        id,
        actor,
        event,
        json!({"record":after,"previous":previous,"assignee_ids":assignees}),
    )
    .await
}
