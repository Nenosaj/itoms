use super::{Auth, routes};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::sync::Arc;
use tower::ServiceExt;

#[path = "regression_tests.rs"]
pub(super) mod regression;

const ORIGIN: &str = "http://127.0.0.1:5173";

pub(super) async fn send(
    app: &Router,
    method: &str,
    path: &str,
    token: &str,
    origin: &str,
    body: Body,
) -> (StatusCode, axum::http::HeaderMap, axum::body::Bytes) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header(header::COOKIE, format!("itoms_dev_session={token}"))
                .header(header::ORIGIN, origin)
                .header(header::CONTENT_TYPE, "application/json")
                .body(body)
                .unwrap(),
        )
        .await
        .unwrap();
    let (parts, body) = response.into_parts();
    (
        parts.status,
        parts.headers,
        to_bytes(body, 26 * 1024 * 1024).await.unwrap(),
    )
}

pub(super) async fn json_call(
    app: &Router,
    method: &str,
    path: &str,
    token: &str,
    input: Value,
) -> (StatusCode, Value) {
    let (status, _, bytes) = send(
        app,
        method,
        path,
        token,
        ORIGIN,
        Body::from(input.to_string()),
    )
    .await;
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

pub(super) async fn fixture(pool: &PgPool, name: &str) -> (i64, String) {
    let id: i64 = sqlx::query_scalar("INSERT INTO auth_users(username, password_hash, role) VALUES ($1, 'synthetic', 'admin') RETURNING id")
        .bind(name).fetch_one(pool).await.unwrap();
    let token = hex::encode(super::crypto::random::<32>());
    sqlx::query("INSERT INTO auth_sessions(token_hash,user_id,verified,expires_at) VALUES ($1,$2,true,now()+interval '1 hour')")
        .bind(super::crypto::digest(&token)).bind(id).execute(pool).await.unwrap();
    (id, token)
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by node tests/tickets/run.mjs"]
async fn ticket_workflows() {
    let options = super::tests::test_db_options();
    let base = PgPool::connect_with(options.clone()).await.unwrap();
    let schema = format!("ticket_test_{}", hex::encode(super::crypto::random::<8>()));
    sqlx::query(&format!("CREATE SCHEMA {schema}"))
        .execute(&base)
        .await
        .unwrap();
    let owner = PgPool::connect_with(options.clone().options([("search_path", schema.as_str())]))
        .await
        .unwrap();
    sqlx::migrate::Migrator::new(std::path::Path::new("migrations"))
        .await
        .unwrap()
        .run(&owner)
        .await
        .unwrap();
    let runtime = PgPool::connect_with(
        options.options([("search_path", schema.as_str()), ("role", "itoms_runtime")]),
    )
    .await
    .unwrap();
    let app = routes(Arc::new(Auth {
        pool: runtime.clone(),
        key: [0; 32],
        origin: ORIGIN.into(),
        secure: false,
        dummy_hash: String::new(),
    }));
    let (one, alice) = fixture(&owner, "synthetic-alice").await;
    let (two, bob) = fixture(&owner, "synthetic-bob").await;
    let mut standard = json!({
        "quick": false, "title": "Synthetic network outage", "description": "Lab only",
        "kind": "incident", "requester": "Test Requester", "department": "Demo Office",
        "category": "Network", "asset_reference": "LAB-SW-01", "impact": 1, "urgency": 2,
        "assignee_ids": [one, two]
    });
    assert_eq!(
        json_call(&app, "GET", "/api/tickets", "", Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        send(
            &app,
            "POST",
            "/api/tickets",
            &alice,
            "https://wrong.test",
            Body::from(standard.to_string())
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let mut invalid = standard.clone();
    invalid["assignee_ids"] = json!([one, one]);
    assert_eq!(
        json_call(&app, "POST", "/api/tickets", &alice, invalid)
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    standard["priority_override"] = json!(1);
    assert_eq!(
        json_call(&app, "POST", "/api/tickets", &alice, standard.clone())
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    standard["priority_override"] = Value::Null;
    let (status, row) = json_call(&app, "POST", "/api/tickets", &alice, standard.clone()).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(row["priority"], 2);
    assert_eq!(row["status"], "open");
    assert_eq!(row["assignees"].as_array().unwrap().len(), 2);
    let ready = row["id"].as_i64().unwrap();
    let path = format!("/api/tickets/{ready}");
    let mut quick = standard.clone();
    quick["quick"] = json!(true);
    quick["kind"] = json!("service_request");
    quick["title"] = json!("Synthetic password support");
    quick["impact"] = Value::Null;
    quick["urgency"] = Value::Null;
    assert_eq!(
        json_call(&app, "POST", "/api/tickets", &bob, quick.clone())
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    quick["resolution_notes"] = json!("Completed synthetic support");
    let (status, ticket) = json_call(&app, "POST", "/api/tickets", &bob, quick.clone()).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(ticket["priority"], 4);
    assert_eq!(ticket["status"], "resolved");
    assert_ne!(row["reference"], ticket["reference"]);
    let quick_path = format!("/api/tickets/{}", ticket["id"].as_i64().unwrap());
    quick["version"] = json!(1);
    quick["status"] = json!("reopened");
    quick["impact"] = json!(2);
    quick["urgency"] = json!(1);
    assert_eq!(
        json_call(&app, "PUT", &quick_path, &alice, quick).await.1["status"],
        "reopened"
    );

    standard["version"] = json!(1);
    standard["status"] = json!("pending");
    assert_eq!(
        json_call(&app, "PUT", &path, &bob, standard.clone())
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    standard["pending_reason"] = json!("Waiting for a synthetic reply.");
    standard["priority_override"] = json!(1);
    standard["override_reason"] = json!("Lab outage blocks two workstations.");
    let (a, b) = tokio::join!(
        json_call(&app, "PUT", &path, &alice, standard.clone()),
        json_call(&app, "PUT", &path, &bob, standard.clone()),
    );
    assert!(matches!(
        (a.0, b.0),
        (StatusCode::OK, StatusCode::CONFLICT) | (StatusCode::CONFLICT, StatusCode::OK)
    ));
    assert_eq!(json_call(&app,"GET","/api/tickets?status=pending&kind=incident&category=Network&priority=1&q=LAB-SW-01&sort=priority",&bob,Value::Null).await.1["items"].as_array().unwrap().len(),1);

    let update_path = format!("{path}/updates");
    for (kind, actor) in [("work_update", &bob), ("comment", &alice)] {
        assert_eq!(
            json_call(
                &app,
                "POST",
                &update_path,
                actor,
                json!({"kind":kind,"note":"Synthetic update"})
            )
            .await
            .0,
            StatusCode::OK
        );
    }
    standard["version"] = json!(2);
    standard["status"] = json!("resolved");
    assert_eq!(
        json_call(&app, "PUT", &path, &alice, standard.clone())
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    standard["resolution_notes"] = json!("Replaced the lab cable.");
    let (status, resolved) = json_call(&app, "PUT", &path, &alice, standard.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let history = resolved["activity"].as_array().unwrap();
    assert!(
        history
            .iter()
            .any(|h| h["kind"] == "work_update" && h["actor_id"] == two)
    );
    assert!(
        history
            .iter()
            .any(|h| h["kind"] == "resolved" && h["actor_id"] == one)
    );
    assert!(
        history
            .iter()
            .any(|h| h["snapshot"]["override_reason"] == "Lab outage blocks two workstations.")
    );

    let (outcomes, contributors): (i64, i64) = sqlx::query_as(
        "SELECT count(DISTINCT t.id), count(DISTINCT h.actor_id) FROM tickets t
         JOIN ticket_activity h ON h.ticket_id = t.id AND h.kind IN ('work_update', 'resolved')
         WHERE t.status IN ('resolved', 'closed')",
    )
    .fetch_one(&owner)
    .await
    .unwrap();
    assert_eq!((outcomes, contributors), (1, 2));

    standard["version"] = json!(3);
    standard["status"] = json!("closed");
    assert_eq!(
        json_call(&app, "PUT", &path, &alice, standard.clone())
            .await
            .0,
        StatusCode::OK
    );
    standard["version"] = json!(4);
    standard["status"] = json!("reopened");
    assert_eq!(
        json_call(&app, "PUT", &path, &bob, standard.clone())
            .await
            .0,
        StatusCode::OK
    );
    standard["version"] = json!(5);
    standard["status"] = json!("cancelled");
    assert_eq!(
        json_call(&app, "PUT", &path, &bob, standard).await.0,
        StatusCode::OK
    );
    let eligible: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tickets WHERE status IN ('resolved','closed')")
            .fetch_one(&owner)
            .await
            .unwrap();
    assert_eq!(eligible, 0);

    let upload = format!("{path}/attachments");
    assert_eq!(
        send(
            &app,
            "POST",
            &format!("{upload}?name=bad.html"),
            &alice,
            ORIGIN,
            Body::from("<html>test</html>")
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        send(
            &app,
            "POST",
            &format!("{upload}?name=bad.png"),
            &alice,
            ORIGIN,
            Body::from("not a PNG")
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let file = vec![b'x'; 25 * 1024 * 1024];
    assert_eq!(
        send(
            &app,
            "POST",
            &format!("{upload}?name=oversize.txt"),
            &alice,
            ORIGIN,
            Body::from(vec![b'x'; file.len() + 1])
        )
        .await
        .0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    let (status, _, metadata) = send(
        &app,
        "POST",
        &format!("{upload}?name=evidence.txt"),
        &alice,
        ORIGIN,
        Body::from(file.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let metadata: Value = serde_json::from_slice(&metadata).unwrap();
    let attachment = metadata["attachments"][0]["id"].as_i64().unwrap();
    let location = format!("{upload}/{attachment}");
    assert_eq!(
        send(&app, "GET", &location, "", ORIGIN, Body::empty())
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        send(
            &app,
            "GET",
            &format!("{quick_path}/attachments/{attachment}"),
            &bob,
            ORIGIN,
            Body::empty()
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let (status, headers, contents) =
        send(&app, "GET", &location, &bob, ORIGIN, Body::empty()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers[header::CONTENT_DISPOSITION],
        "attachment; filename=\"evidence.txt\""
    );
    assert!(contents.as_ref() == file);

    for item in 0..26 {
        sqlx::query("INSERT INTO tickets(created_by, quick, title, description, kind, requester, department, category,
            impact, urgency, status) VALUES ($1, false, $2, 'Synthetic', 'incident', 'Demo', 'Lab', 'General', 3, 3, 'open')")
            .bind(one).bind(format!("Page fixture {item}")).execute(&owner).await.unwrap();
    }
    let page_one = json_call(
        &app,
        "GET",
        "/api/tickets?q=Page%20fixture&sort=oldest",
        &alice,
        Value::Null,
    )
    .await
    .1;
    let page_two = json_call(
        &app,
        "GET",
        "/api/tickets?q=Page%20fixture&sort=oldest&page=2",
        &alice,
        Value::Null,
    )
    .await
    .1;
    assert_eq!(page_one["items"].as_array().unwrap().len(), 25);
    assert_eq!(page_one["has_next"], true);
    assert_eq!(page_two["items"][0]["title"], "Page fixture 25");
    assert_eq!(page_two["has_next"], false);

    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM auth_audit WHERE ticket_id=$1")
        .bind(ready)
        .fetch_one(&owner)
        .await
        .unwrap();
    assert_eq!(events, 9);
    assert!(
        sqlx::query("DELETE FROM ticket_activity")
            .execute(&runtime)
            .await
            .is_err()
    );
    runtime.close().await;
    owner.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&base)
        .await
        .unwrap();
}
