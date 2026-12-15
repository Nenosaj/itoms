use super::ticket_tests::{fixture, json_call, regression::Sandbox, send};
use axum::{Router, body::Body, http::StatusCode};
use serde_json::{Value, json};

fn id(row: &Value) -> i64 {
    row["id"].as_i64().unwrap()
}

fn project_path(project: &Value) -> String {
    format!("/api/projects/{}", id(project))
}

fn milestone_path(project: &Value, milestone: &Value) -> String {
    format!("{}/milestones/{}", project_path(project), id(milestone))
}

fn task_path(task: &Value) -> String {
    format!("/api/tasks/{}", id(task))
}

async fn get(app: &Router, path: &str, token: &str) -> Value {
    let (status, value) = json_call(app, "GET", path, token, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{path}: {value}");
    value
}

async fn post(app: &Router, path: &str, token: &str, fields: Value) -> Value {
    let (status, value) = json_call(app, "POST", path, token, fields).await;
    assert_eq!(status, StatusCode::CREATED, "{path}: {value}");
    value
}

async fn project(app: &Router, token: &str, title: &str) -> Value {
    post(
        app,
        "/api/projects",
        token,
        json!({"title":title,"priority":"high"}),
    )
    .await
}

async fn edit_work(
    app: &Router,
    path: &str,
    token: &str,
    row: &Value,
    next: &str,
) -> (StatusCode, Value) {
    json_call(app, "PUT", path, token, json!({
        "title":row["title"],"priority":"high","version":row["version"],"status":next,
        "cancellation_reason":if next=="cancelled" { Some("Synthetic cancellation") } else { None },
    })).await
}

async fn change_work(app: &Router, path: &str, token: &str, status: &str) -> Value {
    let row = get(app, path, token).await;
    let (code, result) = edit_work(app, path, token, &row, status).await;
    assert_eq!(code, StatusCode::OK, "{path}: {result}");
    result
}

async fn move_task(
    app: &Router,
    token: &str,
    task: &Value,
    project: Option<i64>,
    milestone: Option<i64>,
) -> (StatusCode, Value) {
    json_call(
        app,
        "PUT",
        &format!("{}/membership", task_path(task)),
        token,
        json!({
            "version":task["version"],"membership":{"project_id":project,"milestone_id":milestone}
        }),
    )
    .await
}

async fn task_status(app: &Router, token: &str, task: &Value, next: &str) -> (StatusCode, Value) {
    json_call(app, "PUT", &task_path(task), token, json!({
        "title":task["title"],"priority":"low","version":task["version"],"status":next,
        "cancellation_reason":if next=="cancelled" { Some("Synthetic cancellation") } else { None },
    })).await
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn projects_close_and_reopen_in_hierarchy_order() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (owner, token) = fixture(&db.owner, "project-lifecycle-owner").await;
        let (operator, peer) = fixture(&db.owner, "project-lifecycle-peer").await;
        sqlx::query("UPDATE auth_users SET role='operator' WHERE id=$1")
            .bind(operator).execute(&db.owner).await.unwrap();

        let project = post(&app, "/api/projects", &token, json!({
            "title":"Synthetic lifecycle project","priority":"high","assignee_ids":[owner,operator],
            "start_date":"2000-01-01","deadline":"2000-01-02"
        })).await;
        assert_eq!(project["status"], "planned");
        assert!(project["reference"].as_str().unwrap().starts_with("PRJ-"));
        assert_eq!(project["assignees"].as_array().unwrap().len(), 2);
        assert_eq!(project["overdue"], true);
        let path = project_path(&project);
        let active = change_work(&app, &path, &peer, "on_hold").await;
        assert_eq!(active["status"], "on_hold");
        assert_eq!(edit_work(&app, &path, &token, &project, "in_progress").await.0, StatusCode::CONFLICT);
        let milestone = post(&app, &format!("{path}/milestones"), &peer, json!({
            "title":"Synthetic milestone","deadline":"1999-12-31"
        })).await;
        let milestone_path = milestone_path(&project, &milestone);
        assert_eq!(milestone["overdue"], true);
        assert_eq!(milestone["allowed_statuses"], json!(["planned","in_progress","completed","cancelled"]));
        assert_eq!(edit_work(&app, &milestone_path, &peer, &milestone, "on_hold").await.0, StatusCode::BAD_REQUEST);

        let task = post(&app, "/api/tasks", &peer, json!({
            "title":"Synthetic project task","priority":"low","project_id":project["id"],"milestone_id":milestone["id"],
            "assignee_ids":[operator], "deadline":"1998-12-31"
        })).await;
        assert_eq!(task["assignees"][0]["id"], operator);
        let child = post(&app, "/api/tasks", &token, json!({
            "title":"Synthetic child","priority":"low","parent_id":task["id"],"parent_version":task["version"],
            "assignee_ids":[owner]
        })).await;
        assert_eq!(child["assignees"][0]["id"], owner);
        assert_eq!(child["milestone"]["id"], milestone["id"]);
        assert_eq!(get(&app, &path, &token).await["eligible_tasks"], 1);
        for (path, row) in [
            (&path, get(&app, &path, &token).await),
            (&milestone_path, get(&app, &milestone_path, &token).await),
        ] {
            for status in ["completed", "cancelled"] {
                assert_eq!(edit_work(&app, path, &token, &row, status).await.0, StatusCode::BAD_REQUEST);
            }
        }
        assert_eq!(task_status(&app, &token, &child, "done").await.0, StatusCode::OK);
        let task = get(&app, &task_path(&task), &peer).await;
        let (code, task) = task_status(&app, &peer, &task, "done").await;
        assert_eq!(code, StatusCode::OK, "{task}");
        assert_eq!(task["completed_by"], operator);
        let project = get(&app, &path, &token).await;
        assert_eq!((project["done_tasks"].as_i64(),project["eligible_tasks"].as_i64()), (Some(1),Some(1)));
        assert_eq!(project["status"],"on_hold");
        assert_eq!(edit_work(&app, &path, &token, &project, "completed").await.0, StatusCode::BAD_REQUEST);

        let milestone = change_work(&app, &milestone_path, &token, "completed").await;
        assert_eq!(milestone["completed_by"], owner);
        assert!(milestone["completed_at"].is_string());
        assert_eq!(milestone["overdue"], false);
        let closed = change_work(&app, &path, &peer, "completed").await;
        assert_eq!(closed["completed_by"], operator);
        assert_eq!(closed["completer"], "project-lifecycle-peer");
        assert!(closed["completed_at"].is_string());
        assert_eq!(closed["activity"][0]["event"], "completed");
        assert_eq!(task_status(&app, &token, &task, "open").await.0, StatusCode::BAD_REQUEST);
        assert_eq!(edit_work(&app, &milestone_path, &token, &milestone, "in_progress").await.0, StatusCode::BAD_REQUEST);
        let reopened = change_work(&app, &path, &token, "in_progress").await;
        assert!(reopened["completed_at"].is_null());
        assert_eq!(reopened["activity"][1]["details"]["snapshot"]["completed_by"], operator);
        assert_eq!(task_status(&app, &token, &task, "open").await.0, StatusCode::BAD_REQUEST);
        change_work(&app, &milestone_path, &token, "in_progress").await;
        let child = get(&app, &task_path(&child), &token).await;
        assert_eq!(task_status(&app, &token, &child, "open").await.0, StatusCode::BAD_REQUEST);
        assert_eq!(task_status(&app, &token, &task, "open").await.0, StatusCode::OK);
        assert_eq!(task_status(&app, &token, &child, "open").await.0, StatusCode::OK);
    }).await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn project_membership_moves_preserve_dependency_graph_and_record_both_scopes() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (_, token) = fixture(&db.owner, "project-move-reviewer").await;
        let source = project(&app, &token, "Synthetic source").await;
        let target = project(&app, &token, "Synthetic destination").await;
        assert_ne!(source["reference"], target["reference"]);
        let source_milestone = post(&app, &format!("{}/milestones",project_path(&source)), &token, json!({"title":"Source milestone"})).await;
        let target_milestone = post(&app, &format!("{}/milestones",project_path(&target)), &token, json!({"title":"Target milestone"})).await;
        let standalone = post(&app, "/api/tasks", &token, json!({"title":"Moving task","priority":"low"})).await;
        let prerequisite = post(&app, "/api/tasks", &token, json!({"title":"Cross-project prerequisite","priority":"low","project_id":target["id"]})).await;
        let (code, task) = json_call(&app, "PUT", &format!("{}/prerequisites",task_path(&standalone)), &token,
            json!({"version":standalone["version"],"prerequisite_ids":[prerequisite["id"]]})).await;
        assert_eq!(code, StatusCode::OK, "{task}");
        assert_eq!(move_task(&app, &token, &task, Some(id(&source)), Some(id(&target_milestone))).await.0, StatusCode::NOT_FOUND);
        let (code, linked) = move_task(&app, &token, &task, Some(id(&source)), Some(id(&source_milestone))).await;
        assert_eq!(code, StatusCode::OK, "{linked}");
        let child = post(&app, "/api/tasks", &token, json!({
            "title":"Inherited membership","priority":"low","parent_id":linked["id"],"parent_version":linked["version"]
        })).await;
        assert_eq!(move_task(&app, &token, &child, Some(id(&target)), None).await.0, StatusCode::BAD_REQUEST);
        assert_eq!(move_task(&app, &token, &linked, Some(id(&target)),None).await.0, StatusCode::CONFLICT);
        let linked = get(&app,&task_path(&linked),&token).await;
        let (code, moved) = move_task(&app, &token, &linked, Some(id(&target)), Some(id(&target_milestone))).await;
        assert_eq!(code, StatusCode::OK, "{moved}");
        assert_eq!(moved["blocked"],true);
        assert_eq!(moved["prerequisites"][0]["id"],prerequisite["id"]);
        let move_event = &moved["activity"][0]["relationship_change"];
        assert_eq!(move_event["previous_membership"]["project_id"],source["id"]);
        assert_eq!(move_event["new_membership"]["milestone_id"],target_milestone["id"]);
        assert_eq!(get(&app, &project_path(&source), &token).await["activity"][0]["details"],*move_event);
        assert_eq!(get(&app, &milestone_path(&target,&target_milestone), &token).await["activity"][0]["details"],*move_event);

        let filtered = get(&app,&format!("/api/tasks?project_id={}&milestone_id={}",id(&target),id(&target_milestone)),&token).await;
        assert_eq!(filtered["items"].as_array().unwrap().len(),2);
        assert!(filtered["items"].as_array().unwrap().iter().any(|row| row["id"] == child["id"]));
        let (code, detached) = move_task(&app, &token, &moved, None, None).await;
        assert_eq!(code, StatusCode::OK, "{detached}");
        assert!(detached["project"].is_null());
        let child = get(&app, &task_path(&child), &token).await;
        assert!(child["project"].is_null());
        assert_eq!(detached["prerequisites"][0]["id"], prerequisite["id"]);
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM task_dependencies")
            .fetch_one(&db.owner).await.unwrap(),1);
        let by_reference = get(&app,&format!("/api/projects?q={}",target["reference"].as_str().unwrap()),&token).await;
        assert_eq!(by_reference["items"].as_array().unwrap().len(), 1);
        assert_eq!(by_reference["items"][0]["id"], target["id"]);
    }).await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn projects_handle_empty_cancelled_scopes_dates_and_authorization() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (_, token) = fixture(&db.owner, "project-auth-reviewer").await;
        assert_eq!(json_call(&app,"GET","/api/projects","",Value::Null).await.0,StatusCode::UNAUTHORIZED);
        let project_body = json!({"title":"Synthetic authorization check","priority":"low"});
        for origin in ["", "https://example.test"] {
            assert_eq!(send(&app,"POST","/api/projects",&token,origin,Body::from(project_body.to_string())).await.0,StatusCode::FORBIDDEN);
        }
        let project = project(&app, &token, "Empty project").await;
        let path = project_path(&project);
        let missing_reason = json!({"title":"Empty project","priority":"low","status":"cancelled","version":project["version"]});
        assert_eq!(json_call(&app,"PUT",&path,&token,missing_reason).await.0,StatusCode::BAD_REQUEST);
        let empty = change_work(&app,&path,&token,"completed").await;
        assert_eq!(empty["eligible_tasks"],0);
        assert_eq!(empty["done_tasks"],0);
        assert_eq!(json_call(&app,"POST","/api/tasks",&token,json!({"title":"Rejected","priority":"low","project_id":empty["id"]})).await.0,StatusCode::BAD_REQUEST);
        let open = change_work(&app,&path,&token,"in_progress").await;
        let milestone = post(&app,&format!("{path}/milestones"),&token,json!({"title":"Cancelled milestone"})).await;
        let nested = milestone_path(&open,&milestone);
        let task = post(&app,"/api/tasks",&token,json!({
            "title":"Cancelled work","priority":"low","project_id":open["id"],"milestone_id":milestone["id"]
        })).await;
        assert_eq!(task_status(&app,&token,&task,"cancelled").await.0,StatusCode::OK);
        let closed = change_work(&app,&nested,&token,"completed").await;
        assert_eq!(closed["eligible_tasks"],0);
        let reopened = change_work(&app,&nested,&token,"in_progress").await;
        assert_eq!(reopened["status"],"in_progress");
        let cancelled = change_work(&app,&nested,&token,"cancelled").await;
        assert_eq!(edit_work(&app,&nested,&token,&cancelled,"in_progress").await.0,StatusCode::BAD_REQUEST);
        let complete = change_work(&app,&path,&token,"completed").await;
        assert_eq!(complete["eligible_tasks"],0);
        let dates: (bool,bool,bool,bool) = sqlx::query_as(
            "SELECT project_is_overdue('planned','2026-12-15','2026-12-15 15:59:59+00'),
                    project_is_overdue('on_hold','2026-12-15','2026-12-15 16:00:00+00'),
                    project_is_overdue('completed','2026-12-15','2026-12-15 16:00:00+00'),
                    project_is_overdue('in_progress',NULL,'2026-12-15 16:00:00+00')"
        ).fetch_one(&db.owner).await.unwrap();
        assert_eq!(dates,(false,true,false,false));
        for (start, due) in [("1900-02-29","2000-01-01"),("2000-01-02","2000-01-01")] {
            assert_eq!(json_call(&app,"POST","/api/projects",&token,json!({
                "title":"Invalid dates","priority":"low","start_date":start,"deadline":due
            })).await.0,StatusCode::BAD_REQUEST);
        }
    }).await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn project_transaction_serializes_closure_and_rolls_back_all_activity() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (_, token) = fixture(&db.owner, "project-race-reviewer").await;
        let target = project(&app, &token, "Synthetic concurrent closure").await;
        let path = project_path(&target);
        let task = post(&app,"/api/tasks",&token,json!({"title":"Concurrent task","priority":"low"})).await;
        let (closed, moved) = tokio::join!(
            edit_work(&app,&path,&token,&target,"completed"),
            move_task(&app,&token,&task,Some(id(&target)),None)
        );
        assert!(matches!((closed.0,moved.0),(StatusCode::OK,StatusCode::BAD_REQUEST)|(StatusCode::CONFLICT,StatusCode::OK)));
        let result = get(&app,&path,&token).await;
        assert_eq!(result["eligible_tasks"],i64::from(moved.0 == StatusCode::OK));

        let target = project(&app, &token, "Synthetic concurrent task creation").await;
        let path = project_path(&target);
        let (closed, created) = tokio::join!(
            edit_work(&app, &path, &token, &target, "completed"),
            json_call(&app, "POST", "/api/tasks", &token, json!({
                "title": "Racing new task", "priority": "low", "project_id": target["id"]
            }))
        );
        assert!(matches!(
            (closed.0, created.0),
            (StatusCode::OK, StatusCode::BAD_REQUEST) | (StatusCode::CONFLICT, StatusCode::CREATED)
        ));
        let result = get(&app, &path, &token).await;
        assert_eq!(result["eligible_tasks"], i64::from(created.0 == StatusCode::CREATED));

        let target = project(&app, &token, "Synthetic milestone closure race").await;
        let path = project_path(&target);
        let milestone = post(&app,&format!("{path}/milestones"),&token,json!({"title":"Racing milestone"})).await;
        let task = post(&app,"/api/tasks",&token,json!({
            "title":"Racing reopened task","priority":"low","project_id":target["id"],"milestone_id":milestone["id"]
        })).await;
        let (code, done) = task_status(&app,&token,&task,"done").await;
        assert_eq!(code,StatusCode::OK);
        let milestone_path = milestone_path(&target,&milestone);
        let current = get(&app,&milestone_path,&token).await;
        let (closed, reopened) = tokio::join!(
            edit_work(&app,&milestone_path,&token,&current,"completed"),
            task_status(&app,&token,&done,"open")
        );
        assert!(matches!((closed.0,reopened.0),(StatusCode::OK,StatusCode::BAD_REQUEST)|(StatusCode::BAD_REQUEST,StatusCode::OK)));

        let task = post(&app,"/api/tasks",&token,json!({"title":"Rollback task","priority":"low"})).await;
        let before = get(&app,&path,&token).await;
        sqlx::raw_sql("CREATE FUNCTION reject_project_audit() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN RAISE EXCEPTION 'Synthetic audit failure'; END $$;
            CREATE TRIGGER reject_project_audit BEFORE INSERT ON auth_audit FOR EACH ROW
            WHEN (NEW.event IN ('task_membership_changed','project_created')) EXECUTE FUNCTION reject_project_audit();"
        ).execute(&db.owner).await.unwrap();
        assert_eq!(move_task(&app,&token,&task,Some(id(&target)),None).await.0,StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(get(&app,&task_path(&task),&token).await,task);
        assert_eq!(get(&app,&path,&token).await,before);
        assert_eq!(json_call(&app,"POST","/api/projects",&token,json!({
            "title":"Rolled back project","priority":"low"
        })).await.0,StatusCode::INTERNAL_SERVER_ERROR);
        let rows = get(&app,"/api/projects?q=Rolled%20back",&token).await;
        assert_eq!(rows["items"],json!([]));
        assert!(sqlx::query("UPDATE project_activity SET event='edited'")
            .execute(&db.runtime).await.is_err());
        assert!(sqlx::query("DELETE FROM auth_audit").execute(&db.runtime).await.is_err());
    }).await;
}
