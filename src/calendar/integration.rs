use super::ticket_tests::{fixture, json_call, regression::Sandbox, send};
use axum::{
    Router,
    body::Body,
    http::{StatusCode, header},
};
use serde_json::{Value, json};

const ORIGIN: &str = "http://127.0.0.1:5173";
const RANGE: &str = "/api/calendar?from=2000-01-01&to=2000-01-04";

async fn call(app: &Router, token: &str, method: &str, path: &str, input: Value) -> Value {
    let (status, result) = json_call(app, method, path, token, input).await;
    let expected = if method == "POST" {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    assert_eq!(status, expected, "{method} {path}: {result}");
    result
}

async fn read(app: &Router, token: &str, path: &str) -> Value {
    call(app, token, "GET", path, Value::Null).await
}

fn items(page: &Value) -> &[Value] {
    page["items"].as_array().unwrap()
}

fn kinds(page: &Value) -> Vec<&str> {
    items(page)
        .iter()
        .map(|item| item["kind"].as_str().unwrap())
        .collect()
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn calendar_projects_tasks_and_filters_follow_source_records() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (one, token) = fixture(&db.owner, "calendar-owner").await;
        let (two, peer) = fixture(&db.owner, "calendar-peer").await;
        let (three, _) = fixture(&db.owner, "calendar-other").await;
        sqlx::query("UPDATE auth_users SET role='operator' WHERE id=$1").bind(two).execute(&db.owner).await.unwrap();
        let project = call(&app, &token, "POST", "/api/projects", json!({
            "title":"Synthetic project", "priority":"low", "start_date":"2000-01-01", "deadline":"2000-01-01", "assignee_ids":[one,two]
        })).await;
        let milestone = call(&app, &token, "POST", &format!("/api/projects/{}/milestones", project["id"]), json!({
            "title":"Synthetic milestone", "deadline":"2000-01-01"
        })).await;
        let task = call(&app, &token, "POST", "/api/tasks", json!({
            "title":"Synthetic task", "priority":"low", "deadline":"2000-01-01", "assignee_ids":[one,three],
            "project_id":project["id"], "milestone_id":milestone["id"]
        })).await;
        let child = call(&app, &token, "POST", "/api/tasks", json!({
            "title":"Synthetic subtask", "priority":"low", "deadline":"2000-01-01", "parent_id":task["id"], "parent_version":task["version"]
        })).await;
        for (title, deadline, status) in [
            ("Synthetic left boundary", Some("1999-12-31"), "open"),
            ("Synthetic right boundary", Some("2000-01-04"), "open"),
            ("Synthetic undated task", None, "open"),
            ("Synthetic completed task", Some("2000-01-02"), "done"),
            ("Synthetic cancelled task", Some("2000-01-03"), "cancelled"),
        ] {
            let row = call(&app, &token, "POST", "/api/tasks", json!({"title":title, "priority":"low", "deadline":deadline})).await;
            if status != "open" {
                call(&app, &token, "PUT", &format!("/api/tasks/{}", row["id"]), json!({
                    "title":title, "priority":"low", "deadline":deadline, "version":row["version"], "status":status,
                    "cancellation_reason": (status == "cancelled").then_some("Synthetic cancellation")
                })).await;
            }
        }

        let page = read(&app, &token, RANGE).await;
        assert_eq!(page, read(&app, &peer, RANGE).await);
        assert_eq!(page["time_zone"], "Asia/Manila");
        assert_eq!(page["from"], "2000-01-01");
        assert_eq!(page["to"], "2000-01-04");
        assert_eq!(page["next_cursor"], Value::Null);
        assert_eq!(kinds(&page), ["milestone_deadline", "project_deadline", "project_start", "subtask_deadline", "task_deadline", "task_deadline"]);
        let all = items(&page);
        for (index, item) in all.iter().enumerate() {
            assert_eq!(item["date"], if index < 5 { "2000-01-01" } else { "2000-01-02" });
            assert_eq!(item["overdue"], ![2,5].contains(&index));
        }
        assert_eq!(all[0]["project_id"], project["id"]);
        assert_eq!(all[1]["source_id"], all[2]["source_id"]);
        assert_ne!(all[1]["id"], all[2]["id"]);
        assert_eq!(all[3]["project_title"], project["title"]);
        assert_eq!(all[3]["milestone_title"], milestone["title"]);
        assert_eq!(all[3]["milestone_id"], milestone["id"]);
        assert_eq!(all[3]["source_id"], child["id"]);
        assert_eq!(all[5]["status"], "done");

        for (suffix, expected) in [
            (format!("assignee={one}"), vec!["milestone_deadline","project_deadline","project_start","task_deadline"]),
            (format!("assignee={two}"), vec!["milestone_deadline","project_deadline","project_start"]),
            (format!("assignee={three}"), vec!["task_deadline"]),
            ("assignee=unassigned".into(), vec!["subtask_deadline","task_deadline"]),
            ("record_type=project".into(), vec!["project_deadline","project_start"]),
            ("record_type=subtask&status=active&assignee=unassigned".into(), vec!["subtask_deadline"]),
            ("status=completed".into(), vec!["task_deadline"]),
        ] {
            assert_eq!(kinds(&read(&app, &token, &format!("{RANGE}&{suffix}")).await), expected, "{suffix}");
        }
        let cancelled = read(&app, &token, &format!("{RANGE}&status=cancelled")).await;
        assert_eq!(items(&cancelled).len(), 1);
        assert_eq!(items(&cancelled)[0]["overdue"], false);
        assert_eq!(items(&read(&app, &token, &format!("{RANGE}&status=all")).await).len(), 7);
        assert_eq!(items(&read(&app, &token, "/api/calendar?from=2000-01-04&to=2000-01-05").await).len(), 1);
        assert!(items(&read(&app, &token, "/api/calendar?from=2000-01-05&to=2000-01-06").await).is_empty());

        let task_path = format!("/api/tasks/{}", task["id"]);
        let current = read(&app, &token, &task_path).await;
        call(&app, &token, "PUT", &format!("{task_path}/membership"), json!({
            "version":current["version"], "membership":{"project_id":null,"milestone_id":null}
        })).await;
        call(&app, &token, "PUT", &format!("/api/tasks/{}", child["id"]), json!({
            "title":"Synthetic rescheduled subtask", "priority":"low", "status":"open", "deadline":"2000-01-02", "version":child["version"]
        })).await;
        let updated = read(&app, &token, &format!("{RANGE}&record_type=subtask")).await;
        let row = &items(&updated)[0];
        assert_eq!(row["id"], all[3]["id"]);
        assert_eq!(row["date"], "2000-01-02");
        assert_eq!(row["title"], "Synthetic rescheduled subtask");
        assert_eq!(row["project_id"], Value::Null);
        assert_eq!(row["milestone_id"], Value::Null);

        let mut write = db.owner.begin().await.unwrap();
        sqlx::query("UPDATE tasks SET deadline='2000-01-03' WHERE id=$1")
            .bind(child["id"].as_i64().unwrap()).execute(&mut *write).await.unwrap();
        assert_eq!(items(&read(&app, &token, &format!("{RANGE}&record_type=subtask")).await)[0]["date"], "2000-01-02");
        write.commit().await.unwrap();
        assert_eq!(items(&read(&app, &token, &format!("{RANGE}&record_type=subtask")).await)[0]["date"], "2000-01-03");

        let done_path = format!("/api/tasks/{}", all[5]["source_id"]);
        let done = read(&app, &token, &done_path).await;
        call(&app, &token, "PUT", &done_path, json!({
            "title":done["title"], "priority":"low", "status":"open", "deadline":done["deadline"], "version":done["version"]
        })).await;
        let reopened = read(&app, &token, "/api/calendar?from=2000-01-02&to=2000-01-03&record_type=task&status=active").await;
        assert_eq!(items(&reopened)[0]["id"], all[5]["id"]);
        assert_eq!(items(&reopened)[0]["overdue"], true);
    }).await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn calendar_validates_read_access_and_cursor_queries() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (staff, token) = fixture(&db.owner, "calendar-staff").await;
        let (unverified, pending) = fixture(&db.owner, "calendar-unverified").await;
        let (expired, expired_token) = fixture(&db.owner, "calendar-expired").await;
        let (revoked, revoked_token) = fixture(&db.owner, "calendar-revoked").await;
        for (sql, user) in [
            ("UPDATE auth_sessions SET verified=false WHERE user_id=$1", unverified),
            ("UPDATE auth_sessions SET expires_at=now()-interval '1 hour' WHERE user_id=$1", expired),
            ("DELETE FROM auth_sessions WHERE user_id=$1", revoked),
        ] {
            sqlx::query(sql).bind(user).execute(&db.owner).await.unwrap();
        }
        for rejected in ["", &pending, &expired_token, &revoked_token] {
            assert_eq!(json_call(&app, "GET", RANGE, rejected, Value::Null).await.0, StatusCode::UNAUTHORIZED);
        }
        for method in ["POST", "PUT", "PATCH", "DELETE"] {
            assert_eq!(json_call(&app, method, RANGE, &token, Value::Null).await.0, StatusCode::METHOD_NOT_ALLOWED);
        }
        for input in [
            "/api/calendar", "/api/calendar?from=2000-02-30&to=2000-03-01",
            "/api/calendar?from=2000-01-01&to=2000-01-01", "/api/calendar?from=2000-01-01&to=2000-02-13",
            "/api/calendar?from=2000-01-01&to=1999-12-31",
        ].into_iter().map(str::to_owned).chain(["assignee=0","assignee=anyone","status=done","record_type=ticket","cursor=deadbeef"].map(|filter| format!("{RANGE}&{filter}"))) {
            let (code, body) = json_call(&app, "GET", &input, &token, Value::Null).await;
            assert_eq!(code, StatusCode::BAD_REQUEST, "{input}: {body}");
            assert!(body["error"].is_string());
        }
        let (code, headers, _) = send(&app, "GET", RANGE, &token, ORIGIN, Body::empty()).await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");

        sqlx::query("INSERT INTO tasks(title,priority,deadline,created_by)
            SELECT 'Synthetic task '||i,'low',CASE WHEN i<=255 THEN DATE '2000-01-01' ELSE DATE '1999-01-01' + i%365 END,$1
            FROM generate_series(1,4000) i").bind(staff).execute(&db.owner).await.unwrap();
        sqlx::query("INSERT INTO task_assignments(task_id,user_id,slot) SELECT id,$1,1 FROM tasks").bind(staff).execute(&db.owner).await.unwrap();
        sqlx::raw_sql("ANALYZE tasks; ANALYZE task_assignments;").execute(&db.owner).await.unwrap();
        let first = read(&app, &token, RANGE).await;
        assert_eq!(items(&first).len(), 250);
        assert_eq!(items(&first)[0]["source_id"], 1);
        assert_eq!(items(&first)[249]["source_id"], 250);
        let cursor = first["next_cursor"].as_str().unwrap();
        let last = read(&app, &token, &format!("{RANGE}&cursor={cursor}")).await;
        assert_eq!(items(&last).len(), 5);
        assert_eq!(items(&last)[0]["source_id"], 251);
        assert_eq!(items(&last)[4]["source_id"], 255);
        assert_eq!(last["next_cursor"], Value::Null);
        assert_eq!(json_call(&app, "GET", &format!("{RANGE}&status=all&cursor={cursor}"), &token, Value::Null).await.0, StatusCode::BAD_REQUEST);

        let explain = format!("EXPLAIN (ANALYZE, BUFFERS) {}", crate::calendar::QUERY);
        for assignee in [None, Some(staff)] {
            let plan: Vec<String> = sqlx::query_scalar(&explain)
                .bind("1999-12-27").bind("2000-02-07").bind(None::<&str>).bind("active_or_completed").bind(assignee)
                .bind(None::<&str>).bind(None::<&str>).bind(None::<i64>).bind(251_i64)
                .fetch_all(&db.runtime).await.unwrap();
            eprintln!("Synthetic Calendar query (filtered: {}): {}", assignee.is_some(), plan.last().unwrap());
        }
    }).await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn calendar_uses_manila_midnight_for_all_deadline_kinds() {
    Sandbox::with(|db| async move {
        let (staff, _) = fixture(&db.owner, "calendar-clock").await;
        sqlx::query("INSERT INTO tasks(title,priority,deadline,created_by) VALUES ('Synthetic due today','low','2000-01-01',$1)")
            .bind(staff).execute(&db.owner).await.unwrap();
        let project_id: i64 = sqlx::query_scalar("INSERT INTO projects(title,priority,start_date,deadline,created_by)
            VALUES ('Synthetic due today','low','2000-01-01','2000-01-01',$1) RETURNING id").bind(staff).fetch_one(&db.owner).await.unwrap();
        sqlx::query("INSERT INTO project_milestones(title,project_id,deadline,created_by) VALUES ('Synthetic due today',$1,'2000-01-01',$2)")
            .bind(project_id).bind(staff).execute(&db.owner).await.unwrap();
        for (instant, day, overdue) in [
            ("TIMESTAMPTZ '2000-01-01 15:59:59+00'", "2000-01-01", false),
            ("TIMESTAMPTZ '2000-01-01 16:00:00+00'", "2000-01-02", true),
        ] {
            // Use the production query with its single statement clock pinned to a fixed instant.
            let query = crate::calendar::QUERY.replace("statement_timestamp()", instant);
            let result: String = sqlx::query_scalar(&query)
                .bind("2000-01-01").bind("2000-01-02").bind(None::<&str>).bind("all").bind(None::<i64>)
                .bind(None::<&str>).bind(None::<&str>).bind(None::<i64>).bind(251_i64)
                .fetch_one(&db.runtime).await.unwrap();
            let page: Value = serde_json::from_str(&result).unwrap();
            assert_eq!(page["today"], day);
            assert_eq!(items(&page).len(), 4);
            for item in items(&page) {
                assert_eq!(item["date"], "2000-01-01");
                assert_eq!(item["overdue"], overdue && item["kind"] != "project_start");
            }
        }
    }).await;
}
