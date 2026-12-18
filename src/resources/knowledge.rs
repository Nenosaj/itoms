use super::*;
use crate::tickets;
use axum::{
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    routing::{get, post},
};
use serde::Deserialize;
use sqlx::PgConnection;

// A supplementary Unicode character can occupy 12 bytes in escaped JSON.
const LIMIT: usize = 12 * (32_000 + 160 + 600 + 80 + 12 * 40 + 8 * 2048) + 8192;

pub(super) fn routes() -> Router<Arc<Auth>> {
    Router::new()
        .route("/api/knowledge", get(list).post(create))
        .route("/api/knowledge/{id}", get(detail).put(update))
        .route("/api/knowledge/{id}/revisions", get(revisions))
        .route("/api/knowledge/{id}/revisions/{revision}", get(revision))
        .route(
            "/api/knowledge/{id}/revisions/{revision}/restore",
            post(restore),
        )
        .route("/api/knowledge/{id}/attachments", post(upload))
        .route(
            "/api/knowledge/{id}/attachments/{attachment}",
            get(download),
        )
        .route("/api/knowledge/links/{kind}/{id}", get(backlinks))
        .route("/api/knowledge/targets", get(targets))
        .layer(DefaultBodyLimit::max(LIMIT))
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Ticket,
    Problem,
    Change,
    Task,
    Project,
    Finding,
    Risk,
    MaintenanceSchedule,
    MaintenanceTemplate,
}

impl Kind {
    fn source(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Ticket => ("tickets", "ticket_id", "IT"),
            Self::Problem => ("problems", "problem_id", "PRB"),
            Self::Change => ("changes", "change_id", "CHG"),
            Self::Task => ("tasks", "task_id", "TSK"),
            Self::Project => ("projects", "project_id", "PRJ"),
            Self::Finding => ("findings", "finding_id", "FND"),
            Self::Risk => ("risks", "risk_id", "RSK"),
            Self::MaintenanceSchedule => ("maintenance_schedules", "maintenance_schedule_id", "PM"),
            Self::MaintenanceTemplate => (
                "maintenance_templates",
                "maintenance_template_id",
                "Template",
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
struct Link {
    kind: Kind,
    record_id: i64,
}

#[derive(Deserialize)]
struct TargetFilters {
    kind: Kind,
    q: String,
}

async fn targets(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Query(filters): Query<TargetFilters>,
) -> Result<Json<Vec<Value>>> {
    let query = search(&filters.q)?;
    if query.is_empty() {
        return Ok(Json(vec![]));
    }
    let (table, _, prefix) = filters.kind.source();
    let (from, title) = if matches!(filters.kind, Kind::MaintenanceSchedule) {
        (
            "maintenance_schedules s JOIN maintenance_templates t ON t.id=s.template_id",
            "t.title",
        )
    } else {
        (table, "s.title")
    };
    let from = if matches!(filters.kind, Kind::MaintenanceSchedule) {
        from.to_owned()
    } else {
        format!("{from} s")
    };
    let reference = if prefix == "Template" {
        "'Template ' || s.id".to_owned()
    } else {
        format!("'{prefix}-' || lpad(s.id::text,greatest(6,length(s.id::text)),'0')")
    };
    Ok(Json(sqlx::query_scalar(&format!(
        "SELECT to_jsonb(r) FROM (SELECT s.id AS record_id,{title} AS title,{reference} AS reference FROM {from}) r
         WHERE strpos(lower(r.title),lower($1))>0 OR strpos(lower(r.reference),lower($1))>0
         ORDER BY record_id DESC LIMIT 20",
    )).bind(query).fetch_all(&auth.pool).await?))
}

#[derive(Deserialize)]
struct Filters {
    #[serde(default)]
    q: String,
    article_type: Option<String>,
    status: Option<String>,
    category: Option<String>,
    page: Option<i64>,
}

fn state(s: &str) -> bool {
    matches!(s, "draft" | "published" | "archived")
}
fn article_type(s: &str) -> bool {
    matches!(
        s,
        "sop" | "troubleshooting" | "known_error" | "technical" | "reference"
    )
}

const CURRENT: &str =
    "knowledge_articles a JOIN knowledge_revisions r ON r.article_id=a.id AND r.version=a.version";
const REFERENCE: &str = "'KB-' || lpad(a.id::text,greatest(6,length(a.id::text)),'0')";

async fn list(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Query(filters): Query<Filters>,
) -> Result<Json<Value>> {
    if filters
        .article_type
        .as_deref()
        .is_some_and(|kind| !article_type(kind))
        || filters
            .status
            .as_deref()
            .is_some_and(|status| !state(status))
        || filters
            .category
            .as_deref()
            .is_some_and(|category| !field(category, 80, true))
    {
        return Err(Error::Invalid("Choose valid article filters."));
    }
    let rows: Vec<Value> = sqlx::query_scalar(&format!(
        "SELECT jsonb_build_object('id',a.id,'reference',{REFERENCE},'title',r.title,'summary',r.summary,
         'article_type',r.article_type,'category',r.category,'tags',r.tags,'status',r.status,'updated_at',r.updated_at)
         FROM {CURRENT} WHERE ($1::text IS NULL OR r.article_type=$1) AND ($2::text IS NULL OR r.status=$2)
         AND ($2 IS NOT NULL OR r.status<>'archived') AND ($3::text IS NULL OR lower(r.category)=lower($3))
         AND strpos(lower(concat_ws(' ',{REFERENCE},r.title,r.summary,r.content,r.category,array_to_string(r.tags,' '))),lower($4))>0
         ORDER BY r.updated_at DESC,a.id DESC LIMIT 26 OFFSET $5",
    )).bind(filters.article_type).bind(filters.status).bind(filters.category)
        .bind(search(&filters.q)?).bind(page(filters.page)?).fetch_all(&auth.pool).await?;
    Ok(Json(
        json!({"more":rows.len()>25,"items":&rows[..rows.len().min(25)]}),
    ))
}

async fn read(conn: &mut PgConnection, id: i64) -> Result<Value> {
    sqlx::query_scalar(&format!(
        "SELECT (to_jsonb(r)-'article_id') || jsonb_build_object('id',a.id,'reference',{REFERENCE},
          'author',author.username,'editor',editor.username,'created_at',a.created_at,
          'links',coalesce((SELECT jsonb_agg(jsonb_build_object('kind',l.kind,'record_id',l.record_id,'reference',l.reference)
                                    ORDER BY l.kind,l.record_id) FROM knowledge_link_display l WHERE l.article_id=a.id),'[]'),
          'attachments',coalesce((SELECT jsonb_agg(jsonb_build_object('id',f.id,'filename',f.filename,'created_at',f.created_at)
                                       ORDER BY f.id) FROM knowledge_attachments f WHERE f.article_id=a.id),'[]'))
         FROM {CURRENT} JOIN auth_users author ON author.id=a.author_id
         JOIN auth_users editor ON editor.id=r.editor_id WHERE a.id=$1",
    )).bind(id).fetch_optional(conn).await?.ok_or(Error::Missing)
}

async fn detail(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path(id): Path<i64>,
) -> Result<Json<Value>> {
    Ok(Json(read(&mut *auth.pool.acquire().await?, id).await?))
}

#[derive(Deserialize)]
struct Article {
    title: String,
    summary: String,
    article_type: String,
    category: String,
    tags: Vec<String>,
    content: String,
    references_url: Vec<String>,
    status: String,
    #[serde(default)]
    links: Vec<Link>,
}

impl Article {
    fn validate(&mut self) -> Result<()> {
        if !field(&self.title, 160, true)
            || !field(&self.summary, 600, true)
            || !field(&self.category, 80, true)
            || !field(&self.content, 32_000, true)
            || !state(&self.status)
            || !article_type(&self.article_type)
            || self.tags.len() > 12
            || self.tags.iter().any(|tag| !field(tag, 40, true))
            || self.references_url.len() > 8
            || self.references_url.iter().any(|url| !valid_url(url))
            || self.links.len() > 30
            || self.links.iter().any(|link| link.record_id <= 0)
        {
            return Err(Error::Invalid(
                "Enter valid article fields, up to 12 tags, 8 HTTP(S) references and 30 linked records.",
            ));
        }
        self.links.sort_unstable();
        self.links.dedup();
        Ok(())
    }
}

async fn insert(
    conn: &mut PgConnection,
    id: i64,
    version: i64,
    actor: i64,
    data: &Article,
) -> Result<()> {
    sqlx::query("INSERT INTO knowledge_revisions(article_id,version,editor_id,title,summary,article_type,category,tags,content,references_url,status)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)")
        .bind(id).bind(version).bind(actor).bind(data.title.trim()).bind(data.summary.trim()).bind(&data.article_type)
        .bind(data.category.trim()).bind(data.tags.iter().map(|tag| tag.trim()).collect::<Vec<_>>())
        .bind(&data.content).bind(&data.references_url).bind(&data.status).execute(&mut *conn).await?;
    sqlx::query("DELETE FROM knowledge_links WHERE article_id=$1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    for link in &data.links {
        let (_, column, _) = link.kind.source();
        sqlx::query(&format!(
            "INSERT INTO knowledge_links(article_id,{column}) VALUES($1,$2)"
        ))
        .bind(id)
        .bind(link.record_id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn create(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Json(mut data): Json<Article>,
) -> Result<(StatusCode, Json<Value>)> {
    data.validate()?;
    let mut tx = write(&auth.pool, &staff).await?;
    let id: i64 =
        sqlx::query_scalar("INSERT INTO knowledge_articles(author_id) VALUES($1) RETURNING id")
            .bind(staff.id)
            .fetch_one(&mut *tx)
            .await?;
    insert(&mut tx, id, 1, staff.id, &data).await?;
    audit(
        &mut tx,
        AuditRecord::Knowledge,
        id,
        staff.id,
        "knowledge_created",
        json!({"after_version":1,"after_status":data.status}),
    )
    .await?;
    let row = read(&mut tx, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn lock(conn: &mut PgConnection, id: i64) -> Result<i64> {
    sqlx::query_scalar("SELECT version FROM knowledge_articles WHERE id=$1 FOR UPDATE")
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(Error::Missing)
}

async fn current_status(conn: &mut PgConnection, id: i64, version: i64) -> Result<String> {
    Ok(sqlx::query_scalar(
        "SELECT status FROM knowledge_revisions WHERE article_id=$1 AND version=$2",
    )
    .bind(id)
    .bind(version)
    .fetch_one(conn)
    .await?)
}

async fn advance(conn: &mut PgConnection, id: i64, version: i64) -> Result<()> {
    sqlx::query("UPDATE knowledge_articles SET version=$2 WHERE id=$1")
        .bind(id)
        .bind(version)
        .execute(conn)
        .await?;
    Ok(())
}

#[derive(Deserialize)]
struct Edit {
    version: i64,
    #[serde(flatten)]
    article: Article,
}

async fn update(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(mut input): Json<Edit>,
) -> Result<Json<Value>> {
    input.article.validate()?;
    let mut tx = write(&auth.pool, &staff).await?;
    let version = lock(&mut tx, id).await?;
    if version != input.version {
        return Err(Error::Stale);
    }
    let previous = current_status(&mut tx, id, version).await?;
    insert(&mut tx, id, version + 1, staff.id, &input.article).await?;
    advance(&mut tx, id, version + 1).await?;
    audit(&mut tx,AuditRecord::Knowledge,id,staff.id,"knowledge_updated",
        json!({"before_version":version,"after_version":version+1,"before_status":previous,"after_status":input.article.status})).await?;
    let row = read(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(row))
}

#[derive(Deserialize)]
struct Version {
    version: i64,
}
#[derive(Deserialize)]
struct Page {
    page: Option<i64>,
}

async fn revisions(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path(id): Path<i64>,
    Query(query): Query<Page>,
) -> Result<Json<Value>> {
    let rows: Vec<Value> = sqlx::query_scalar(
        "SELECT jsonb_build_object('version',r.version,'title',r.title,'status',r.status,'updated_at',r.updated_at,'editor',u.username)
         FROM knowledge_revisions r JOIN auth_users u ON u.id=r.editor_id
         WHERE r.article_id=$1 ORDER BY r.version DESC LIMIT 26 OFFSET $2",
    ).bind(id).bind(page(query.page)?).fetch_all(&auth.pool).await?;
    Ok(Json(
        json!({"more":rows.len()>25,"items":&rows[..rows.len().min(25)]}),
    ))
}

async fn revision(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path((id, version)): Path<(i64, i64)>,
) -> Result<Json<Value>> {
    let row = sqlx::query_scalar(
        "SELECT to_jsonb(r) || jsonb_build_object('editor',u.username) FROM knowledge_revisions r
         JOIN auth_users u ON u.id=r.editor_id WHERE r.article_id=$1 AND r.version=$2",
    )
    .bind(id)
    .bind(version)
    .fetch_optional(&auth.pool)
    .await?
    .ok_or(Error::Missing)?;
    Ok(Json(row))
}

async fn restore(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path((id, source)): Path<(i64, i64)>,
    Json(input): Json<Version>,
) -> Result<Json<Value>> {
    let mut tx = write(&auth.pool, &staff).await?;
    let version = lock(&mut tx, id).await?;
    if version != input.version {
        return Err(Error::Stale);
    }
    if source >= version {
        return Err(Error::Invalid("Select an earlier revision."));
    }
    let status = current_status(&mut tx, id, version).await?;
    let inserted = sqlx::query(
        "INSERT INTO knowledge_revisions(article_id,version,editor_id,title,summary,article_type,category,tags,content,references_url,status)
         SELECT article_id,$3,$4,title,summary,article_type,category,tags,content,references_url,$5
         FROM knowledge_revisions WHERE article_id=$1 AND version=$2",
    ).bind(id).bind(source).bind(version+1).bind(staff.id).bind(&status).execute(&mut *tx).await?.rows_affected();
    if inserted == 0 {
        return Err(Error::Missing);
    }
    advance(&mut tx, id, version + 1).await?;
    audit(
        &mut tx,
        AuditRecord::Knowledge,
        id,
        staff.id,
        "knowledge_restored",
        json!({"before_version":version,"after_version":version+1,"restored_from":source}),
    )
    .await?;
    let row = read(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(row))
}

#[derive(Deserialize)]
struct FileName {
    name: String,
}

async fn upload(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Query(query): Query<FileName>,
    request: Request,
) -> std::result::Result<(StatusCode, Json<Value>), Response> {
    let (_permit, bytes) = tickets::read_attachment(&query.name, request)
        .await
        .map_err(IntoResponse::into_response)?;
    async {
        let mut tx = write(&auth.pool,&staff).await?;
        lock(&mut tx,id).await?;
        let attachment: i64 = sqlx::query_scalar(
            "INSERT INTO knowledge_attachments(article_id,actor_id,filename,file_bytes) VALUES($1,$2,$3,$4) RETURNING id",
        ).bind(id).bind(staff.id).bind(query.name).bind(bytes.as_ref()).fetch_one(&mut *tx).await.map_err(Error::from)?;
        audit(&mut tx,AuditRecord::Knowledge,id,staff.id,"knowledge_attachment_added",json!({"attachment_id":attachment})).await?;
        tx.commit().await.map_err(Error::from)?;
        Ok::<_, Error>((StatusCode::CREATED, Json(json!({"id":attachment}))))
    }.await.map_err(IntoResponse::into_response)
}

async fn download(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path((id, file)): Path<(i64, i64)>,
) -> std::result::Result<Response, Response> {
    let permit = tickets::transfer_slot().map_err(IntoResponse::into_response)?;
    let (name, bytes) = sqlx::query_as(
        "SELECT filename,file_bytes FROM knowledge_attachments WHERE article_id=$1 AND id=$2",
    )
    .bind(id)
    .bind(file)
    .fetch_optional(&auth.pool)
    .await
    .map_err(|error| Error::from(error).into_response())?
    .ok_or_else(|| Error::Missing.into_response())?;
    tickets::attachment_response(name, bytes, permit).map_err(IntoResponse::into_response)
}

async fn backlinks(
    State(auth): State<Arc<Auth>>,
    _staff: Staff,
    Path((kind, id)): Path<(Kind, i64)>,
    Query(query): Query<Page>,
) -> Result<Json<Value>> {
    let (_, column, _) = kind.source();
    let rows: Vec<Value> = sqlx::query_scalar(&format!(
        "SELECT jsonb_build_object('id',a.id,'reference',{REFERENCE},'title',r.title,'status',r.status)
         FROM {CURRENT} JOIN knowledge_links l ON l.article_id=a.id
         WHERE l.{column}=$1 ORDER BY r.updated_at DESC,a.id DESC LIMIT 26 OFFSET $2",
    )).bind(id).bind(page(query.page)?).fetch_all(&auth.pool).await?;
    Ok(Json(
        json!({"more":rows.len()>25,"items":&rows[..rows.len().min(25)]}),
    ))
}
