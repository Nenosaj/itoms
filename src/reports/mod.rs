mod export;
mod model;

use crate::auth::{self, Auth, Staff};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use model::{Filters, Report};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::Semaphore;

const SQL: &str = include_str!("report.sql");
const PAGE_SIZE: i64 = 25;
const EXPORT_LIMIT: i64 = 500;
static EXPORTS: Semaphore = Semaphore::const_new(2);

#[derive(Debug)]
enum Error {
    Auth(auth::Error),
    Invalid(String),
    Busy,
    Internal,
}
type Result<T> = std::result::Result<T, Error>;

impl From<auth::Error> for Error {
    fn from(error: auth::Error) -> Self {
        Self::Auth(error)
    }
}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        if matches!(error,sqlx::Error::Database(ref e) if e.code().as_deref()==Some("57014")) {
            Self::Busy
        } else {
            Self::Internal
        }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::Auth(error) => return error.into_response(),
            Self::Invalid(message) => (StatusCode::BAD_REQUEST, message),
            Self::Busy => (
                StatusCode::SERVICE_UNAVAILABLE,
                "The report is busy or took too long. Try a shorter date range or try again."
                    .into(),
            ),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "The report could not be generated.".into(),
            ),
        };
        (status, Json(json!({"error":message}))).into_response()
    }
}

pub(crate) fn routes() -> Router<Arc<Auth>> {
    Router::new()
        .route("/api/reports", get(view))
        .route("/api/reports/staff", get(people))
        .route("/api/reports/export/{format}", post(download))
}

async fn people(State(auth): State<Arc<Auth>>, _staff: Staff) -> Result<Json<Vec<Value>>> {
    let rows = sqlx::query_scalar(
        "SELECT jsonb_build_object('id',id,'username',username)
         FROM auth_users WHERE role IN ('admin','operator') ORDER BY active DESC,username,id LIMIT 250",
    ).fetch_all(&auth.pool).await?;
    Ok(Json(rows))
}

async fn calculate(
    auth: &Auth,
    staff: &Staff,
    filters: &Filters,
    offset: i64,
    limit: i64,
) -> Result<Report> {
    filters.validate()?;
    let mut tx = auth.pool.begin().await?;
    sqlx::query("SET LOCAL statement_timeout = '6s'")
        .execute(&mut *tx)
        .await?;
    staff.recheck(&mut tx).await?;
    let value: Value = sqlx::query_scalar(SQL)
        .bind(filters.report.key())
        .bind(filters.period.key())
        .bind(&filters.anchor)
        .bind(&filters.from)
        .bind(&filters.to)
        .bind(filters.person)
        .bind(filters.module.as_deref())
        .bind(filters.status.as_deref())
        .bind(filters.priority.as_deref())
        .bind(filters.category.as_deref())
        .bind(filters.assignment.key())
        .bind(filters.assignee)
        .bind(filters.detail.key())
        .bind(offset)
        .bind(limit)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    if let Some(message) = value["error"].as_str() {
        return Err(Error::Invalid(message.to_owned()));
    }
    let mut report: Report = serde_json::from_value(value).map_err(|_| Error::Internal)?;
    report.describe(filters, offset, limit);
    Ok(report)
}

async fn view(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Query(filters): Query<Filters>,
) -> Result<Json<Report>> {
    let page = filters.page.unwrap_or(1);
    if !(1..=400).contains(&page) {
        return Err(Error::Invalid("Page must be between 1 and 400.".into()));
    }
    Ok(Json(
        calculate(&auth, &staff, &filters, (page - 1) * PAGE_SIZE, PAGE_SIZE).await?,
    ))
}

async fn download(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(format): Path<export::Format>,
    Query(filters): Query<Filters>,
) -> Result<Response> {
    let permit = EXPORTS.try_acquire().map_err(|_| Error::Busy)?;
    let report = calculate(&auth, &staff, &filters, 0, EXPORT_LIMIT).await?;
    let filename = format!(
        "itoms-{}-{}-{}.{}",
        filters.report.key(),
        report.from,
        report.to,
        format.extension()
    );
    let bytes = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        export::render(format, &report)
    })
    .await
    .map_err(|_| Error::Internal)??;
    // Audit a successful render before releasing any bytes, with no filter or report contents in audit.
    let mut tx = auth.pool.begin().await?;
    staff.recheck(&mut tx).await?;
    sqlx::query("INSERT INTO auth_audit (event,actor_id) VALUES ($1,$2)")
        .bind(format!("report_export_{}", format.extension()))
        .bind(staff.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    let headers = [
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static(format.content_type()),
        ),
        (
            header::CONTENT_DISPOSITION,
            HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
                .map_err(|_| Error::Internal)?,
        ),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
    ];
    Ok((headers, bytes).into_response())
}
