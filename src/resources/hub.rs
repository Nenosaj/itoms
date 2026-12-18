use super::*;
use axum::{
    extract::{DefaultBodyLimit, Path, Query, State},
    routing::get,
};
use serde::Deserialize;

const LIMIT: usize = 12 * (120 + 600 + 80 + 2048) + 4096;

pub(super) fn routes() -> Router<Arc<Auth>> {
    Router::new()
        .route("/api/applications", get(list).post(create))
        .route("/api/applications/{id}", get(detail).put(update))
        .layer(DefaultBodyLimit::max(LIMIT))
}

#[derive(Deserialize)]
struct Filters {
    #[serde(default)]
    q: String,
    archived: Option<bool>,
    page: Option<i64>,
}

async fn list(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Query(filters): Query<Filters>,
) -> Result<Json<Value>> {
    let rows: Vec<Value> = sqlx::query_scalar(
        "SELECT to_jsonb(h) FROM hub_entries h WHERE archived=$1
         AND strpos(lower(concat_ws(' ',name,category,description)),lower($2))>0
         ORDER BY lower(category),display_order,lower(name),id LIMIT 26 OFFSET $3",
    )
    .bind(filters.archived.unwrap_or(false))
    .bind(search(&filters.q)?)
    .bind(page(filters.page)?)
    .fetch_all(&auth.pool)
    .await?;
    Ok(Json(
        json!({"more":rows.len()>25,"items":&rows[..rows.len().min(25)]}),
    ))
}

#[derive(Deserialize)]
struct Entry {
    name: String,
    description: String,
    category: String,
    destination: String,
    icon: String,
    display_order: i32,
    archived: bool,
}

impl Entry {
    fn validate(&self) -> Result<()> {
        if !field(&self.name, 120, true)
            || !field(&self.description, 600, false)
            || !field(&self.category, 80, true)
            || !valid_url(&self.destination)
            || !(0..=10_000).contains(&self.display_order)
            || !matches!(
                self.icon.as_str(),
                "globe" | "server" | "folder" | "book" | "shield" | "monitor"
            )
        {
            return Err(Error::Invalid(
                "Enter a name, category, HTTP or HTTPS destination, supported icon, and display order from 0 to 10000.",
            ));
        }
        Ok(())
    }
}

async fn detail(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path(id): Path<i64>,
) -> Result<Json<Value>> {
    let row = sqlx::query_scalar("SELECT to_jsonb(h) FROM hub_entries h WHERE id=$1")
        .bind(id)
        .fetch_optional(&auth.pool)
        .await?
        .ok_or(Error::Missing)?;
    Ok(Json(row))
}

async fn create(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Json(entry): Json<Entry>,
) -> Result<(StatusCode, Json<Value>)> {
    entry.validate()?;
    let mut tx = write(&auth.pool, &staff).await?;
    let (id, row): (i64,Value) = sqlx::query_as(
        "INSERT INTO hub_entries AS h(name,description,category,destination,icon,display_order,archived)
         VALUES($1,$2,$3,$4,$5,$6,$7) RETURNING id,to_jsonb(h)",
    ).bind(entry.name.trim()).bind(entry.description.trim()).bind(entry.category.trim()).bind(&entry.destination)
        .bind(entry.icon).bind(entry.display_order).bind(entry.archived).fetch_one(&mut *tx).await?;
    audit(
        &mut tx,
        AuditRecord::Application,
        id,
        staff.id,
        "application_created",
        json!({"after_active":!entry.archived,"after_order":entry.display_order,"after_version":1}),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(row)))
}

#[derive(Deserialize)]
struct Edit {
    version: i64,
    #[serde(flatten)]
    entry: Entry,
}

async fn update(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(input): Json<Edit>,
) -> Result<Json<Value>> {
    let entry = input.entry;
    entry.validate()?;
    let mut tx = write(&auth.pool, &staff).await?;
    let (version, previous_archived, order): (i64, bool, i32) = sqlx::query_as(
        "SELECT version,archived,display_order FROM hub_entries WHERE id=$1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::Missing)?;
    if version != input.version {
        return Err(Error::Stale);
    }
    let row = sqlx::query_scalar(
        "UPDATE hub_entries h SET name=$2,description=$3,category=$4,destination=$5,icon=$6,display_order=$7,archived=$8,version=version+1
         WHERE id=$1 RETURNING to_jsonb(h)",
    ).bind(id).bind(entry.name.trim()).bind(entry.description.trim()).bind(entry.category.trim()).bind(&entry.destination)
        .bind(entry.icon).bind(entry.display_order).bind(entry.archived).fetch_one(&mut *tx).await?;
    audit(&mut tx,AuditRecord::Application,id,staff.id,"application_updated",
        json!({"before_active":!previous_archived,"after_active":!entry.archived,"before_order":order,"after_order":entry.display_order,
               "before_version":version,"after_version":version+1})).await?;
    tx.commit().await?;
    Ok(Json(row))
}
