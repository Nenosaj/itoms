use super::{Sandbox, edit, fixture, get, input, json_call, post, send};
use axum::{Router, body::Body, http::StatusCode};
use serde_json::{Value, json};

fn id(task: &Value) -> i64 {
    task["id"].as_i64().unwrap()
}

fn path(task: &Value) -> String {
    format!("/api/tasks/{}", id(task))
}

async fn fresh(app: &Router, token: &str) -> Value {
    let (status, task) = post(app, token, input(&[])).await;
    assert_eq!(status, StatusCode::CREATED, "{task}");
    task
}

async fn child(
    app: &Router,
    token: &str,
    parent: &Value,
    assignees: &[i64],
) -> (StatusCode, Value) {
    let mut body = input(assignees);
    body["parent_id"] = parent["id"].clone();
    body["parent_version"] = parent["version"].clone();
    post(app, token, body).await
}

async fn move_to(app: &Router, token: &str, task: &Value, status: &str) -> (StatusCode, Value) {
    let ids: Vec<i64> = task["assignees"]
        .as_array()
        .unwrap()
        .iter()
        .map(id)
        .collect();
    let mut body = edit(&ids, task["version"].as_i64().unwrap() as i32, status);
    if status == "cancelled" {
        body["cancellation_reason"] = json!("Synthetic work withdrawn");
    }
    json_call(app, "PUT", &path(task), token, body).await
}

async fn moved(app: &Router, token: &str, task: &Value, status: &str) -> Value {
    let (code, result) = move_to(app, token, task, status).await;
    assert_eq!(code, StatusCode::OK, "{result}");
    assert_eq!(result["status"], status);
    result
}

async fn prerequisites(
    app: &Router,
    token: &str,
    task: &Value,
    ids: &[i64],
) -> (StatusCode, Value) {
    json_call(
        app,
        "PUT",
        &format!("{}/prerequisites", path(task)),
        token,
        json!({ "version": task["version"], "prerequisite_ids": ids }),
    )
    .await
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn task_hierarchy_enforces_lifecycle_and_derives_progress() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (owner, token) = fixture(&db.owner, "slice-two-parent").await;
        let (finisher, peer) = fixture(&db.owner, "slice-two-finisher").await;
        let parent = fresh(&app, &token).await;
        let mut incomplete_request = input(&[]);
        incomplete_request["parent_id"] = parent["id"].clone();
        assert_eq!(
            post(&app, &token, incomplete_request).await.0,
            StatusCode::BAD_REQUEST
        );
        let (code, first) = child(&app, &token, &parent, &[owner]).await;
        assert_eq!(code, StatusCode::CREATED, "{first}");
        assert_eq!(first["parent_id"], parent["id"]);
        assert_eq!(first["assignees"][0]["id"], owner);
        assert_eq!(first["priority"], "urgent");
        assert_eq!(first["deadline"], "2000-02-29");
        assert_eq!(first["activity"][0]["snapshot"]["parent_id"], parent["id"]);
        assert_eq!(
            child(&app, &token, &first, &[]).await.0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            child(&app, &token, &parent, &[]).await.0,
            StatusCode::CONFLICT
        );

        let parent = get(&app, &token, &path(&parent)).await;
        assert_eq!(parent["activity"][0]["event"], "subtask_added");
        assert_eq!(
            parent["activity"][0]["relationship_change"]["child_id"],
            first["id"]
        );
        assert_eq!(parent["assignees"], json!([]));
        let (code, second) = child(&app, &token, &parent, &[]).await;
        assert_eq!(code, StatusCode::CREATED, "{second}");
        let parent = get(&app, &token, &path(&parent)).await;
        for state in ["done", "cancelled"] {
            assert_eq!(
                move_to(&app, &peer, &parent, state).await.0,
                StatusCode::BAD_REQUEST
            );
        }
        let first = moved(&app, &peer, &first, "done").await;
        assert_eq!(first["completed_by"], finisher);
        assert_eq!(first["assignees"][0]["id"], owner);
        let parent = get(&app, &token, &path(&parent)).await;
        assert_eq!(parent["child_count"], 2);
        assert_eq!(parent["eligible_children"], 2);
        assert_eq!(parent["done_children"], 1);

        let second = moved(&app, &token, &second, "cancelled").await;
        let parent = get(&app, &token, &path(&parent)).await;
        assert_eq!(parent["eligible_children"], 1);
        assert_eq!(parent["done_children"], 1);
        assert_eq!(parent["status"], "open");
        let parent = moved(&app, &token, &parent, "done").await;
        assert_eq!(parent["completed_by"], owner);
        assert_eq!(
            child(&app, &token, &parent, &[]).await.0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            move_to(&app, &peer, &first, "open").await.0,
            StatusCode::BAD_REQUEST
        );
        let parent = moved(&app, &token, &parent, "open").await;
        let reopened = moved(&app, &peer, &first, "open").await;
        assert_eq!(reopened["activity"][1], first["activity"][0]);
        moved(&app, &token, &reopened, "cancelled").await;
        let parent = get(&app, &token, &path(&parent)).await;
        assert_eq!(parent["child_count"], 2);
        assert_eq!(parent["eligible_children"], 0);
        assert_eq!(parent["done_children"], 0);
        let parent = moved(&app, &token, &parent, "cancelled").await;
        assert_eq!(
            child(&app, &token, &parent, &[]).await.0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            get(&app, &token, &path(&second)).await["status"],
            "cancelled"
        );

        let other = fresh(&app, &token).await;
        let (code, done_child) = child(&app, &token, &other, &[]).await;
        assert_eq!(code, StatusCode::CREATED);
        let done_child = moved(&app, &peer, &done_child, "done").await;
        let other = get(&app, &token, &path(&other)).await;
        moved(&app, &token, &other, "cancelled").await;
        assert_eq!(
            move_to(&app, &peer, &done_child, "open").await.0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            get(&app, &token, &path(&done_child)).await["completed_by"],
            finisher
        );
    })
    .await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn task_dependencies_preserve_status_and_enforce_start_and_finish() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (actor, token) = fixture(&db.owner, "slice-two-dependencies").await;
        let dependent = fresh(&app, &token).await;
        let first = fresh(&app, &token).await;
        let second = fresh(&app, &token).await;
        let path = path(&dependent);
        let uri = format!("{path}/prerequisites");
        let payload = json!({ "version": dependent["version"], "prerequisite_ids": [first["id"]] });
        assert_eq!(
            json_call(&app, "PUT", &uri, "", payload.clone()).await.0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            send(
                &app,
                "PUT",
                &uri,
                &token,
                "https://outside.test",
                Body::from(payload.to_string())
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        for invalid in [
            vec![id(&dependent)],
            vec![id(&first), id(&first)],
            vec![99999],
        ] {
            assert_eq!(
                prerequisites(&app, &token, &dependent, &invalid).await.0,
                StatusCode::BAD_REQUEST
            );
        }
        let ids = [id(&first), id(&second)];
        let (code, linked) = prerequisites(&app, &token, &dependent, &ids).await;
        assert_eq!(code, StatusCode::OK, "{linked}");
        assert_eq!(linked["activity"][0]["actor_id"], actor);
        assert_eq!(
            linked["activity"][0]["relationship_change"],
            json!({ "before": [], "after": ids })
        );
        assert_eq!(
            prerequisites(&app, &token, &dependent, &[]).await.0,
            StatusCode::CONFLICT
        );
        assert_eq!(
            prerequisites(&app, &token, &linked, &ids).await,
            (StatusCode::OK, linked.clone())
        );
        let (code, rejected) = move_to(&app, &token, &linked, "in_progress").await;
        assert_eq!(code, StatusCode::BAD_REQUEST);
        assert_eq!(rejected["blocked_by"][0]["id"], first["id"]);
        assert_eq!(rejected["blocked_by"][1]["id"], second["id"]);
        assert_eq!(
            move_to(&app, &token, &linked, "done").await.0,
            StatusCode::BAD_REQUEST
        );
        let first = moved(&app, &token, &first, "done").await;
        assert_eq!(get(&app, &token, &path).await["blocked"], true);
        let second = moved(&app, &token, &second, "done").await;
        assert_eq!(get(&app, &token, &path).await["blocked"], false);
        let started = moved(&app, &token, &linked, "in_progress").await;
        let first = moved(&app, &token, &first, "open").await;
        let blocked = get(&app, &token, &path).await;
        assert_eq!(blocked["status"], "in_progress");
        assert_eq!(blocked["blocked"], true);
        assert_eq!(blocked["version"], started["version"]);
        assert_eq!(blocked["prerequisites"][0]["status"], "open");
        assert_eq!(
            get(&app, &token, "/api/tasks?blocked=true&kind=standalone").await["items"][0]["id"],
            dependent["id"]
        );
        let mut ordinary_edit = edit(
            &[],
            blocked["version"].as_i64().unwrap() as i32,
            "in_progress",
        );
        ordinary_edit["description"] = json!("Synthetic note recorded while waiting");
        let (code, edited) = json_call(&app, "PUT", &path, &token, ordinary_edit).await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(
            edited["description"],
            "Synthetic note recorded while waiting"
        );
        assert_eq!(edited["status"], "in_progress");
        assert_eq!(edited["activity"][0]["event"], "edited");
        assert_eq!(
            move_to(&app, &token, &edited, "done").await.0,
            StatusCode::BAD_REQUEST
        );
        let first = moved(&app, &token, &first, "cancelled").await;
        let still_blocked = get(&app, &token, &path).await;
        assert_eq!(still_blocked["status"], "in_progress");
        assert_eq!(still_blocked["blocked"], true);
        assert_eq!(still_blocked["prerequisites"][0]["id"], first["id"]);
        assert_eq!(still_blocked["prerequisites"][0]["status"], "cancelled");
        let (status, denied) = move_to(&app, &token, &still_blocked, "done").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            denied["blocked_by"],
            json!([still_blocked["prerequisites"][0]])
        );
        let new_task = fresh(&app, &token).await;
        assert_eq!(
            prerequisites(&app, &token, &new_task, &[id(&first)])
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            prerequisites(&app, &token, &edited, &[id(&second), id(&new_task)])
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
        let (code, unblocked) = prerequisites(&app, &token, &edited, &[id(&second)]).await;
        assert_eq!(code, StatusCode::OK, "{unblocked}");
        assert_eq!(unblocked["blocked"], false);
        let done = moved(&app, &token, &unblocked, "done").await;
        moved(&app, &token, &second, "open").await;
        assert_eq!(get(&app, &token, &path).await["status"], "done");
        assert_eq!(get(&app, &token, &path).await["blocked"], false);
        assert_eq!(
            get(&app, &token, &path).await["completed_at"],
            done["completed_at"]
        );
        assert_eq!(
            prerequisites(&app, &token, &done, &[]).await.0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(moved(&app, &token, &done, "open").await["blocked"], true);
    })
    .await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn task_relationship_transactions_reject_cycles_and_conflicting_writes() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (_, a) = fixture(&db.owner, "slice-two-race-a").await;
        let (_, b) = fixture(&db.owner, "slice-two-race-b").await;
        let one = fresh(&app, &a).await;
        let two = fresh(&app, &b).await;
        let one_ids = [id(&one)];
        let two_ids = [id(&two)];
        let (left, right) = tokio::join!(
            prerequisites(&app, &a, &one, &two_ids),
            prerequisites(&app, &b, &two, &one_ids)
        );
        assert!(matches!(
            (left.0, right.0),
            (StatusCode::OK, StatusCode::BAD_REQUEST) | (StatusCode::BAD_REQUEST, StatusCode::OK)
        ));
        let (code, child_a) = child(&app, &a, &get(&app, &a, &path(&one)).await, &[]).await;
        assert_eq!(code, StatusCode::CREATED);
        assert_eq!(
            prerequisites(&app, &a, &child_a, &one_ids).await.0,
            StatusCode::BAD_REQUEST
        );
        let tree_a = fresh(&app, &a).await;
        let tree_b = fresh(&app, &b).await;
        let (_, leaf_a) = child(&app, &a, &tree_a, &[]).await;
        let (_, leaf_b) = child(&app, &b, &tree_b, &[]).await;
        assert_eq!(
            prerequisites(&app, &a, &leaf_a, &[id(&tree_b)]).await.0,
            StatusCode::OK
        );
        assert_eq!(
            prerequisites(&app, &b, &leaf_b, &[id(&tree_a)]).await.0,
            StatusCode::BAD_REQUEST
        );

        let parent = fresh(&app, &a).await;
        let (_, leaf) = child(&app, &a, &parent, &[]).await;
        let leaf = moved(&app, &b, &leaf, "done").await;
        let parent = get(&app, &a, &path(&parent)).await;
        let (completion, reopen) = tokio::join!(
            move_to(&app, &a, &parent, "done"),
            move_to(&app, &b, &leaf, "open")
        );
        assert!(matches!(
            (completion.0, reopen.0),
            (StatusCode::OK, StatusCode::BAD_REQUEST) | (StatusCode::BAD_REQUEST, StatusCode::OK)
        ));

        let parent = fresh(&app, &a).await;
        let (cancel, added) = tokio::join!(
            move_to(&app, &a, &parent, "cancelled"),
            child(&app, &b, &parent, &[])
        );
        assert!(matches!(
            (cancel.0, added.0),
            (StatusCode::OK, StatusCode::CONFLICT) | (StatusCode::CONFLICT, StatusCode::CREATED)
        ));

        let dependent = fresh(&app, &a).await;
        let prerequisite = fresh(&app, &b).await;
        let ids = [id(&prerequisite)];
        let (linked, started) = tokio::join!(
            prerequisites(&app, &a, &dependent, &ids),
            move_to(&app, &b, &dependent, "in_progress")
        );
        assert!(matches!(
            (linked.0, started.0),
            (StatusCode::OK, StatusCode::CONFLICT) | (StatusCode::CONFLICT, StatusCode::OK)
        ));
        let after = get(&app, &a, &path(&dependent)).await;
        assert_eq!(after["version"], 2);
        if linked.0 == StatusCode::OK {
            assert_eq!(after["status"], "open");
            assert_eq!(after["blocked"], true);
            assert_eq!(after["prerequisites"][0]["id"], prerequisite["id"]);
        } else {
            assert_eq!(after["status"], "in_progress");
            assert_eq!(after["prerequisites"], json!([]));
        }
    })
    .await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by tests/tickets/run.mjs"]
async fn task_relationship_audit_rolls_back_and_top_level_counts_span_pages() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (actor, token) = fixture(&db.owner, "slice-two-count").await;
        let parent = fresh(&app, &token).await;
        let prerequisite = fresh(&app, &token).await;
        sqlx::raw_sql("CREATE FUNCTION reject_relationship_audit() RETURNS trigger LANGUAGE plpgsql AS
            $$ BEGIN RAISE EXCEPTION 'Synthetic relationship audit failure'; END $$;
            CREATE TRIGGER reject_relationship_audit BEFORE INSERT ON auth_audit FOR EACH ROW
            WHEN (NEW.event IN ('task_subtask_added', 'task_prerequisites_changed'))
            EXECUTE FUNCTION reject_relationship_audit();")
            .execute(&db.owner).await.unwrap();
        assert_eq!(child(&app, &token, &parent, &[]).await.0, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(prerequisites(&app, &token, &parent, &[id(&prerequisite)]).await.0, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(get(&app, &token, &path(&parent)).await, parent);
        let counts: (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM tasks), (SELECT count(*) FROM task_activity),
             (SELECT count(*) FROM auth_audit WHERE task_id IS NOT NULL), (SELECT count(*) FROM task_dependencies)"
        ).fetch_one(&db.owner).await.unwrap();
        assert_eq!(counts, (2, 2, 2, 0));
        sqlx::query("DROP TRIGGER reject_relationship_audit ON auth_audit")
            .execute(&db.owner).await.unwrap();
        let (code, subtask) = child(&app, &token, &parent, &[]).await;
        assert_eq!(code, StatusCode::CREATED);
        let subtask = moved(&app, &token, &subtask, "done").await;
        assert_eq!(subtask["completed_by"], actor);
        let parent = get(&app, &token, &path(&parent)).await;
        moved(&app, &token, &parent, "done").await;
        sqlx::query("INSERT INTO tasks(title, priority, created_by, status, completed_at, completed_by)
            SELECT 'Review page ' || n, 'medium', $1, 'done', clock_timestamp(), $1 FROM generate_series(1,26) n")
            .bind(actor).execute(&db.owner).await.unwrap();
        let first = get(&app, &token, "/api/tasks?status=done&page=1").await;
        let second = get(&app, &token, "/api/tasks?status=done&page=2").await;
        assert_eq!(first["completed_count"], 27);
        assert_eq!(first["items"].as_array().unwrap().len(), 25);
        assert_eq!(second["completed_count"], 27);
        assert_eq!(second["items"].as_array().unwrap().len(), 3);
        for (kind, tally) in [("standalone", 26), ("parent", 1), ("subtask", 0)] {
            let result = get(&app, &token, &format!("/api/tasks?status=done&kind={kind}")).await;
            assert_eq!(result["completed_count"], tally);
            assert!(!result["items"].as_array().unwrap().is_empty());
        }
        let audit: (String, i64) = sqlx::query_as(
            "SELECT event, actor_id FROM auth_audit WHERE task_id=$1 AND event='task_subtask_added'"
        ).bind(id(&parent)).fetch_one(&db.owner).await.unwrap();
        assert_eq!(audit, ("task_subtask_added".into(), actor));
    }).await;
}
