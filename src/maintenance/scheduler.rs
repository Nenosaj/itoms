use super::{Scope, record};
use crate::tasks::{Result, assign};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool, Row, postgres::PgRow};
use std::time::Duration;

const BATCH_SIZE: usize = 20;

pub(crate) async fn run(pool: PgPool) {
    run_every(pool, Duration::from_secs(30)).await;
}

pub(crate) async fn run_every(pool: PgPool, period: Duration) {
    let mut ticks = tokio::time::interval(period);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut blocked = Vec::new();
    loop {
        ticks.tick().await;
        let result = batch(&pool, None, &mut blocked).await;
        let (generated, failed) =
            result.map_or((0, true), |report| (report.generated, report.failed));
        if failed {
            eprintln!("maintenance scheduler: generation failed; retrying on the next tick");
        }
        let update = sqlx::query(
            "UPDATE maintenance_scheduler SET last_run=clock_timestamp(),
            last_success=CASE WHEN $1 THEN last_success ELSE clock_timestamp() END,
            failed=$1,generated=$2 WHERE singleton",
        )
        .bind(failed)
        .bind(generated)
        .execute(&pool)
        .await;
        if update.is_err() {
            eprintln!("maintenance scheduler: run status was not persisted");
        }
    }
}

#[derive(Default)]
pub(crate) struct Batch {
    pub(crate) generated: i32,
    pub(crate) failed: bool,
}

pub(crate) async fn batch(
    pool: &PgPool,
    today: Option<&str>,
    blocked: &mut Vec<i64>,
) -> Result<Batch> {
    let mut report = Batch {
        failed: !blocked.is_empty(),
        ..Batch::default()
    };
    for _ in 0..BATCH_SIZE {
        match generate_one(pool, today, blocked).await? {
            Attempt::Generated => report.generated += 1,
            Attempt::Failed(id) => {
                blocked.push(id);
                report.failed = true;
            }
            Attempt::Drained => {
                // Retry failed dates on a later tick after giving the other
                // schedules a chance, even if a tick ended at its batch limit.
                blocked.clear();
                break;
            }
        }
    }
    Ok(report)
}

enum Attempt {
    Generated,
    Failed(i64),
    Drained,
}

async fn generate_one(pool: &PgPool, today: Option<&str>, blocked: &[i64]) -> Result<Attempt> {
    let mut tx = pool.begin().await?;
    // Lock the schedule that owns the recurrence cursor. Lock the template in
    // the same statement so the chosen assignment and snapshot share a version.
    let Some(source)=sqlx::query("SELECT s.id,s.created_by,s.next_date::text AS occurrence_date,
        t.title,t.description,t.priority,t.procedure_reference,t.category,t.checklist,
        array_remove(CASE WHEN s.inherit_assignment THEN ARRAY[t.assignee_1,t.assignee_2]
                          ELSE ARRAY[s.assignee_1,s.assignee_2] END,NULL) AS assignee_ids
        FROM maintenance_schedules s JOIN maintenance_templates t ON t.id=s.template_id
        WHERE s.status='active' AND NOT t.archived
          AND s.id<>ALL($2::bigint[])
          AND s.next_date<=coalesce(s.end_date,date '9999-12-31')
          AND s.next_date<=coalesce($1::text::date,(statement_timestamp() AT TIME ZONE 'Asia/Manila')::date)+s.lead_days
        ORDER BY s.last_generated_at NULLS FIRST,s.next_date,s.id
        LIMIT 1 FOR UPDATE OF s SKIP LOCKED FOR SHARE OF t SKIP LOCKED")
        .bind(today).bind(blocked).fetch_optional(&mut *tx).await? else {
        tx.commit().await?;
        return Ok(Attempt::Drained);
    };
    let schedule: i64 = source.try_get("id")?;
    if generate_locked(&mut tx, &source, schedule).await.is_err() {
        tx.rollback().await?;
        return Ok(Attempt::Failed(schedule));
    }
    Ok(if tx.commit().await.is_ok() {
        Attempt::Generated
    } else {
        Attempt::Failed(schedule)
    })
}

async fn generate_locked(conn: &mut PgConnection, source: &PgRow, schedule: i64) -> Result<()> {
    let date: String = source.try_get("occurrence_date")?;
    let owner: i64 = source.try_get("created_by")?;
    let id = sqlx::query_scalar::<_, i64>(
        "INSERT INTO tasks(title,description,priority,deadline,created_by)
        VALUES ($1,$2,$3,$4::text::date,$5) RETURNING id",
    )
    .bind(source.try_get::<String, _>("title")?)
    .bind(source.try_get::<String, _>("description")?)
    .bind(source.try_get::<String, _>("priority")?)
    .bind(&date)
    .bind(owner)
    .fetch_one(&mut *conn)
    .await?;
    let assignees: Vec<i64> = source.try_get("assignee_ids")?;
    assign(conn, id, &assignees).await?;
    sqlx::query("INSERT INTO maintenance_occurrences(task_id,schedule_id,original_date,procedure_reference,category,checklist)
        VALUES ($1,$2,$3::text::date,$4,$5,$6)")
        .bind(id).bind(schedule).bind(&date).bind(source.try_get::<String,_>("procedure_reference")?)
        .bind(source.try_get::<String,_>("category")?).bind(source.try_get::<Value,_>("checklist")?).execute(&mut *conn).await?;
    record(
        conn,
        Scope::Task(id),
        None,
        "generated",
        json!({"original_date":date,"schedule_id":schedule}),
    )
    .await?;
    sqlx::query(
        "UPDATE maintenance_schedules SET next_number=next_number+1,
        next_date=maintenance_date(start_date,frequency,interval_unit,interval_count,next_number+1),
        last_generated_at=clock_timestamp() WHERE id=$1",
    )
    .bind(schedule)
    .execute(conn)
    .await?;
    Ok(())
}
