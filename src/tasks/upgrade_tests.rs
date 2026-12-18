use super::super::ticket_tests::{fixture, json_call};
use super::super::{Auth, routes};
use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::{
    PgPool,
    migrate::{Migrate, Migrator},
};
use std::{path::Path, sync::Arc};

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn task_and_project_migrations_preserve_existing_tasks_tickets_and_relationships() {
    let options = super::super::tests::test_db_options();
    let base = PgPool::connect_with(options.clone()).await.unwrap();
    let schema = format!(
        "task_upgrade_{}",
        hex::encode(super::super::crypto::random::<8>())
    );
    sqlx::query(&format!("CREATE SCHEMA {schema}"))
        .execute(&base)
        .await
        .unwrap();
    let owner = PgPool::connect_with(options.clone().options([("search_path", schema.as_str())]))
        .await
        .unwrap();
    let runtime = PgPool::connect_lazy_with(
        options.options([("search_path", schema.as_str()), ("role", "itoms_runtime")]),
    );
    let migrator = Migrator::new(Path::new("migrations")).await.unwrap();
    {
        let mut conn = owner.acquire().await.unwrap();
        conn.ensure_migrations_table().await.unwrap();
        for migration in migrator.iter().filter(|migration| migration.version <= 4) {
            conn.apply(migration).await.unwrap();
        }
    }
    let app = routes(Arc::new(Auth {
        pool: runtime.clone(),
        key: [0; 32],
        origin: "http://127.0.0.1:5173".into(),
        secure: false,
        dummy_hash: String::new(),
    }));
    let (actor, auth) = fixture(&owner, "task-upgrade-admin").await;
    // The current API expects the latest account schema. Seed the legacy data
    // using the version-four table layout, then read through the upgraded API.
    let ticket_id: i64 = sqlx::query_scalar(
        "INSERT INTO tickets(created_by,quick,title,description,kind,requester,department,category,impact,urgency,status)
         VALUES($1,false,'Existing synthetic ticket','Retain this record','incident','Synthetic Requester','Lab','Network',1,2,'open')
         RETURNING id",
    ).bind(actor).fetch_one(&owner).await.unwrap();
    sqlx::query("INSERT INTO ticket_assignments(ticket_id,user_id,slot) VALUES($1,$2,1)")
        .bind(ticket_id)
        .bind(actor)
        .execute(&owner)
        .await
        .unwrap();
    let before: Value = sqlx::query_scalar("SELECT to_jsonb(t) FROM ticket_display t WHERE id=$1")
        .bind(ticket_id)
        .fetch_one(&owner)
        .await
        .unwrap();
    let ticket_path = format!("/api/tickets/{ticket_id}");
    {
        let mut conn = owner.acquire().await.unwrap();
        let slice_one = migrator
            .iter()
            .find(|migration| migration.version == 5)
            .unwrap();
        conn.apply(slice_one).await.unwrap();
    }
    let old_task: i64 = sqlx::query_scalar(
        "INSERT INTO tasks(title, priority, deadline, created_by, status, completed_by, completed_at)
         VALUES ('Slice 1 synthetic task', 'high', '2026-12-15', $1, 'done', $1, now()) RETURNING id",
    )
    .bind(actor)
    .fetch_one(&owner)
    .await
    .unwrap();
    sqlx::query("INSERT INTO task_assignments(task_id, user_id, slot) VALUES ($1, $2, 1)")
        .bind(old_task)
        .bind(actor)
        .execute(&owner)
        .await
        .unwrap();
    sqlx::query("INSERT INTO task_activity(task_id, actor_id, event, previous_status, snapshot)
                 SELECT id, $2, 'completed', 'open', to_jsonb(t) - 'overdue' FROM task_display t WHERE id=$1")
        .bind(old_task).bind(actor).execute(&owner).await.unwrap();
    sqlx::query("INSERT INTO auth_audit(event, actor_id, task_id) VALUES ('task_completed',$1,$2)")
        .bind(actor)
        .bind(old_task)
        .execute(&owner)
        .await
        .unwrap();
    let before_task: Value =
        sqlx::query_scalar("SELECT to_jsonb(t) FROM task_display t WHERE id=$1")
            .bind(old_task)
            .fetch_one(&owner)
            .await
            .unwrap();
    let before_snapshot: Value =
        sqlx::query_scalar("SELECT snapshot FROM task_activity WHERE task_id=$1")
            .bind(old_task)
            .fetch_one(&owner)
            .await
            .unwrap();
    {
        let mut conn = owner.acquire().await.unwrap();
        conn.apply(
            migrator
                .iter()
                .find(|migration| migration.version == 6)
                .unwrap(),
        )
        .await
        .unwrap();
    }
    let child: i64 = sqlx::query_scalar(
        "INSERT INTO tasks(title,priority,created_by,parent_id,status,completed_by,completed_at)
         VALUES ('Synthetic Slice 2 child','low',$1,$2,'done',$1,now()) RETURNING id",
    )
    .bind(actor)
    .bind(old_task)
    .fetch_one(&owner)
    .await
    .unwrap();
    let dependent: i64 = sqlx::query_scalar(
        "INSERT INTO tasks(title,priority,created_by) VALUES ('Synthetic dependent','low',$1) RETURNING id",
    ).bind(actor).fetch_one(&owner).await.unwrap();
    sqlx::query("INSERT INTO task_dependencies VALUES ($1,$2)")
        .bind(dependent)
        .bind(child)
        .execute(&owner)
        .await
        .unwrap();
    let relationship_snapshot = json!({"child_id":child});
    sqlx::query(
        "INSERT INTO task_activity(task_id,actor_id,event,snapshot,relationship_change)
        VALUES ($1,$2,'subtask_added',$3,$4)",
    )
    .bind(old_task)
    .bind(actor)
    .bind(&before_snapshot)
    .bind(&relationship_snapshot)
    .execute(&owner)
    .await
    .unwrap();
    {
        let mut conn = owner.acquire().await.unwrap();
        let projects = migrator
            .iter()
            .find(|migration| migration.version == 7)
            .unwrap();
        conn.apply(projects).await.unwrap();
    }
    let project_id: i64 = sqlx::query_scalar(
        "INSERT INTO projects(title,priority,created_by) VALUES('Published baseline project','medium',$1) RETURNING id",
    ).bind(actor).fetch_one(&owner).await.unwrap();
    sqlx::query("INSERT INTO project_assignments(project_id,user_id,slot) VALUES($1,$2,1)")
        .bind(project_id)
        .bind(actor)
        .execute(&owner)
        .await
        .unwrap();
    let project_before: Value =
        sqlx::query_scalar("SELECT to_jsonb(p) FROM project_display p WHERE id=$1")
            .bind(project_id)
            .fetch_one(&owner)
            .await
            .unwrap();
    {
        let mut conn = owner.acquire().await.unwrap();
        conn.apply(migrator.iter().find(|m| m.version == 8).unwrap())
            .await
            .unwrap();
    }
    let problem: i64 = sqlx::query_scalar(
        "INSERT INTO problems(title,description,priority,created_by)
         VALUES ('Existing synthetic problem','Previous service work','high',$1) RETURNING id",
    )
    .bind(actor)
    .fetch_one(&owner)
    .await
    .unwrap();
    sqlx::query("INSERT INTO service_assignments(problem_id,user_id,slot) VALUES ($1,$2,1)")
        .bind(problem)
        .bind(actor)
        .execute(&owner)
        .await
        .unwrap();
    sqlx::query("INSERT INTO service_links(problem_id,task_id) VALUES ($1,$2)")
        .bind(problem)
        .bind(old_task)
        .execute(&owner)
        .await
        .unwrap();
    sqlx::query("INSERT INTO service_activity(problem_id,actor_id,event,details) VALUES ($1,$2,'created','{}')")
        .bind(problem).bind(actor).execute(&owner).await.unwrap();
    sqlx::query("INSERT INTO service_evidence(problem_id,actor_id,filename,file_bytes) VALUES ($1,$2,'before.txt',decode('4142','hex'))")
        .bind(problem).bind(actor).execute(&owner).await.unwrap();
    {
        let mut conn = owner.acquire().await.unwrap();
        conn.apply(migrator.iter().find(|m| m.version == 9).unwrap())
            .await
            .unwrap();
    }
    let risk: i64=sqlx::query_scalar("INSERT INTO risks(title,description,initial_likelihood,initial_impact,strategy,created_by)
        VALUES ('Existing synthetic risk','Preserve through maintenance upgrade',4,3,'mitigate',$1) RETURNING id")
        .bind(actor).fetch_one(&owner).await.unwrap();
    sqlx::query("INSERT INTO service_links (risk_id,problem_id) VALUES ($1,$2)")
        .bind(risk)
        .bind(problem)
        .execute(&owner)
        .await
        .unwrap();
    {
        let mut conn = owner.acquire().await.unwrap();
        conn.apply(migrator.iter().find(|m| m.version == 10).unwrap())
            .await
            .unwrap();
    }
    let schedule_id: i64 = sqlx::query_scalar(
        "WITH template AS (
            INSERT INTO maintenance_templates(title,category,checklist,priority)
            VALUES('Legacy routine','Synthetic','[]','low') RETURNING id
         )
         INSERT INTO maintenance_schedules(template_id,created_by,start_date,frequency,lead_days,next_date,status)
         SELECT id,$1,'2026-01-01','monthly',0,'2026-01-01','paused' FROM template RETURNING id",
    ).bind(actor).fetch_one(&owner).await.unwrap();
    let maintenance_before: Value =
        sqlx::query_scalar("SELECT to_jsonb(s) FROM maintenance_schedule_display s WHERE id=$1")
            .bind(schedule_id)
            .fetch_one(&owner)
            .await
            .unwrap();
    let audit_id: i64 = sqlx::query_scalar(
        "INSERT INTO auth_audit(event,actor_id,maintenance_schedule_id) VALUES('maintenance_schedule_created',$1,$2) RETURNING id",
    ).bind(actor).bind(schedule_id).fetch_one(&owner).await.unwrap();
    migrator.run(&owner).await.unwrap();
    let maintenance_after: Value =
        sqlx::query_scalar("SELECT to_jsonb(s) FROM maintenance_schedule_display s WHERE id=$1")
            .bind(schedule_id)
            .fetch_one(&runtime)
            .await
            .unwrap();
    assert_eq!(maintenance_after, maintenance_before);
    let (status, event) = json_call(
        &app,
        "GET",
        &format!("/api/activity/{audit_id}"),
        &auth,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(event["record_id"], schedule_id);
    assert_eq!(event["module"], "maintenance");
    let (status, risk_detail) = json_call(
        &app,
        "GET",
        &format!("/api/risks/{risk}"),
        &auth,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(risk_detail["record"]["initial_score"], 12);
    let (_, risk_links) = json_call(
        &app,
        "GET",
        &format!("/api/service-links/risk/{risk}"),
        &auth,
        Value::Null,
    )
    .await;
    assert_eq!(risk_links["items"][0]["id"], problem);
    let (status, service_record) = json_call(
        &app,
        "GET",
        &format!("/api/problems/{problem}"),
        &auth,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(service_record["assignees"][0]["id"], actor);
    assert_eq!(service_record["evidence"][0]["filename"], "before.txt");
    let (status, service_links) = json_call(
        &app,
        "GET",
        &format!("/api/service-links/problem/{problem}"),
        &auth,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        service_links["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["kind"] == "task" && entry["id"] == old_task)
    );
    let (status, service_history) = json_call(
        &app,
        "GET",
        &format!("/api/problems/{problem}/history"),
        &auth,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(service_history["items"][0]["event"], "created");
    let (status, project_after) = json_call(
        &app,
        "GET",
        &format!("/api/projects/{project_id}"),
        &auth,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    for (key, value) in project_before.as_object().unwrap() {
        assert_eq!(&project_after[key], value);
    }
    let (status, mut ticket) = json_call(&app, "GET", &ticket_path, &auth, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    ticket.as_object_mut().unwrap().remove("activity");
    ticket.as_object_mut().unwrap().remove("attachments");
    assert_eq!(ticket, before);
    let (status, old_detail) = json_call(
        &app,
        "GET",
        &format!("/api/tasks/{old_task}"),
        &auth,
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    for (key, value) in before_task.as_object().unwrap() {
        assert_eq!(&old_detail[key], value, "{key}");
    }
    assert_eq!(old_detail["parent_id"], Value::Null);
    assert_eq!(old_detail["blocked"], false);
    assert_eq!(old_detail["children"][0]["id"], child);
    assert_eq!(old_detail["prerequisites"], json!([]));
    assert_eq!(old_detail["activity"][1]["snapshot"], before_snapshot);
    assert_eq!(
        old_detail["activity"][1]["relationship_change"],
        Value::Null
    );
    assert_eq!(
        old_detail["activity"][0]["relationship_change"],
        relationship_snapshot
    );
    assert!(old_detail["project"].is_null());
    let (code, dependent) = json_call(
        &app,
        "GET",
        &format!("/api/tasks/{dependent}"),
        &auth,
        Value::Null,
    )
    .await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(dependent["prerequisites"][0]["id"], child);
    assert_eq!(dependent["blocked"], false);
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth_audit WHERE event='task_completed' AND task_id=$1 AND actor_id=$2"
    ).bind(old_task).bind(actor).fetch_one(&owner).await.unwrap();
    assert_eq!(audit_count, 1);
    let (status, task) = json_call(
        &app,
        "POST",
        "/api/tasks",
        &auth,
        json!({
            "title":"Task after upgrade", "priority":"medium",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(task["created_by"], actor);
    runtime.close().await;
    owner.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&base)
        .await
        .unwrap();
}
