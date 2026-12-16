use super::ticket_tests::{fixture, json_call, regression::Sandbox, send};
use axum::{
    Router,
    body::Body,
    http::{StatusCode, header},
};
use serde_json::{Value, json};

async fn read(app: &Router, token: &str, path: &str) -> Value {
    let (status, value) = json_call(app, "GET", path, token, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{path}: {value}");
    value
}

fn items<'a>(snapshot: &'a Value, section: &str) -> &'a [Value] {
    snapshot["sections"][section]["items"].as_array().unwrap()
}

async fn create(app: &Router, token: &str, path: &str, data: Value) -> Value {
    let (status, body) = json_call(app, "POST", path, token, data).await;
    assert_eq!(status, StatusCode::CREATED, "{path}: {body}");
    body
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn operations_counts_assignments_deadlines_progress_and_blocks() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (first, one) = fixture(&db.owner, "operations-one").await;
        let (second, two) = fixture(&db.owner, "operations-two").await;
        sqlx::query("UPDATE auth_users SET role='operator' WHERE id=$1").bind(second).execute(&db.owner).await.unwrap();
        let initial = read(&app, &one, "/api/dashboard").await;
        assert_eq!(initial["sections"]["tickets"]["total"], 0);
        assert!(items(&initial, "upcoming").is_empty());
        let date = initial["today"].as_str().unwrap();
        let ticket = create(&app, &one, "/api/tickets", json!({"quick":false,"title":"Joint ticket","description":"Synthetic request",
            "kind":"incident","requester":"Synthetic requester","department":"Synthetic department","category":"General",
            "impact":1,"urgency":1,"assignee_ids":[first,second]})).await;
        let project = create(&app, &one, "/api/projects", json!({"title":"First project","priority":"high","deadline":date,"assignee_ids":[first]})).await;
        let project_id = project["id"].as_i64().unwrap();
        let milestone = create(&app, &one, &format!("/api/projects/{project_id}/milestones"), json!({"title":"Context milestone","deadline":date})).await;
        let task = create(&app, &one, "/api/tasks", json!({"title":"Second assigned task","priority":"low","deadline":date,"project_id":project_id,"milestone_id":milestone["id"],"assignee_ids":[second]})).await;
        let child = create(&app, &one, "/api/tasks", json!({"title":"Joint subtask","priority":"high","parent_id":task["id"],"parent_version":task["version"],"assignee_ids":[first,second]})).await;
        let prerequisite = create(&app, &one, "/api/tasks", json!({"title":"Unassigned prerequisite","priority":"urgent"})).await;
        sqlx::query("INSERT INTO task_dependencies(task_id,prerequisite_id) VALUES ($1,$2)")
            .bind(child["id"].as_i64().unwrap()).bind(prerequisite["id"].as_i64().unwrap()).execute(&db.owner).await.unwrap();
        sqlx::query("UPDATE tasks SET deadline=$1::text::date-1 WHERE id=$2")
            .bind(date).bind(child["id"].as_i64().unwrap()).execute(&db.owner).await.unwrap();
        sqlx::query("INSERT INTO tasks(title,priority,deadline,created_by,project_id,status,completed_at,completed_by)
            VALUES('Done project work','low',$1::text::date,$2,$3,'done',now(),$2)")
            .bind(date).bind(first).bind(project_id).execute(&db.owner).await.unwrap();
        sqlx::query("INSERT INTO projects(title,priority,deadline,created_by)
            VALUES('Sixth day','low',$1::text::date+6,$2),('Outside window','low',$1::text::date+7,$2)")
            .bind(date).bind(first).execute(&db.owner).await.unwrap();

        let dashboard = read(&app, &two, "/api/dashboard").await;
        assert_eq!(dashboard["ticket_priority"], json!({"1":1}));
        assert_eq!(dashboard["ticket_status"], json!({"open":1}));
        assert_eq!(dashboard["sections"]["tasks"]["total"], 2);
        assert_eq!(items(&dashboard,"tasks")[0]["id"],task["id"]);
        assert_eq!(dashboard["sections"]["subtasks"]["total"], 1);
        assert_eq!(items(&dashboard, "blocked_subtasks")[0]["id"], child["id"]);
        assert_eq!(items(&dashboard, "projects")[0]["progress"], json!({"eligible":2,"done":1}));
        assert_eq!(items(&dashboard, "upcoming").len(), 4);
        assert_eq!(items(&dashboard, "overdue")[0]["id"], child["id"]);
        assert!(items(&dashboard, "overdue")[0]["overdue"].as_bool().unwrap());
        assert!(items(&dashboard, "activity").iter().all(|item| item["action"] != "subtask_added"));

        let mine = read(&app, &one, "/api/workspace").await;
        assert_eq!(items(&mine, "tickets")[0]["id"], ticket["id"]);
        assert!(items(&mine, "tasks").is_empty());
        assert_eq!(items(&mine, "subtasks").len(), 1);
        assert_eq!(items(&mine, "projects").len(), 1);
        assert_eq!(items(&mine, "milestones")[0]["project_title"], "First project");
        assert_eq!(items(&mine, "due_today").len(), 2);
        assert!(items(&mine, "upcoming").is_empty());
        let theirs = read(&app, &two, "/api/workspace").await;
        assert_eq!(items(&theirs, "tickets").len(), 1);
        assert_eq!(items(&theirs, "tasks")[0]["id"], task["id"]);
        assert_eq!(items(&theirs, "subtasks").len(), 1);
        assert!(items(&theirs, "milestones").is_empty());
        assert_eq!(items(&theirs, "due_today").len(), 1);
        assert_eq!(read(&app, &two, "/api/tasks?mine=true&active=true&kind=top_level").await["items"].as_array().unwrap().len(), 1);
        assert_eq!(read(&app, &one, "/api/projects?mine=true&active=true").await["items"].as_array().unwrap().len(), 1);
        assert_eq!(read(&app, &two, "/api/tickets?mine=true&active=true").await["items"].as_array().unwrap().len(), 1);
        for path in ["/api/tickets?mine=true&assignee=1", "/api/tasks?mine=true&assignee=1", "/api/projects?mine=true&assignee=1"] {
            assert_eq!(json_call(&app, "GET", path, &one, Value::Null).await.0, StatusCode::BAD_REQUEST);
        }

        let mut tx = db.owner.begin().await.unwrap();
        sqlx::query("DELETE FROM project_assignments WHERE project_id=$1").bind(project_id).execute(&mut *tx).await.unwrap();
        assert_eq!(items(&read(&app, &one, "/api/workspace").await, "milestones").len(), 1);
        tx.commit().await.unwrap();
        assert!(items(&read(&app, &one, "/api/workspace").await, "milestones").is_empty());
    }).await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn operations_distinguishes_current_outcomes_from_recorded_actions() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (_, one) = fixture(&db.owner, "operations-actor").await;
        let (second, two) = fixture(&db.owner, "operations-assignee").await;
        let data = json!({"quick":true,"title":"Synthetic resolution","description":"Synthetic work","kind":"incident",
            "requester":"Synthetic requester","department":"Synthetic department","category":"General","resolution_notes":"Fixed","assignee_ids":[second]});
        let ticket = create(&app, &one, "/api/tickets", data.clone()).await;
        let ticket_path = format!("/api/tickets/{}", ticket["id"]);
        create_activity(&app, &one, &ticket_path, "work_update").await;
        create_activity(&app, &two, &ticket_path, "comment").await;
        let task = create(&app, &one, "/api/tasks", json!({"title":"Synthetic completion","priority":"medium","assignee_ids":[second]})).await;
        let task_path = format!("/api/tasks/{}", task["id"]);
        let project = create(&app, &one, "/api/projects", json!({"title":"Synthetic project completion","priority":"low","assignee_ids":[second]})).await;
        let project_path = format!("/api/projects/{}", project["id"]);
        let milestone = create(&app, &one, &format!("{project_path}/milestones"), json!({"title":"Synthetic milestone completion"})).await;
        let milestone_path = format!("{project_path}/milestones/{}", milestone["id"]);

        let revision = read(&app,&one,&ticket_path).await["version"].clone();
        let mut closed = data.clone(); closed["version"]=revision; closed["status"]=json!("closed");
        assert_eq!(json_call(&app,"PUT",&ticket_path,&two,closed).await.0,StatusCode::OK);
        edit_status(&app, &one, &task_path, "done").await;
        edit_status(&app, &one, &milestone_path, "completed").await;
        edit_status(&app, &one, &project_path, "completed").await;
        let dashboard = read(&app,&one,"/api/dashboard").await;
        assert_eq!(dashboard["accomplishments_by_type"],json!({"ticket":1,"task":1,"project":1,"milestone":1}));
        assert!(items(&dashboard,"accomplishments").iter().all(|item|item["actor"]=="operations-actor"));
        assert!(items(&read(&app,&two,"/api/workspace").await,"contributions").is_empty());
        assert_eq!(items(&read(&app,&one,"/api/workspace").await,"contributions").len(),5);

        let mut reopened = data.clone(); reopened["version"]=read(&app,&one,&ticket_path).await["version"].clone();
        reopened["status"]=json!("reopened"); reopened["resolution_notes"]=Value::Null;
        assert_eq!(json_call(&app,"PUT",&ticket_path,&two,reopened.clone()).await.0,StatusCode::OK);
        edit_status(&app, &two, &task_path, "open").await;
        edit_status(&app, &two, &project_path, "in_progress").await;
        edit_status(&app, &two, &milestone_path, "in_progress").await;
        assert!(items(&read(&app,&one,"/api/dashboard").await,"accomplishments").is_empty());
        assert_eq!(items(&read(&app,&one,"/api/workspace").await,"contributions").len(),5);
        let mut resolved = data; resolved["version"]=read(&app,&one,&ticket_path).await["version"].clone(); resolved["status"]=json!("resolved");
        assert_eq!(json_call(&app,"PUT",&ticket_path,&two,resolved).await.0,StatusCode::OK);
        edit_status(&app, &two, &task_path, "done").await;
        edit_status(&app, &two, &milestone_path, "completed").await;
        edit_status(&app, &two, &project_path, "completed").await;
        let current = read(&app,&one,"/api/dashboard").await;
        assert_eq!(current["accomplishments_by_type"],dashboard["accomplishments_by_type"]);
        assert!(items(&current,"accomplishments").iter().all(|item|item["actor"]=="operations-assignee"));
        assert_eq!(items(&read(&app,&two,"/api/workspace").await,"contributions").len(),4);

        reopened["version"]=read(&app,&one,&ticket_path).await["version"].clone();
        assert_eq!(json_call(&app,"PUT",&ticket_path,&two,reopened.clone()).await.0,StatusCode::OK);
        reopened["version"]=read(&app,&one,&ticket_path).await["version"].clone(); reopened["status"]=json!("cancelled");
        assert_eq!(json_call(&app,"PUT",&ticket_path,&two,reopened).await.0,StatusCode::OK);
        let cancelled = read(&app,&one,"/api/dashboard").await;
        assert!(items(&cancelled,"tickets").is_empty());
        assert_eq!(cancelled["accomplishments_by_type"]["ticket"],Value::Null);
    }).await;
}

async fn create_activity(app: &Router, token: &str, source: &str, kind: &str) {
    let (code, value) = json_call(
        app,
        "POST",
        &format!("{source}/updates"),
        token,
        json!({"kind":kind,"note":"Synthetic activity"}),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{value}");
}

async fn edit_status(app: &Router, token: &str, path: &str, status: &str) {
    let current = read(app, token, path).await;
    let mut fields = json!({"title":current["title"],"version":current["version"],"status":status});
    if let Some(priority) = current.get("priority") {
        fields["priority"] = priority.clone();
    }
    if let Some(assignees) = current["assignees"].as_array() {
        fields["assignee_ids"] = json!(
            assignees
                .iter()
                .map(|person| &person["id"])
                .collect::<Vec<_>>()
        );
    }
    let (code, body) = json_call(app, "PUT", path, token, fields).await;
    assert_eq!(code, StatusCode::OK, "{path} {status}: {body}");
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn operations_validates_staff_cursor_and_manila_midnight() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (staff, token) = fixture(&db.owner, "operations-pages").await;
        let (_, other) = fixture(&db.owner, "operations-page-peer").await;
        for endpoint in ["/api/dashboard", "/api/workspace"] {
            assert_eq!(json_call(&app,"GET",endpoint,"",Value::Null).await.0,StatusCode::UNAUTHORIZED);
            assert_eq!(json_call(&app,"POST",endpoint,&token,Value::Null).await.0,StatusCode::METHOD_NOT_ALLOWED);
            assert_eq!(json_call(&app,"GET",&format!("{endpoint}?user_id=1"),&token,Value::Null).await.0,StatusCode::BAD_REQUEST);
            let (status, headers, _) = send(&app,"GET",endpoint,&token,"http://127.0.0.1:5173",Body::empty()).await;
            assert_eq!(status,StatusCode::OK);
            assert_eq!(headers[header::CACHE_CONTROL],"no-store");
        }
        assert_eq!(json_call(&app,"GET","/api/workspace?section=accomplishments",&token,Value::Null).await.0,StatusCode::BAD_REQUEST);
        sqlx::query("INSERT INTO tasks(title,priority,deadline,created_by) SELECT 'Synthetic overdue '||n,'low','2000-01-01',$1 FROM generate_series(1,34)n")
            .bind(staff).execute(&db.owner).await.unwrap();
        sqlx::query("INSERT INTO task_assignments(task_id,user_id,slot) SELECT id,$1,1 FROM tasks").bind(staff).execute(&db.owner).await.unwrap();
        let first = read(&app,&token,"/api/workspace").await;
        assert_eq!(first["sections"]["overdue"]["total"],34);
        assert_eq!(items(&first,"overdue").len(),8);
        let cursor = first["sections"]["overdue"]["next_cursor"].as_str().unwrap();
        let path = format!("/api/workspace?section=overdue&cursor={cursor}");
        assert_eq!(json_call(&app,"GET",&path,&other,Value::Null).await.0,StatusCode::BAD_REQUEST);
        let second = read(&app,&token,&path).await;
        assert_eq!(items(&second,"overdue").len(),25);
        let last_cursor = second["sections"]["overdue"]["next_cursor"].as_str().unwrap();
        let last = read(&app,&token,&format!("/api/workspace?section=overdue&cursor={last_cursor}")).await;
        let ids: Vec<_> = [&first,&second,&last].iter().flat_map(|page|items(page,"overdue")).map(|row|row["id"].as_i64().unwrap()).collect();
        assert_eq!(ids,(1..=34).collect::<Vec<_>>());
        // The oldest eligible Manila day starts at 16:00 UTC on the preceding date.
        sqlx::query("INSERT INTO tasks(title,priority,status,created_by,completed_by,completed_at)
            VALUES ('Outside recent window','low','done',$1,$1,'1999-12-25 15:59:59+00'),
                   ('At recent window boundary','low','done',$1,$1,'1999-12-25 16:00:00+00')")
            .bind(staff).execute(&db.owner).await.unwrap();
        sqlx::query("INSERT INTO task_activity(task_id,actor_id,event,occurred_at,snapshot)
            SELECT id,completed_by,'completed',completed_at,'{}' FROM tasks WHERE status='done'")
            .execute(&db.owner).await.unwrap();
        for (instant,today,bucket,recent) in [("2000-01-01 15:59:59+00","2000-01-01","due_today",1),("2000-01-01 16:00:00+00","2000-01-02","overdue",0)] {
            let sql = crate::operations::QUERY.replace("statement_timestamp()",&format!("TIMESTAMPTZ '{instant}'"));
            let value: String = sqlx::query_scalar(&sql).bind(staff).bind(None::<&str>).bind(None::<i64>)
                .bind(None::<&str>).bind(None::<i64>).bind(9_i64).fetch_one(&db.runtime).await.unwrap();
            let fixed: Value = serde_json::from_str(&value).unwrap();
            assert_eq!(fixed["today"],today);
            assert_eq!(fixed["sections"][bucket]["total"],34);
            assert_eq!(fixed["sections"]["contributions"]["total"],recent);
            let department: String = sqlx::query_scalar(&sql).bind(None::<i64>).bind(None::<&str>).bind(None::<i64>)
                .bind(None::<&str>).bind(None::<i64>).bind(9_i64).fetch_one(&db.runtime).await.unwrap();
            let fixed: Value = serde_json::from_str(&department).unwrap();
            assert_eq!(fixed["sections"]["activity"]["total"],recent);
            assert_eq!(fixed["sections"]["accomplishments"]["total"],recent);
        }

        sqlx::query("INSERT INTO tasks(title,priority,deadline,created_by)
            SELECT 'Synthetic planning load '||n,'low',(now() AT TIME ZONE 'Asia/Manila')::date + n%365 - 180,$1
            FROM generate_series(1,4000)n").bind(staff).execute(&db.owner).await.unwrap();
        sqlx::query("INSERT INTO task_assignments(task_id,user_id,slot) SELECT id,$1,1 FROM tasks WHERE id>34 AND id%2=0")
            .bind(staff).execute(&db.owner).await.unwrap();
        sqlx::query("INSERT INTO task_activity(task_id,actor_id,event,occurred_at,snapshot)
            SELECT t.id,$1,'edited',now() - (n*2+t.id%10)*interval '1 day','{}' FROM tasks t CROSS JOIN generate_series(1,3)n WHERE t.id>34")
            .bind(staff).execute(&db.owner).await.unwrap();
        sqlx::raw_sql("ANALYZE tasks; ANALYZE task_assignments; ANALYZE task_activity;").execute(&db.owner).await.unwrap();
        let explain = format!("EXPLAIN (ANALYZE, BUFFERS) {}", crate::operations::QUERY);
        for scope in [None,Some(staff)] {
            let plan: Vec<String> = sqlx::query_scalar(&explain).bind(scope).bind(None::<&str>).bind(None::<i64>)
                .bind(None::<&str>).bind(None::<i64>).bind(9_i64).fetch_all(&db.runtime).await.unwrap();
            eprintln!("Synthetic overview query (personal: {}): {}",scope.is_some(),plan.last().unwrap());
        }
    }).await;
}
