use super::ticket_tests::{fixture, json_call, regression::Sandbox, send};
use axum::{
    Router,
    body::Body,
    http::{StatusCode, header},
};
use serde_json::{Value, json};

const ORIGIN: &str = "http://127.0.0.1:5173";

async fn batch_count(pool: &sqlx::PgPool, today: Option<&str>) -> crate::tasks::Result<i32> {
    let run = crate::maintenance::batch(pool, today, &mut Vec::new()).await?;
    assert!(!run.failed);
    Ok(run.generated)
}

async fn call(
    app: &Router,
    method: &str,
    path: &str,
    token: &str,
    fields: Value,
    expected: StatusCode,
) -> Value {
    let (status, value) = json_call(app, method, path, token, fields).await;
    assert_eq!(status, expected, "{method} {path}: {value}");
    value
}
async fn get(app: &Router, path: &str, token: &str) -> Value {
    call(app, "GET", path, token, Value::Null, StatusCode::OK).await
}
fn template(actor: i64) -> Value {
    json!({"title":"Synthetic routine inspection","description":"Record a synthetic observation","category":"Inspection",
        "procedure_reference":"SYNTHETIC-SOP","priority":"high","archived":false,"assignee_ids":[actor],
        "checklist":[{"label":"Required item","required":true},{"label":"Optional item","required":false}]})
}
fn schedule(template: i64) -> Value {
    json!({"template_id":template,"start_date":"2026-01-01","frequency":"daily","lead_days":2,"status":"active"})
}
fn task_edit(task: &Value, status: &str) -> Value {
    json!({"version":task["version"],"title":task["title"],"description":task["description"],
        "priority":task["priority"],"deadline":task["deadline"],"status":status,
        "assignee_ids":task["assignees"].as_array().unwrap().iter().map(|user|user["id"].clone()).collect::<Vec<_>>()})
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn preventive_maintenance_failed_schedules_do_not_starve_healthy_schedules() {
    Sandbox::with(|db| async move {
        let (actor, token) = fixture(&db.owner,"maintenance-fairness").await;
        let app=db.app();
        call(&app,"POST","/api/maintenance/templates",&token,template(actor),StatusCode::CREATED).await;
        sqlx::query("INSERT INTO maintenance_schedules(template_id,created_by,start_date,end_date,frequency,lead_days,next_date)
            SELECT 1,$1,'2026-01-01','2026-01-01','daily',0,'2026-01-01' FROM generate_series(1,21)")
            .bind(actor).execute(&db.owner).await.unwrap();
        sqlx::raw_sql("CREATE FUNCTION reject_unhealthy_schedule() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
            IF NEW.event='maintenance_generated' AND EXISTS (
                SELECT 1 FROM maintenance_occurrences WHERE task_id=NEW.task_id AND schedule_id<=20
            ) THEN RAISE EXCEPTION 'synthetic schedule failure'; END IF; RETURN NEW; END $$;
            CREATE TRIGGER reject_unhealthy BEFORE INSERT ON auth_audit FOR EACH ROW EXECUTE FUNCTION reject_unhealthy_schedule();")
            .execute(&db.owner).await.unwrap();
        let mut blocked=Vec::new();
        let first=crate::maintenance::batch(&db.runtime,Some("2026-01-01"),&mut blocked).await.unwrap();
        assert!(first.failed);
        assert_eq!((first.generated,blocked.len()),(0,20));
        let second=crate::maintenance::batch(&db.runtime,Some("2026-01-01"),&mut blocked).await.unwrap();
        assert_eq!(second.generated,1);
        assert!(blocked.is_empty());
        assert_eq!(sqlx::query_scalar::<_,i64>("SELECT schedule_id FROM maintenance_occurrences").fetch_one(&db.owner).await.unwrap(),21);
        sqlx::query("DROP TRIGGER reject_unhealthy ON auth_audit").execute(&db.owner).await.unwrap();
        let recovered=crate::maintenance::batch(&db.runtime,Some("2026-01-01"),&mut blocked).await.unwrap();
        assert_eq!(recovered.generated,20);
        assert!(!recovered.failed);
        assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM tasks").fetch_one(&db.owner).await.unwrap(),21);
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn preventive_maintenance_worker_runs_at_startup_periodically_and_after_restart() {
    use std::time::Duration;
    Sandbox::with(|db| async move {
        let (actor,token)=fixture(&db.owner,"maintenance-worker").await;
        let app=db.app();
        call(&app,"POST","/api/maintenance/templates",&token,template(actor),StatusCode::CREATED).await;
        sqlx::query("INSERT INTO maintenance_schedules(template_id,created_by,start_date,end_date,frequency,lead_days,next_date,status)
            SELECT 1,$1,d,d,'daily',0,d,CASE WHEN n=1 THEN 'active' ELSE 'paused' END
            FROM generate_series(1,3) n CROSS JOIN (SELECT (now() AT TIME ZONE 'Asia/Manila')::date-1 AS d) day")
            .bind(actor).execute(&db.owner).await.unwrap();
        async fn wait_for(pool:&sqlx::PgPool,count:i64) {
            tokio::time::timeout(Duration::from_secs(4),async {
                loop {
                    let generated:i64=sqlx::query_scalar("SELECT count(*) FROM maintenance_occurrences").fetch_one(pool).await.unwrap();
                    if generated==count {return;}
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            }).await.unwrap();
        }
        let worker=tokio::spawn(crate::maintenance::run_every(db.runtime.clone(),Duration::from_millis(100)));
        wait_for(&db.owner,1).await;
        sqlx::query("UPDATE maintenance_schedules SET status='active' WHERE id=2").execute(&db.owner).await.unwrap();
        wait_for(&db.owner,2).await;
        worker.abort();
        let _=worker.await;
        sqlx::query("UPDATE maintenance_schedules SET status='active' WHERE id=3").execute(&db.owner).await.unwrap();
        let restarted=tokio::spawn(crate::maintenance::run_every(db.runtime.clone(),Duration::from_secs(60)));
        wait_for(&db.owner,3).await;
        restarted.abort();
        let _=restarted.await;
        assert_eq!(batch_count(&db.runtime,None).await.unwrap(),0);
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn preventive_maintenance_recurrence_uses_original_anchors() {
    Sandbox::with(|db| async move {
        for (anchor, frequency, unit, step, index, expected) in [
            ("2024-01-31", "daily", None, None, 1, "2024-02-01"),
            ("2024-01-31", "weekly", None, None, 1, "2024-02-07"),
            ("2024-01-31", "monthly", None, None, 1, "2024-02-29"),
            ("2024-01-31", "monthly", None, None, 2, "2024-03-31"),
            ("2025-01-31", "monthly", None, None, 1, "2025-02-28"),
            ("2024-01-31", "quarterly", None, None, 1, "2024-04-30"),
            ("2024-01-31", "quarterly", None, None, 2, "2024-07-31"),
            ("2024-02-29", "annual", None, None, 1, "2025-02-28"),
            ("2024-02-29", "annual", None, None, 4, "2028-02-29"),
            (
                "2024-02-29",
                "custom",
                Some("days"),
                Some(10),
                2,
                "2024-03-20",
            ),
            (
                "2024-02-29",
                "custom",
                Some("weeks"),
                Some(2),
                2,
                "2024-03-28",
            ),
            (
                "2024-01-31",
                "custom",
                Some("months"),
                Some(3),
                1,
                "2024-04-30",
            ),
        ] {
            let date: String =
                sqlx::query_scalar("SELECT maintenance_date($1::text::date,$2,$3,$4,$5)::text")
                    .bind(anchor)
                    .bind(frequency)
                    .bind(unit)
                    .bind(step)
                    .bind(index)
                    .fetch_one(&db.runtime)
                    .await
                    .unwrap();
            assert_eq!(date, expected, "{frequency} {anchor} {index}");
        }
    })
    .await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn preventive_maintenance_generation_recovers_and_snapshots_without_duplicates() {
    Sandbox::with(|db| async move {
        let app=db.app();
        let (actor,token)=fixture(&db.owner,"maintenance-author").await;
        let fields=template(actor);
        let source=call(&app,"POST","/api/maintenance/templates",&token,fields.clone(),StatusCode::CREATED).await;
        let config=schedule(source["id"].as_i64().unwrap());
        let schedule=call(&app,"POST","/api/maintenance/schedules",&token,config,StatusCode::CREATED).await;
        assert_eq!(schedule["reference"],"PM-000001");
        assert_eq!(batch_count(&db.runtime,Some("2025-12-29")).await.unwrap(),0);
        sqlx::raw_sql("CREATE FUNCTION deny_generated() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
            IF NEW.event='maintenance_generated' THEN RAISE EXCEPTION 'test rollback'; END IF; RETURN NEW; END $$;
            CREATE TRIGGER maintenance_test_audit BEFORE INSERT ON auth_audit FOR EACH ROW EXECUTE FUNCTION deny_generated();")
            .execute(&db.owner).await.unwrap();
        assert!(crate::maintenance::batch(&db.runtime,Some("2025-12-30"),&mut Vec::new()).await.unwrap().failed);
        assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM tasks").fetch_one(&db.owner).await.unwrap(),0);
        assert_eq!(get(&app,"/api/maintenance/schedules/1",&token).await["record"]["next_date"],"2026-01-01");
        sqlx::query("DROP TRIGGER maintenance_test_audit ON auth_audit").execute(&db.owner).await.unwrap();
        let (a,b)=tokio::join!(batch_count(&db.runtime,Some("2025-12-30")),batch_count(&db.runtime,Some("2025-12-30")));
        assert_eq!(a.unwrap()+b.unwrap(),1);
        assert_eq!(batch_count(&db.runtime,Some("2025-12-30")).await.unwrap(),0);
        let original=get(&app,"/api/tasks/2",&token).await;
        assert_eq!(original["maintenance"]["checklist"][0]["label"],"Required item");
        assert_eq!(original["assignees"][0]["id"],actor);
        let mut changed=fields;
        changed["version"]=source["version"].clone();
        changed["priority"]=json!("low");
        changed["procedure_reference"]=json!("SYNTHETIC-NEW");
        changed["checklist"]=json!([{"label":"New procedure item","required":true}]);
        call(&app,"PUT","/api/maintenance/templates/1",&token,changed,StatusCode::OK).await;
        let paused=call(&app,"PUT","/api/maintenance/schedules/1",&token,
            json!({"version":schedule["version"],"lead_days":2,"status":"paused"}),StatusCode::OK).await;
        assert_eq!(batch_count(&db.runtime,Some("2026-02-01")).await.unwrap(),0);
        call(&app,"PUT","/api/maintenance/schedules/1",&token,
            json!({"version":paused["version"],"lead_days":2,"status":"active","end_date":"2026-02-01"}),StatusCode::OK).await;
        assert_eq!(batch_count(&db.runtime,Some("2026-02-01")).await.unwrap(),20);
        assert_eq!(batch_count(&db.runtime,Some("2026-02-01")).await.unwrap(),11);
        assert_eq!(batch_count(&db.runtime,Some("2026-02-01")).await.unwrap(),0);
        let dates:(i64,i64,String,String)=sqlx::query_as("SELECT count(*),count(distinct task_id),min(original_date)::text,max(original_date)::text FROM maintenance_occurrences")
            .fetch_one(&db.owner).await.unwrap();
        assert_eq!(dates,(32,32,"2026-01-01".into(),"2026-02-01".into()));
        let unchanged=get(&app,"/api/tasks/2",&token).await;
        assert_eq!(unchanged["maintenance"]["procedure_reference"],"SYNTHETIC-SOP");
        assert_eq!(unchanged["priority"],"high");
        let new=get(&app,"/api/tasks/3",&token).await;
        assert_eq!(new["priority"],"low");
        assert_eq!(new["maintenance"]["checklist"][0]["label"],"New procedure item");
        let state=get(&app,"/api/maintenance/schedules/1",&token).await;
        assert!(state["before"].is_number());
        let archived=call(&app,"PUT","/api/maintenance/schedules/1",&token,
            json!({"version":state["record"]["version"],"lead_days":2,"status":"archived"}),StatusCode::OK).await;
        assert_eq!(archived["status"],"archived");
        assert_eq!(batch_count(&db.runtime,Some("2026-04-01")).await.unwrap(),0);
        assert_eq!(get(&app,"/api/tasks/2",&token).await["status"],"open");
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn preventive_maintenance_task_lifecycle_evidence_and_calendar_invariants() {
    Sandbox::with(|db| async move {
        let app=db.app();
        let (actor,token)=fixture(&db.owner,"maintenance-planner").await;
        let (peer,other)=fixture(&db.owner,"maintenance-executor").await;
        let day:String=sqlx::query_scalar("SELECT (statement_timestamp() AT TIME ZONE 'Asia/Manila')::date::text")
            .fetch_one(&db.owner).await.unwrap();
        let tomorrow:String=sqlx::query_scalar("SELECT ($1::text::date+1)::text").bind(&day).fetch_one(&db.owner).await.unwrap();
        call(&app,"GET","/api/maintenance","",Value::Null,StatusCode::UNAUTHORIZED).await;
        call(&app,"POST","/api/maintenance/templates",&token,template(actor),StatusCode::CREATED).await;
        call(&app,"POST","/api/maintenance/schedules",&token,json!({"template_id":1,"start_date":day,
            "frequency":"daily","lead_days":0,"status":"active","assignee_ids":[actor,peer]}),StatusCode::CREATED).await;
        let risk = call(&app,"POST","/api/risks",&token,json!({"title":"Synthetic maintenance risk","description":"Synthetic",
            "initial_likelihood":2,"initial_impact":3,"strategy":"mitigate"}),StatusCode::CREATED).await;
        call(&app,"PUT","/api/maintenance/schedules/1/links",&other,json!({"version":1,
            "kind":"risk","target_id":risk["record"]["id"],"linked":true}),StatusCode::OK).await;
        assert_eq!(get(&app,"/api/service-links/risk/1",&token).await["items"][0]["reference"],"PM-000001");
        let future=get(&app,&format!("/api/calendar?from={day}&to={tomorrow}&record_type=maintenance_schedule"),&token).await;
        assert_eq!(future["items"][0]["kind"],"maintenance_schedule");
        assert_eq!(batch_count(&db.runtime,None).await.unwrap(),1);
        let path="/api/tasks/1";
        let task=get(&app,path,&other).await;
        assert_eq!(task["maintenance"]["reference"],"PM-000001");
        call(&app,"PUT",path,&other,task_edit(&task,"done"),StatusCode::BAD_REQUEST).await;
        let mut fix=task_edit(&task,"in_progress");
        fix["deadline"]=json!("2027-01-01");
        call(&app,"PUT",path,&other,fix,StatusCode::BAD_REQUEST).await;
        call(&app,"PUT","/api/tasks/1/membership",&token,json!({"version":task["version"],"membership":{}}),StatusCode::BAD_REQUEST).await;
        call(&app,"PUT","/api/tasks/1/prerequisites",&token,json!({"version":task["version"],"prerequisite_ids":[]}),StatusCode::BAD_REQUEST).await;
        let mut skip=task_edit(&task,"cancelled");
        skip["cancellation_reason"]=json!("Synthetic improper route");
        call(&app,"PUT",path,&other,skip,StatusCode::BAD_REQUEST).await;
        let page=get(&app,&format!("/api/calendar?from={day}&to={tomorrow}"),&token).await;
        assert_eq!(page["items"].as_array().unwrap().len(),1);
        assert_eq!(page["items"][0]["kind"],"maintenance_occurrence");
        let own=get(&app,"/api/workspace",&other).await;
        assert_eq!(own["sections"]["tasks"]["total"],1);
        assert_eq!(own["sections"]["maintenance_upcoming"]["total"],7);
        let rows=own["sections"]["maintenance_upcoming"]["items"].as_array().unwrap();
        assert_eq!(rows.iter().map(|row|row["key"].as_str().unwrap()).collect::<std::collections::BTreeSet<_>>().len(),7);
        let active=call(&app,"PUT",path,&other,task_edit(&task,"in_progress"),StatusCode::OK).await;
        let checklist="/api/maintenance/tasks/1";
        let progress=call(&app,"PUT",checklist,&other,json!({"version":active["version"],"completed_items":[1],"completion_notes":"Synthetic result"}),StatusCode::OK).await;
        call(&app,"PUT",checklist,&other,json!({"version":active["version"],"completed_items":[],"completion_notes":""}),StatusCode::CONFLICT).await;
        let upload=format!("/api/maintenance/tasks/1/evidence?name=result.txt&version={}",progress["version"]);
        let (status,_,bytes)=send(&app,"POST",&upload,&other,ORIGIN,Body::from("Synthetic evidence")).await;
        assert_eq!(status,StatusCode::CREATED);
        let ready:Value=serde_json::from_slice(&bytes).unwrap();
        let download="/api/maintenance/tasks/1/evidence/1";
        assert_eq!(send(&app,"GET",download,"",ORIGIN,Body::empty()).await.0,StatusCode::UNAUTHORIZED);
        let (status,headers,_)=send(&app,"GET",download,&token,ORIGIN,Body::empty()).await;
        assert_eq!(status,StatusCode::OK);
        assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS],"nosniff");
        let done=call(&app,"PUT",path,&other,task_edit(&ready,"done"),StatusCode::OK).await;
        assert_eq!(done["completed_by"],peer);
        assert_eq!(get(&app,"/api/dashboard",&token).await["sections"]["maintenance_completed"]["total"],1);
        assert_eq!(get(&app,"/api/dashboard",&token).await["sections"]["accomplishments"]["total"],1);
        call(&app,"PUT",path,&other,task_edit(&done,"open"),StatusCode::BAD_REQUEST).await;
        let action="/api/maintenance/tasks/1/disposition";
        let reopened=call(&app,"POST",action,&token,json!({"version":done["version"],"action":"reopen","reason":"Synthetic follow-up"}),StatusCode::OK).await;
        assert_eq!(reopened["maintenance"]["completed_items"],json!([]));
        assert_eq!(reopened["maintenance"]["activity"][0]["details"]["previous_completion"]["completed_by"],peer);
        let changed=call(&app,"POST",action,&other,json!({"version":reopened["version"],"action":"reschedule","reason":"Synthetic conflict","date":tomorrow}),StatusCode::OK).await;
        assert_eq!(changed["deadline"],tomorrow);
        assert_eq!(changed["maintenance"]["original_date"],day);
        assert_eq!(batch_count(&db.runtime,Some(&tomorrow)).await.unwrap(),1);
        assert_eq!(batch_count(&db.runtime,Some(&tomorrow)).await.unwrap(),0);
        assert_eq!(get(&app,"/api/tasks/2",&other).await["maintenance"]["original_date"],tomorrow);
        let ids:Vec<i64>=sqlx::query_scalar("SELECT task_id FROM maintenance_occurrences WHERE original_date=$1::text::date")
            .bind(&day).fetch_all(&db.owner).await.unwrap();
        assert_eq!(ids,[1]);
        call(&app,"POST",action,&other,json!({"version":changed["version"],"action":"skip","reason":" "}),StatusCode::BAD_REQUEST).await;
        let skipped=call(&app,"POST",action,&other,json!({"version":changed["version"],"action":"skip","reason":"Synthetic skip"}),StatusCode::OK).await;
        assert_eq!(skipped["status"],"cancelled");
        assert_eq!(get(&app,"/api/risks/1",&other).await["record"]["status"],"identified");
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn preventive_maintenance_json_accepts_escaped_limits_and_rejects_oversize() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (owner, token) = fixture(&db.owner, "maintenance-unicode").await;
        let mut fields = template(owner);
        fields["title"] = json!("🧪".repeat(160));
        fields["description"] = json!("🧪".repeat(8000));
        fields["category"] = json!("🧪".repeat(80));
        fields["procedure_reference"] = json!("🧪".repeat(240));
        fields["checklist"] = json!(
            (0..24)
                .map(|_| json!({"label":"🧪".repeat(240),"required":true}))
                .collect::<Vec<_>>()
        );
        let path = "/api/maintenance/templates";
        let escaped = fields.to_string().replace('🧪', r"\ud83e\uddea");
        assert_eq!(
            send(&app, "POST", path, &token, ORIGIN, Body::from(escaped))
                .await
                .0,
            StatusCode::CREATED
        );
        fields["title"] = json!("🧪".repeat(161));
        call(&app, "POST", path, &token, fields, StatusCode::BAD_REQUEST).await;
        assert_eq!(
            send(
                &app,
                "POST",
                path,
                &token,
                ORIGIN,
                Body::from(" ".repeat(1024 * 1024))
            )
            .await
            .0,
            StatusCode::PAYLOAD_TOO_LARGE
        );
    })
    .await;
}
