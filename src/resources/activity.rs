use super::*;
use axum::{
    extract::{Path, Query, State},
    routing::get,
};
use serde::Deserialize;

pub(super) fn routes() -> Router<Arc<Auth>> {
    Router::new()
        .route("/api/activity", get(list))
        .route("/api/activity/{id}", get(detail))
}

#[derive(Deserialize)]
struct Filters {
    #[serde(default)]
    q: String,
    actor: Option<String>,
    module: Option<String>,
    action: Option<String>,
    from: Option<String>,
    to: Option<String>,
    page: Option<i64>,
}

async fn list(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Query(filters): Query<Filters>,
) -> Result<Json<Value>> {
    for date in [&filters.from, &filters.to].into_iter().flatten() {
        if !crate::tasks::valid_date(date) {
            return Err(Error::Invalid("Use valid Manila calendar dates."));
        }
    }
    if matches!((&filters.from,&filters.to), (Some(from),Some(to)) if from>to) {
        return Err(Error::Invalid(
            "End date must be on or after the start date.",
        ));
    }
    for filter in [&filters.actor, &filters.module, &filters.action]
        .into_iter()
        .flatten()
    {
        if !field(filter, 80, true) {
            return Err(Error::Invalid("A filter is invalid."));
        }
    }
    let rows: Vec<Value> = sqlx::query_scalar(
        "WITH input AS (SELECT $1::text::date AS first,$2::text::date AS last,
                                (now() AT TIME ZONE 'Asia/Manila')::date AS today)
         SELECT to_jsonb(a)-'details' FROM activity_log a CROSS JOIN input i
         WHERE ($3 OR a.module NOT IN ('security','settings'))
         AND a.occurred_at >= (coalesce(i.first,i.last-29,i.today-29)::timestamp AT TIME ZONE 'Asia/Manila')
         AND a.occurred_at < ((coalesce(i.last,i.first+29,i.today)+1)::timestamp AT TIME ZONE 'Asia/Manila')
         AND ($4::text IS NULL OR a.actor=$4) AND ($5::text IS NULL OR a.module=$5)
         AND ($6::text IS NULL OR a.action=$6)
         AND strpos(lower(concat_ws(' ',a.actor,a.subject,a.module,a.action,a.reference,a.outcome)),lower($7))>0
         ORDER BY a.occurred_at DESC,a.id DESC LIMIT 26 OFFSET $8",
    ).bind(filters.from).bind(filters.to).bind(staff.is_admin()).bind(filters.actor)
        .bind(filters.module).bind(filters.action).bind(search(&filters.q)?).bind(page(filters.page)?)
        .fetch_all(&auth.pool).await?;
    Ok(Json(
        json!({"more":rows.len()>25,"items":&rows[..rows.len().min(25)]}),
    ))
}

async fn detail(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
) -> Result<Json<Value>> {
    let row = sqlx::query_scalar(
        "SELECT to_jsonb(a) FROM activity_log a
         WHERE a.id=$1 AND ($2 OR a.module NOT IN ('security','settings'))",
    )
    .bind(id)
    .bind(staff.is_admin())
    .fetch_optional(&auth.pool)
    .await?
    .ok_or(Error::Missing)?;
    Ok(Json(row))
}
