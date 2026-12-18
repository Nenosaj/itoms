use super::ticket_tests::{fixture, json_call, regression::Sandbox, send};
use axum::{
    Router,
    body::Body,
    http::{StatusCode, header},
};
use serde_json::Value;
use sqlx::PgPool;
use std::io::{Cursor, Read};

const ORIGIN: &str = "http://127.0.0.1:5173";
const PERIOD: &str = "period=custom&from=2025-01-01&to=2025-01-02";

async fn report(app: &Router, token: &str, params: &str) -> Value {
    let (code, data) = json_call(
        app,
        "GET",
        &format!("/api/reports?{params}"),
        token,
        Value::Null,
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{params}: {data}");
    data
}

async fn seed(pool: &PgPool) {
    sqlx::raw_sql(r#"
        INSERT INTO tickets(created_by,quick,title,description,kind,requester,department,category,status,resolution_notes)
        VALUES (1,true,'=SUM(1,2) – Café 記録','Synthetic details','incident','Synthetic','Lab','Network','reopened',NULL),
               (1,true,'Cancelled synthetic','Synthetic details','incident','Synthetic','Lab','Network','cancelled',NULL);
        INSERT INTO ticket_assignments(ticket_id,user_id,slot) VALUES (1,1,1),(1,2,2);
        INSERT INTO ticket_activity(ticket_id,actor_id,kind,occurred_at,snapshot) VALUES
            (1,2,'work_update','2024-12-31 15:59:59Z',NULL),
            (1,1,'work_update','2024-12-31 16:00:00Z',NULL),
            (1,1,'resolved','2025-01-01 01:00:00Z','{"status":"resolved"}'),
            (1,2,'updated','2025-01-01 02:00:00Z','{"status":"reopened"}'),
            (1,2,'resolved','2025-01-01 10:00:00Z','{"status":"resolved"}'),
            (1,2,'updated','2025-01-01 11:00:00Z','{"status":"reopened"}'),
            (1,2,'updated','2025-01-01 12:00:00Z','{"status":"reopened"}'),
            (1,2,'work_update','2025-01-02 16:00:00Z',NULL),
            (2,1,'resolved','2025-01-02 10:00:00Z','{"status":"resolved"}');
        UPDATE tickets SET created_at='2024-12-31 10:00:00Z';
        INSERT INTO projects(title,priority,created_by,status,completed_at,completed_by)
            VALUES('Synthetic project','low',1,'completed','2025-01-01 01:00:00Z',2);
        INSERT INTO project_assignments(project_id,user_id,slot) VALUES(1,1,1);
        INSERT INTO project_milestones(project_id,title,created_by,status,completed_at,completed_by)
            VALUES(1,'Synthetic milestone',1,'completed','2025-01-01 01:00:00Z',2);
        INSERT INTO project_activity(project_id,milestone_id,actor_id,event,details,occurred_at)
            VALUES(1,NULL,2,'completed','{}','2025-01-01 01:00:05Z'),(1,1,2,'completed','{}','2025-01-01 01:00:07Z');
        INSERT INTO tasks(title,priority,created_by,status,completed_by,completed_at,deadline,project_id) VALUES
            ('Synthetic work','high',1,'done',2,'2025-01-01 02:00:00Z',NULL,1),
            ('Synthetic maintenance','low',1,'done',1,'2025-01-01 02:00:00Z','2025-01-01',NULL);
        INSERT INTO tasks(title,priority,created_by,status,parent_id,completed_by,completed_at)
            VALUES('Synthetic subtask','low',1,'done',1,1,'2025-01-01 03:00:00Z');
        INSERT INTO tasks(title,priority,created_by,status,deadline,cancellation_reason) VALUES
            ('Skipped maintenance','low',1,'cancelled','2025-01-02','Synthetic reason');
        INSERT INTO task_assignments(task_id,user_id,slot) VALUES(1,1,1),(2,1,1),(2,2,2),(3,2,1);
        INSERT INTO task_activity(task_id,actor_id,event,snapshot,occurred_at) VALUES
            (1,2,'completed','{}','2025-01-01 02:00:05Z'),
            (2,1,'completed','{}','2025-01-01 02:00:05Z'),
            (3,1,'completed','{}','2025-01-01 03:00:05Z');
        INSERT INTO maintenance_templates(title,category,checklist,priority)
            VALUES ('Synthetic recurring','Inspection','[]','low');
        INSERT INTO maintenance_schedules(template_id,created_by,start_date,frequency,lead_days,next_date,status)
            VALUES(1,1,'2025-01-01','daily',0,'2025-01-03','paused');
        INSERT INTO maintenance_occurrences(task_id,schedule_id,original_date,procedure_reference,category,checklist)
            VALUES(2,1,'2025-01-01','','Inspection','[]'),(4,1,'2025-01-02','','Inspection','[]');
        INSERT INTO maintenance_activity(task_id,actor_id,event,details,occurred_at)
            VALUES(2,1,'completed','{}','2025-01-01 02:00:06Z'),(4,1,'skipped','{}','2025-01-02 02:00:06Z');
        INSERT INTO problems(title,description,priority,status,created_by,resolution,created_at)
            VALUES('Synthetic problem','Details','high','resolved',1,'Synthetic fix','2025-01-01 00:00:00Z'),
                  ('Unknown resolver','Details','high','resolved',1,'Legacy note','2025-01-01 00:00:00Z');
        INSERT INTO service_activity(problem_id,actor_id,event,details,occurred_at)
            VALUES(1,2,'resolved','{}','2025-01-01 04:00:00Z');
        INSERT INTO service_links(problem_id,ticket_id) VALUES(1,1);
        INSERT INTO findings(title,description,category,severity,source,status,resolution,created_by)
            VALUES('Synthetic finding','Details','security','high','audit','resolved','Synthetic remediation',1);
        INSERT INTO service_activity(finding_id,actor_id,event,details,occurred_at)
            VALUES(1,1,'resolved','{}','2025-01-01 05:00:00Z');
        INSERT INTO changes(title,description,change_type,risk,created_by,actual_start,actual_end,started_by,status,outcome)
            VALUES('Synthetic change','Details','normal','medium',2,'2025-01-01 00:00:00Z','2025-01-01 06:00:00Z',1,'completed','Synthetic outcome');
        INSERT INTO service_activity(change_id,actor_id,event,details,occurred_at) VALUES
            (1,1,'in_progress','{"transition":{"implementation_actor":true}}','2025-01-01 00:00:00Z'),
            (1,2,'completed','{}','2025-01-01 06:00:00Z');
        INSERT INTO risks(title,description,initial_likelihood,initial_impact,strategy,review_date,created_by)
            VALUES('Synthetic risk','Details',5,5,'mitigate',(now() AT TIME ZONE 'Asia/Manila')::date-1,1);
        INSERT INTO service_activity(risk_id,actor_id,event,details,occurred_at) VALUES
            (1,1,'assessed','{}','2025-01-01 00:00:00Z'),(1,2,'reassessed','{}','2025-01-02 00:00:00Z');
        BEGIN;
        INSERT INTO knowledge_articles(author_id) VALUES(1);
        INSERT INTO knowledge_revisions(article_id,version,editor_id,title,summary,article_type,category,tags,content,references_url,status,updated_at)
            VALUES(1,1,1,'Synthetic KB','Notes','reference','Lab','{}','Synthetic text','{}','published','2025-01-01 00:00:00Z');
        COMMIT;
        INSERT INTO hub_entries(name,description,category,destination,icon,display_order)
            VALUES('Excluded shortcut','','Lab','https://example.test','globe',0);
    "#).execute(pool).await.unwrap();
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn reports_calculate_presets_and_bound_manila_days() {
    Sandbox::with(|db| async move {
        let (_, token) = fixture(&db.owner, "reports-staff").await;
        let app = db.app();
        for (period, anchor, first, last) in [
            ("daily", "2024-02-29", "2024-02-29", "2024-02-29"),
            ("weekly", "2025-01-01", "2024-12-30", "2025-01-05"),
            ("monthly", "2024-02-29", "2024-02-01", "2024-02-29"),
            ("quarterly", "2025-12-31", "2025-10-01", "2025-12-31"),
            ("annual", "2024-12-31", "2024-01-01", "2024-12-31"),
        ] {
            let value = report(&app, &token, &format!("period={period}&anchor={anchor}")).await;
            assert_eq!(
                (&value["from"], &value["to"]),
                (&Value::from(first), &Value::from(last))
            );
            assert_eq!(value["items"].as_array().unwrap().len(), 0);
            assert_eq!(value["time_zone"], "Asia/Manila");
        }
        for params in [
            "period=custom&from=2024-01-01&to=2025-01-01",
            "period=custom&from=2025-01-02&to=2025-01-01",
            "period=daily&anchor=2025-02-29",
            "report=individual",
            "page=401",
            "assignee=1&assignment=unassigned",
        ] {
            let (status, body) = json_call(
                &app,
                "GET",
                &format!("/api/reports?{params}"),
                &token,
                Value::Null,
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{params}: {body}");
        }
    })
    .await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn reports_separate_historical_credit_from_current_assignments_and_deduplicate() {
    Sandbox::with(|db| async move {
        let (a,token)=fixture(&db.owner,"reports-alpha").await;
        let (b,peer)=fixture(&db.owner,"reports-beta").await;
        seed(&db.owner).await;
        let app=db.app();
        let full=report(&app,&token,PERIOD).await;
        for kind in ["ticket","problem","change","task","subtask","project","milestone","finding","maintenance"] {
            assert_eq!(full["history_totals"][kind],1,"{kind}: {full}");
        }
        assert_eq!(full["activity_totals"]["work_update"],1);
        assert_eq!(full["activity_totals"]["reopened"],2);
        assert_eq!(full["knowledge_articles"],1);
        assert_eq!(full["maintenance"]["eligible"],1);
        assert_eq!(full["maintenance"]["completed_eligible"],1);
        assert_eq!(full["maintenance"]["skipped"],1);
        assert_eq!(full["current"].as_array().unwrap().iter().find(|r|r["kind"]=="problem").unwrap()["missing_actor"],1);
        let alpha=report(&app,&token,&format!("{PERIOD}&report=individual&person={a}")).await;
        let beta=report(&app,&peer,&format!("{PERIOD}&report=individual&person={b}")).await;
        assert_eq!(alpha["history_totals"]["ticket"],1);
        assert_eq!(beta["history_totals"]["ticket"],1);
        assert!(alpha["history_totals"]["task"].is_null());
        assert_eq!(beta["history_totals"]["task"],1);
        assert_eq!(alpha["history_totals"]["subtask"],1);
        assert!(beta["history_totals"]["subtask"].is_null());
        assert!(alpha["history_totals"]["project"].is_null());
        assert_eq!(beta["history_totals"]["milestone"],1);
        assert_eq!(beta["history_totals"]["project"],1);
        assert_eq!(alpha["activity_totals"]["implementation_started"],1);
        assert!(alpha["history_totals"]["change"].is_null());
        assert_eq!(beta["history_totals"]["change"],1);
        let only=report(&app,&token,&format!("{PERIOD}&report=service&module=tickets&status=reopened&priority=p4&category=network&assignment=joint&assignee={b}")).await;
        assert_eq!(only["history_totals"]["ticket"],1);
        let linked=only["items"].as_array().unwrap().iter().find(|r|r["action"]=="resolved").unwrap();
        assert_eq!(linked["links"][0]["kind"],"problem");
        let current=report(&app,&token,&format!("{PERIOD}&detail=current&module=tickets")).await;
        assert_eq!(current["total"],2);
        assert_eq!(current["current"][0]["completed"],0);
        assert_eq!(current["current"][0]["active"],1);
        let service=report(&app,&token,&format!("{PERIOD}&report=service")).await;
        assert_eq!(service["durations"].as_array().unwrap().iter().find(|r|r["kind"]=="change").unwrap()["average_hours"],6.0);
        let governance=report(&app,&token,&format!("{PERIOD}&report=governance")).await;
        assert_eq!(governance["activity_totals"]["reassessed"],1);
        assert_eq!(governance["current"].as_array().unwrap().iter().find(|r|r["kind"]=="risk").unwrap()["review_overdue"],1);
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn reports_authorize_exports_preserve_values_and_paginate_deterministically() {
    Sandbox::with(|db| async move {
        let (_,token)=fixture(&db.owner,"reports-exporter").await;
        fixture(&db.owner,"reports-coworker").await;
        seed(&db.owner).await;
        // Populate a tied bucket to prove deterministic pagination and controlled row counts.
        sqlx::query("INSERT INTO ticket_activity(ticket_id,actor_id,kind,occurred_at) SELECT 1,1,'work_update','2025-01-02 01:00:00Z' FROM generate_series(1,27)")
            .execute(&db.owner).await.unwrap();
        let app=db.app();
        let first=report(&app,&token,&format!("{PERIOD}&module=tickets")).await;
        let second=report(&app,&token,&format!("{PERIOD}&module=tickets&page=2")).await;
        assert_eq!(first["total"],second["total"]);
        assert_eq!(first["items"].as_array().unwrap().len(),25);
        assert_eq!(first["more"],true);
        assert_eq!(second["more"],false);
        assert_eq!(first["items"],report(&app,&token,&format!("{PERIOD}&module=tickets")).await["items"]);
        for path in ["/api/reports","/api/reports/staff","/api/reports/export/csv"] {
            let method=if path.contains("export") {"POST"} else {"GET"};
            assert_eq!(send(&app,method,path,"",ORIGIN,Body::empty()).await.0,StatusCode::UNAUTHORIZED);
        }
        assert_eq!(send(&app,"POST","/api/reports/export/csv",&token,"http://foreign.test",Body::empty()).await.0,StatusCode::FORBIDDEN);
        let export_query=format!("{PERIOD}&module=tickets");
        for (format,mime) in [
            ("csv","text/csv; charset=utf-8"),("pdf","application/pdf"),
            ("docx","application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
            ("xlsx","application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
        ] {
            let (status,headers,bytes)=send(&app,"POST",&format!("/api/reports/export/{format}?{export_query}"),&token,ORIGIN,Body::empty()).await;
            assert_eq!(status,StatusCode::OK,"{format}: {}",String::from_utf8_lossy(&bytes));
            assert_eq!(headers[header::CONTENT_TYPE],mime);
            assert!(headers[header::CONTENT_DISPOSITION].to_str().unwrap().ends_with(&format!(".{format}\"")));
            assert_eq!(headers[header::CACHE_CONTROL],"no-store");
            match format {
                "csv"=>{
                    let contents=std::str::from_utf8(&bytes).unwrap();
                    assert!(contents.contains("\"Tickets resolved\",\"1\""));
                    assert!(contents.contains("'=SUM(1,2) – Café 記録"));
                    assert!(!contents.contains("Excluded shortcut"));
                },
                "pdf"=>{assert!(bytes.starts_with(b"%PDF-"));assert!(bytes.windows(5).any(|x|x==b"%%EOF"));},
                _=>{
                    let mut zip=zip::ZipArchive::new(Cursor::new(bytes.as_ref())).unwrap();
                    assert!(zip.by_name("[Content_Types].xml").is_ok());
                    let parts=if format=="docx" {vec!["word/document.xml"]} else {vec!["xl/worksheets/sheet1.xml","xl/worksheets/sheet2.xml"]};
                    let mut document=String::new();
                    for part in parts {zip.by_name(part).unwrap().read_to_string(&mut document).unwrap();}
                    assert!(document.contains("Tickets resolved"));
                    assert!(document.contains("Café 記録"));
                    assert!(!document.contains("<f>"));
                },
            }
            if let Some(folder)=std::env::var_os("ITOMS_REPORT_TEST_OUTPUT") {
                std::fs::write(std::path::Path::new(&folder).join(format!("synthetic-report.{format}")),bytes).unwrap();
            }
        }
        let count:i64=sqlx::query_scalar("SELECT count(*) FROM auth_audit WHERE event LIKE 'report_export_%'")
            .fetch_one(&db.owner).await.unwrap();
        assert_eq!(count,4);
        sqlx::query("INSERT INTO ticket_activity(ticket_id,actor_id,kind,occurred_at)
            SELECT 1,1,'work_update','2025-01-02 01:00:00Z' FROM generate_series(1,500)")
            .execute(&db.owner).await.unwrap();
        let (status,_,body)=send(&app,"POST",&format!("/api/reports/export/csv?{export_query}"),&token,ORIGIN,Body::empty()).await;
        assert_eq!(status,StatusCode::OK);
        let rows=std::str::from_utf8(&body).unwrap();
        assert_eq!(rows.lines().filter(|line|line.starts_with("\"Details\",")).count(),500);
        assert!(rows.contains("500 of 533 detail rows included"));
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn reports_forecast_long_maintenance_periods_without_counting_future_dates_as_eligible() {
    Sandbox::with(|db| async move {
        let (_,token)=fixture(&db.owner,"reports-scheduler").await;
        sqlx::raw_sql("
            INSERT INTO maintenance_templates(title,category,checklist,priority,assignee_1)
            VALUES ('Synthetic report forecast','Inspection','[]','low',1);
            INSERT INTO maintenance_schedules(template_id,created_by,start_date,end_date,frequency,lead_days,next_date)
            SELECT 1,1,d,d+48,'daily',0,d FROM (SELECT (now() AT TIME ZONE 'Asia/Manila')::date AS d) clock;
        ").execute(&db.owner).await.unwrap();
        let (first,last):(String,String)=sqlx::query_as(
            "SELECT d::text,(d+48)::text FROM (SELECT (now() AT TIME ZONE 'Asia/Manila')::date AS d) clock"
        ).fetch_one(&db.owner).await.unwrap();
        let params=format!("report=maintenance&period=custom&from={first}&to={last}&detail=current&priority=low&assignment=assigned&assignee=1");
        let value=report(&db.app(),&token,&params).await;
        assert_eq!(value["maintenance"]["period_forecast"],49);
        assert_eq!(value["maintenance"]["forecast"],7);
        assert_eq!(value["maintenance"]["eligible"],0);
        assert_eq!(value["maintenance"]["scheduled"],0);
        assert_eq!(value["total"],7);
        assert_eq!(value["grain"],"week");
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn report_acceptance_checks_category_totals_and_actual_actor_evidence() {
    Sandbox::with(|db| async move {
        let (_,admin)=fixture(&db.owner,"report-review-alpha").await;
        let (operator,staff)=fixture(&db.owner,"report-review-beta").await;
        sqlx::query("UPDATE auth_users SET role='operator' WHERE id=$1")
            .bind(operator).execute(&db.owner).await.unwrap();
        seed(&db.owner).await;
        let app=db.app();

        let department=report(&app,&admin,PERIOD).await;
        let unique=|r:&Value| r["history_totals"].as_object().unwrap().values().map(|n|n.as_i64().unwrap()).sum::<i64>();
        assert_eq!(unique(&department),9);
        assert_eq!(department["trend"],serde_json::json!([
            {"date":"2025-01-01","outcomes":9,"events":16},
            {"date":"2025-01-02","outcomes":0,"events":3}
        ]));
        for (category,unique_records,activity) in [
            ("department",9,19),("service",3,9),("work",4,4),("governance",1,3),
            ("maintenance",1,2),("workload",9,18),("trends",9,19),
        ] {
            let data=report(&app,&staff,&format!("{PERIOD}&report={category}")).await;
            assert_eq!(unique(&data),unique_records,"{category}");
            assert_eq!(data["total"],activity,"{category}");
        }
        let individual=report(&app,&staff,&format!("{PERIOD}&report=individual&person={operator}")).await;
        assert_eq!(unique(&individual),6);
        assert_eq!(individual["contributed_records"],7);
        assert!(individual["items"].as_array().unwrap().iter().all(|row|row["actor"]=="report-review-beta"));
        let selection=report(&app,&staff,&format!("{PERIOD}&report=individual&person={operator}&module=tickets&assignment=joint&assignee=1")).await;
        assert_eq!(unique(&selection),1);
        assert_eq!(selection["items"].as_array().unwrap().len(),3);

        sqlx::raw_sql(r#"
          INSERT INTO changes(title,description,change_type,risk,created_by,actual_start,actual_end,started_by,status,outcome)
            VALUES('Legacy synthetic','Details','normal','medium',1,'2025-01-01 00:00:00Z','2025-01-01 08:00:00Z',1,'completed','Legacy result');
          INSERT INTO service_activity(change_id,actor_id,event,details,occurred_at)
            VALUES(2,2,'edited','{}','2025-01-02 04:00:00Z');
        "#).execute(&db.owner).await.unwrap();
        let legacy=report(&app,&staff,&format!("{PERIOD}&report=service&module=changes")).await;
        assert_eq!(unique(&legacy),2);
        let fallback=legacy["items"].as_array().unwrap().iter().find(|row|row["title"]=="Legacy synthetic").unwrap();
        assert!(fallback["actor"].is_null());
        assert_eq!(fallback["at_manila"],"2025-01-01 16:00:00");
        let private=report(&app,&staff,&format!("{PERIOD}&report=individual&person={operator}&module=changes")).await;
        assert_eq!(unique(&private),1);
        assert_eq!(private["total"],1);
    }).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn report_acceptance_preserves_unicode_and_verifiable_empty_exports() {
    Sandbox::with(|db| async move {
        let (_, admin) = fixture(&db.owner, "report-pdf-reviewer").await;
        let (staff_id, staff) = fixture(&db.owner, "report-doc-reviewer").await;
        sqlx::query("UPDATE auth_users SET role='operator' WHERE id=$1")
            .bind(staff_id)
            .execute(&db.owner)
            .await
            .unwrap();
        seed(&db.owner).await;
        let title = format!(
            "=SUM(1,2) Café 記録 {}\nSecond line 🚀",
            "character ".repeat(10)
        );
        sqlx::query("UPDATE tickets SET title=$1 WHERE id=1")
            .bind(&title)
            .execute(&db.owner)
            .await
            .unwrap();
        let app = db.app();
        let empty = "report=maintenance&period=daily&anchor=2024-05-01&status=cancelled";
        let e = report(&app, &admin, empty).await;
        assert_eq!(e["total"], 0);
        assert_eq!(e["maintenance"]["eligible"], 0);
        assert_eq!(
            e["metrics"]
                .as_array()
                .unwrap()
                .iter()
                .find(|m| m["label"] == "Completion compliance")
                .unwrap()["value"],
            "Unavailable"
        );
        let individual = format!("{PERIOD}&report=individual&person={staff_id}&module=tickets");
        let shown = report(&app, &staff, &individual).await;
        assert_eq!(shown["history_totals"]["ticket"], 1);
        assert_eq!(shown["person"], "report-doc-reviewer");
        for (scope, params, token) in [
            ("empty", empty, &admin),
            ("individual", individual.as_str(), &staff),
        ] {
            for kind in ["pdf", "docx", "xlsx", "csv"] {
                let (status, headers, body) = send(
                    &app,
                    "POST",
                    &format!("/api/reports/export/{kind}?{params}"),
                    token,
                    ORIGIN,
                    Body::empty(),
                )
                .await;
                assert_eq!(status, StatusCode::OK, "{scope}, {kind}");
                assert!(
                    headers[header::CONTENT_DISPOSITION]
                        .to_str()
                        .unwrap()
                        .ends_with(&format!(".{kind}\""))
                );
                if let Some(folder) = std::env::var_os("ITOMS_REPORT_TEST_OUTPUT") {
                    std::fs::write(
                        std::path::Path::new(&folder).join(format!("review-{scope}.{kind}")),
                        body,
                    )
                    .unwrap();
                }
            }
        }
    })
    .await;
}
