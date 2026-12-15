use super::ticket_tests::{fixture, json_call, regression::Sandbox, send};
use axum::{Router, body::Body, http::StatusCode};
use serde_json::{Value, json};

#[path = "relationship_tests.rs"]
mod relationships;
#[path = "upgrade_tests.rs"]
mod upgrade;

fn input(ids: &[i64]) -> Value {
    json!({
        "title": "Synthetic patch review",
        "description": "Verify the sample maintenance checklist",
        "priority": "urgent",
        "deadline": "2000-02-29",
        "assignee_ids": ids,
        "created_by": -1,
        "completed_by": -1
    })
}

fn edit(ids: &[i64], version: i32, status: &str) -> Value {
    let mut request = input(ids);
    request["status"] = json!(status);
    request["version"] = json!(version);
    request
}

async fn post(app: &Router, token: &str, request: Value) -> (StatusCode, Value) {
    json_call(app, "POST", "/api/tasks", token, request).await
}

async fn get(app: &Router, token: &str, url: &str) -> Value {
    let (status, body) = json_call(app, "GET", url, token, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{url}: {body}");
    body
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn standalone_tasks_enforce_every_transition_over_http() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (assignee, token) = fixture(&db.owner, "task-matrix-assignee").await;
        let (actor, actor_token) = fixture(&db.owner, "task-matrix-actor").await;
        let statuses = ["open", "in_progress", "on_hold", "done", "cancelled"];
        let matrix: [&[&str]; 5] = [
            &statuses,
            &["in_progress", "on_hold", "done", "cancelled"],
            &["in_progress", "on_hold", "done", "cancelled"],
            &["open", "done"],
            &[],
        ];
        let ids = [assignee];
        for (current, allowed) in statuses.into_iter().zip(matrix) {
            for next in statuses {
                let (code, mut before) = post(&app, &token, input(&ids)).await;
                assert_eq!(code, StatusCode::CREATED);
                let url = format!("/api/tasks/{}", before["id"]);
                if current != "open" {
                    let mut setup = edit(&ids, 1, current);
                    if current == "cancelled" {
                        setup["cancellation_reason"] = json!("Initial synthetic cancellation");
                    }
                    let (code, prepared) = json_call(&app, "PUT", &url, &token, setup).await;
                    assert_eq!(code, StatusCode::OK, "{current}: {prepared}");
                    before = prepared;
                }
                let mut actual: Vec<String> =
                    serde_json::from_value(before["allowed_statuses"].clone()).unwrap();
                actual.sort_unstable();
                let mut expected_statuses = allowed.to_vec();
                expected_statuses.sort_unstable();
                assert_eq!(actual, expected_statuses);
                let version = before["version"].as_i64().unwrap() as i32;
                let mut request = edit(&ids, version, next);
                request["title"] = json!("Edited synthetic task");
                if next == "cancelled" {
                    request["cancellation_reason"] = json!("New synthetic cancellation");
                }
                let (code, after) = json_call(&app, "PUT", &url, &actor_token, request).await;
                let expected = if allowed.contains(&next) {
                    StatusCode::OK
                } else {
                    StatusCode::BAD_REQUEST
                };
                assert_eq!(code, expected, "{current} -> {next}: {after}");
                let persisted = get(&app, &token, &url).await;
                let audits: i64 =
                    sqlx::query_scalar("SELECT count(*) FROM auth_audit WHERE task_id=$1")
                        .bind(before["id"].as_i64().unwrap())
                        .fetch_one(&db.owner)
                        .await
                        .unwrap();
                if code == StatusCode::OK {
                    assert_eq!(persisted, after);
                    assert_eq!(after["status"], next);
                    assert_eq!(after["title"], "Edited synthetic task");
                    assert_eq!(after["version"], version + 1);
                    assert_eq!(after["activity"][0]["actor_id"], actor);
                    assert_eq!(audits, i64::from(version) + 1);
                    if next == "done" && current != "done" {
                        assert_eq!(after["completed_by"], actor);
                        assert_eq!(after["assignees"][0]["id"], assignee);
                    }
                } else {
                    assert_eq!(persisted, before);
                    assert_eq!(audits, i64::from(version));
                }
            }
        }
    })
    .await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn standalone_tasks_authorization_validation_and_rollback() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (admin, token) = fixture(&db.owner, "tasks-admin").await;
        let (operator, operator_token) = fixture(&db.owner, "tasks-operator").await;
        sqlx::query("UPDATE auth_users SET role='operator' WHERE id=$1")
            .bind(operator).execute(&db.owner).await.unwrap();
        let pending = hex::encode(super::crypto::random::<32>());
        sqlx::query("INSERT INTO auth_sessions(token_hash,user_id,verified,expires_at) VALUES ($1,$2,false,now()+interval '1 hour')")
            .bind(super::crypto::digest(&pending)).bind(operator).execute(&db.owner).await.unwrap();

        for identity in ["", pending.as_str()] {
            for (method, path) in [
                ("GET", "/api/tasks"), ("GET","/api/tasks/1"), ("GET","/api/tasks/options"),
                ("POST","/api/tasks"), ("PUT","/api/tasks/1"),
            ] {
                assert_eq!(json_call(&app, method, path, identity, input(&[])).await.0, StatusCode::UNAUTHORIZED);
            }
        }
        assert_eq!(send(&app, "POST", "/api/tasks", &token, "https://outside.test", Body::from(input(&[]).to_string())).await.0, StatusCode::FORBIDDEN);

        for (field, value) in [
            ("title", json!("  ")), ("title", json!("x".repeat(161))),
            ("description", json!("x".repeat(8001))), ("description", json!("no\0text")),
            ("deadline", json!("2100-02-29")), ("deadline", json!("2026-12-15T00:00:00Z")),
            ("assignee_ids", json!([admin, admin])), ("assignee_ids", json!([admin, operator, 12345])),
            ("assignee_ids", json!([0])), ("assignee_ids", json!([9999999])),
        ] {
            let mut request = input(&[]);
            request[field] = value;
            assert_eq!(post(&app, &token, request).await.0, StatusCode::BAD_REQUEST, "{field}");
        }
        let mut request = input(&[]);
        request["priority"] = json!("p1");
        assert_eq!(post(&app, &token, request).await.0, StatusCode::UNPROCESSABLE_ENTITY);
        let after_rejection: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM tasks), (SELECT count(*) FROM task_activity),
                (SELECT count(*) FROM auth_audit WHERE task_id IS NOT NULL)",
        ).fetch_one(&db.owner).await.unwrap();
        assert_eq!(after_rejection, (0,0,0));

        for (index, priority) in ["low","medium","high","urgent"].into_iter().enumerate() {
            let ids = if index == 0 { vec![] } else { vec![operator] };
            let mut request = input(&ids);
            request["priority"] = json!(priority);
            request["deadline"] = Value::Null;
            let (status, created) = post(&app, &operator_token, request).await;
            assert_eq!(status, StatusCode::CREATED, "{created}");
            assert_eq!(created["created_by"], operator);
            assert_eq!(created["status"], "open");
            assert_eq!(created["completed_at"], Value::Null);
            assert_eq!(created["priority"], priority);
            assert_eq!(created["overdue"], false);
            assert_eq!(created["assignees"].as_array().unwrap().len(), ids.len());
            let url = format!("/api/tasks/{}", created["id"]);
            assert_eq!(get(&app, &token, &url).await, created);
            assert_eq!(json_call(&app, "DELETE", &url, &token, Value::Null).await.0, StatusCode::METHOD_NOT_ALLOWED);
        }
        let unassigned = get(&app, &token, "/api/tasks?assignee=unassigned&priority=low").await;
        assert_eq!(unassigned["items"].as_array().unwrap().len(), 1);
        let choices = get(&app, &operator_token, "/api/tasks/options").await;
        assert_eq!(choices["assignees"].as_array().unwrap().len(), 2);

        let (_, before) = post(&app, &token, input(&[admin])).await;
        let url = format!("/api/tasks/{}", before["id"]);
        sqlx::query("CREATE FUNCTION reject_task_audit() RETURNS trigger LANGUAGE plpgsql AS
                     $$ BEGIN RAISE EXCEPTION 'Synthetic audit failure'; END $$")
            .execute(&db.owner).await.unwrap();
        sqlx::query("CREATE TRIGGER reject_task_completion BEFORE INSERT ON auth_audit FOR EACH ROW
                     WHEN (NEW.event = 'task_completed') EXECUTE FUNCTION reject_task_audit()")
            .execute(&db.owner).await.unwrap();
        assert_eq!(
            json_call(&app, "PUT", &url, &operator_token, edit(&[operator], 1, "done")).await.0,
            StatusCode::INTERNAL_SERVER_ERROR,
        );
        assert_eq!(get(&app, &token, &url).await, before);

        for command in ["DELETE FROM tasks", "UPDATE task_activity SET event='edited'", "DELETE FROM auth_audit"] {
            let error = sqlx::query(command).execute(&db.runtime).await.unwrap_err();
            assert_eq!(error.as_database_error().unwrap().code().as_deref(), Some("42501"));
        }
    }).await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn standalone_tasks_lifecycle_stats_and_actor_history() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (first, alice) = fixture(&db.owner, "task-alice").await;
        let (second, bob) = fixture(&db.owner, "task-bob").await;
        let ids = [first, second];
        let unsupported = json_call(
            &app,
            "GET",
            "/api/tasks/9223372036854775807",
            &alice,
            Value::Null,
        )
        .await;
        assert_eq!(unsupported.0, StatusCode::NOT_FOUND);
        let (status, created) = post(&app, &alice, input(&ids)).await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        let id = created["id"].as_i64().unwrap();
        let url = format!("/api/tasks/{id}");
        assert_eq!(created["creator"], "task-alice");
        assert!(created["created_at"].as_str().is_some());
        assert_eq!(created["overdue"], true);
        assert_eq!(
            get(
                &app,
                &bob,
                "/api/tasks?q=checklist&status=open&priority=urgent&overdue=true"
            )
            .await["items"][0]["id"],
            id
        );
        assert_eq!(
            get(&app, &bob, "/api/tasks?q=nothing-matches").await["items"],
            json!([])
        );

        let (started, held) = tokio::join!(
            json_call(&app, "PUT", &url, &bob, edit(&ids, 1, "in_progress")),
            json_call(&app, "PUT", &url, &alice, edit(&ids, 1, "on_hold")),
        );
        assert!(matches!(
            (started.0, held.0),
            (StatusCode::OK, StatusCode::CONFLICT) | (StatusCode::CONFLICT, StatusCode::OK)
        ));
        let persisted = get(&app, &bob, &url).await;
        assert_eq!(persisted["version"], 2);
        assert_eq!(persisted["activity"].as_array().unwrap().len(), 2);

        let (status, done) = json_call(&app, "PUT", &url, &bob, edit(&ids, 2, "done")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(done["completed_by"], second);
        assert_eq!(done["completer"], "task-bob");
        assert!(done["completed_at"].as_str().is_some());
        let first_completion = &done["activity"][0];
        assert_eq!(first_completion["event"], "completed");
        assert_eq!(first_completion["actor_id"], second);
        assert_eq!(first_completion["snapshot"]["completed_by"], second);
        assert_eq!(
            first_completion["snapshot"]["completed_at"],
            done["completed_at"]
        );
        assert_eq!(done["overdue"], false);
        assert_eq!(done["assignees"].as_array().unwrap().len(), 2);
        for filter in [
            "".to_string(),
            format!("&assignee={first}"),
            format!("&assignee={second}"),
        ] {
            let results = get(&app, &alice, &format!("/api/tasks?status=done{filter}")).await;
            assert_eq!(results["completed_count"], 1);
            assert_eq!(results["items"].as_array().unwrap().len(), 1);
        }
        assert_eq!(
            get(&app, &bob, "/api/tasks?overdue=true").await["items"],
            json!([])
        );
        let (status, edited) = json_call(&app, "PUT", &url, &alice, edit(&ids, 3, "done")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(edited["completed_by"], second);
        assert_eq!(edited["completed_at"], done["completed_at"]);
        assert_eq!(
            json_call(&app, "PUT", &url, &alice, edit(&ids, 4, "in_progress"))
                .await
                .0,
            StatusCode::BAD_REQUEST
        );

        let (status, reopened) = json_call(&app, "PUT", &url, &alice, edit(&ids, 4, "open")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(reopened["activity"][0]["actor_id"], first);
        assert_eq!(reopened["activity"][0]["event"], "reopened");
        assert_eq!(reopened["activity"][0]["previous_status"], "done");
        assert_eq!(reopened["completed_at"], Value::Null);
        assert_eq!(&reopened["activity"][2], first_completion);
        assert_eq!(reopened["overdue"], true);
        assert_eq!(get(&app, &bob, "/api/tasks").await["completed_count"], 0);
        let (status, redone) = json_call(&app, "PUT", &url, &alice, edit(&ids, 5, "done")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(redone["completed_by"], first);
        assert_eq!(&redone["activity"][3], first_completion);
        assert_eq!(get(&app, &bob, "/api/tasks").await["completed_count"], 1);
        assert_eq!(
            redone["activity"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|activity| activity["event"] == "completed")
                .count(),
            2
        );
        assert_eq!(
            json_call(&app, "PUT", &url, &alice, edit(&ids, 6, "open"))
                .await
                .0,
            StatusCode::OK
        );

        let mut cancel = edit(&ids, 7, "cancelled");
        for bad in [Value::Null, json!("   "), json!("x".repeat(1001))] {
            cancel["cancellation_reason"] = bad;
            assert_eq!(
                json_call(&app, "PUT", &url, &bob, cancel.clone()).await.0,
                StatusCode::BAD_REQUEST
            );
        }
        cancel["cancellation_reason"] = json!(" Synthetic maintenance withdrawn. ");
        let (status, cancelled) = json_call(&app, "PUT", &url, &bob, cancel).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(cancelled["status"], "cancelled");
        assert_eq!(
            cancelled["cancellation_reason"],
            "Synthetic maintenance withdrawn."
        );
        assert_eq!(cancelled["activity"][0]["actor_id"], second);
        assert_eq!(cancelled["allowed_statuses"], json!([]));
        assert_eq!(cancelled["overdue"], false);
        assert_eq!(
            get(&app, &alice, "/api/tasks?status=cancelled").await["completed_count"],
            0
        );
        assert_eq!(
            json_call(&app, "PUT", &url, &alice, edit(&ids, 8, "open"))
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(get(&app, &alice, &url).await, cancelled);

        let journal: Vec<(String, i64)> =
            sqlx::query_as("SELECT event, actor_id FROM auth_audit WHERE task_id=$1 ORDER BY id")
                .bind(id)
                .fetch_all(&db.owner)
                .await
                .unwrap();
        assert_eq!(
            journal.len(),
            cancelled["activity"].as_array().unwrap().len()
        );
        assert_eq!(journal[0], ("task_created".into(), first));
        assert_eq!(journal[2], ("task_completed".into(), second));
        assert_eq!(journal[4], ("task_reopened".into(), first));
        assert_eq!(journal.last().unwrap(), &("task_cancelled".into(), second));
    })
    .await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn standalone_tasks_manila_midnight_and_pagination() {
    Sandbox::with(|db| async move {
        let boundary: (bool,bool,bool,bool,bool) = sqlx::query_as(
            "SELECT task_is_overdue('on_hold', DATE '2026-12-15', TIMESTAMPTZ '2026-12-15T15:59:59Z'),
                    task_is_overdue('on_hold', DATE '2026-12-15', TIMESTAMPTZ '2026-12-15T16:00:00Z'),
                    task_is_overdue('done', DATE '2026-12-15', TIMESTAMPTZ '2026-12-15T16:00:00Z'),
                    task_is_overdue('cancelled', DATE '2026-12-15', TIMESTAMPTZ '2026-12-15T16:00:00Z'),
                    task_is_overdue('open', NULL, TIMESTAMPTZ '2026-12-15T16:00:00Z')",
        ).fetch_one(&db.runtime).await.unwrap();
        assert_eq!(boundary,(false,true,false,false,false));
        let (staff, token) = fixture(&db.owner,"task-page-admin").await;
        sqlx::query("INSERT INTO tasks(title,priority,created_by,status,completed_at,completed_by)
            SELECT 'Pagination ' || n, 'medium', $1, 'done', clock_timestamp(), $1 FROM generate_series(1,26) n")
            .bind(staff).execute(&db.owner).await.unwrap();
        let app = db.app();
        let one = get(&app,&token,"/api/tasks?page=1&q=Pagination").await;
        let two = get(&app,&token,"/api/tasks?page=2&q=Pagination").await;
        assert_eq!(one["items"].as_array().unwrap().len(),25);
        assert_eq!(two["items"].as_array().unwrap().len(),1);
        assert_eq!(one["has_next"],true);
        assert_eq!(two["has_next"],false);
        assert_eq!(one["completed_count"],26);
        assert_eq!(two["completed_count"],26);
        assert_ne!(one["items"][24]["id"],two["items"][0]["id"]);
        assert_eq!(json_call(&app,"GET","/api/tasks?page=10001",&token,Value::Null).await.0,StatusCode::BAD_REQUEST);
    }).await;
}
