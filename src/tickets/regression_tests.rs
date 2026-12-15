use super::{Auth, ORIGIN, fixture, json_call, routes, send};
use axum::{
    Router,
    body::Body,
    http::{StatusCode, header},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::{collections::HashSet, future::Future, panic::resume_unwind, sync::Arc};

#[path = "browser_tests.rs"]
mod browser;

#[derive(Clone)]
pub(in crate::auth) struct Sandbox {
    pub(in crate::auth) owner: PgPool,
    pub(in crate::auth) runtime: PgPool,
}

impl Sandbox {
    pub(in crate::auth) async fn with<F, Fut>(test: F)
    where
        F: FnOnce(Self) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let options = super::super::tests::test_db_options();
        let db = PgPool::connect_with(options.clone()).await.unwrap();
        let schema = format!(
            "ticket_test_{}",
            hex::encode(super::super::crypto::random::<8>())
        );
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&db)
            .await
            .unwrap();
        let owner =
            PgPool::connect_with(options.clone().options([("search_path", schema.as_str())]))
                .await
                .unwrap();
        let runtime = PgPool::connect_lazy_with(
            options.options([("search_path", schema.as_str()), ("role", "itoms_runtime")]),
        );
        let sandbox = Self { owner, runtime };
        let task_sandbox = sandbox.clone();
        let result = tokio::spawn(async move {
            sqlx::migrate::Migrator::new(std::path::Path::new("migrations"))
                .await
                .unwrap()
                .run(&task_sandbox.owner)
                .await
                .unwrap();
            test(task_sandbox).await;
        })
        .await;
        sandbox.runtime.close().await;
        sandbox.owner.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&db)
            .await
            .unwrap();
        if let Err(error) = result {
            resume_unwind(error.into_panic());
        }
    }

    pub(in crate::auth) fn app(&self) -> Router {
        routes(Arc::new(Auth {
            pool: self.runtime.clone(),
            key: [0; 32],
            origin: ORIGIN.into(),
            secure: false,
            dummy_hash: String::new(),
        }))
    }
}

fn ticket() -> Value {
    json!({
        "quick": false, "title": "Synthetic router reset", "description": "Replaced the uplink",
        "kind": "incident", "requester": "Emilia Sample", "department": "Synthetic Payroll",
        "category": "Network", "impact": 2, "urgency": 2, "asset_reference": "LAB-REF-771"
    })
}

async fn create(app: &Router, token: &str, body: Value) -> Value {
    let (status, row) = json_call(app, "POST", "/api/tickets", token, body).await;
    assert_eq!(status, StatusCode::CREATED, "Ticket create result: {row}");
    row
}

fn path(row: &Value) -> String {
    format!("/api/tickets/{}", row["id"])
}

fn edit(row: &Value, status: &str) -> Value {
    let mut input = row.clone();
    input["status"] = json!(status);
    input["assignee_ids"] = json!(
        row["assignees"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| &a["id"])
            .collect::<Vec<_>>()
    );
    input["pending_reason"] = json!("Waiting on synthetic equipment");
    input["resolution_notes"] = json!("Verified working in the lab");
    input
}

#[tokio::test]
async fn anonymous_requests_stop_before_database_and_payload_processing() {
    let pool = PgPool::connect_lazy_with(
        sqlx::postgres::PgConnectOptions::new()
            .host("127.0.0.1")
            .port(1),
    );
    let app = routes(Arc::new(Auth {
        pool,
        key: [0; 32],
        origin: ORIGIN.into(),
        secure: false,
        dummy_hash: String::new(),
    }));
    for (method, url) in [
        ("GET", "/api/tickets"),
        ("GET", "/api/tickets/3"),
        ("GET", "/api/tickets/options"),
        ("PUT", "/api/tickets/3"),
        ("POST", "/api/tickets"),
        ("POST", "/api/tickets/3/updates"),
        ("POST", "/api/tickets/3/attachments?name=example.txt"),
        ("GET", "/api/tickets/3/attachments/1"),
    ] {
        assert_eq!(
            send(&app, method, url, "", ORIGIN, Body::from("malformed body"))
                .await
                .0,
            StatusCode::UNAUTHORIZED,
            "{method} {url}"
        );
        if method != "GET" {
            assert_eq!(
                send(&app, method, url, "", "", Body::empty()).await.0,
                StatusCode::FORBIDDEN,
                "{method} {url}"
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by node tests/tickets/run.mjs"]
async fn creates_concurrently_and_persists_quick_and_standard_tickets() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (actor, token) = fixture(&db.owner, "creation-actor").await;
        let mut tasks = tokio::task::JoinSet::new();
        for n in 0..12 {
            let (app, token) = (app.clone(), token.clone());
            tasks.spawn(async move {
                let mut input = ticket();
                input["title"] = json!(format!("Creation sample {n}"));
                input["created_by"] = json!(actor + 99);
                if n % 2 == 1 {
                    input["quick"] = json!(true);
                    input["impact"] = Value::Null;
                    input["urgency"] = Value::Null;
                    input["resolution_notes"] = json!("Completed at intake");
                }
                let row = create(&app, &token, input).await;
                (n, row)
            });
        }
        let mut refs = HashSet::new();
        while let Some(result) = tasks.join_next().await {
            let (n, row) = result.unwrap();
            let reference = row["reference"].as_str().unwrap();
            let digits = reference.strip_prefix("IT-").unwrap();
            assert!(digits.len() >= 6 && digits.bytes().all(|byte| byte.is_ascii_digit()));
            assert!(refs.insert(reference.to_owned()));
            assert_eq!(row["created_by"], actor);
            assert_eq!(row["status"], if n % 2 == 0 { "open" } else { "resolved" });
            assert_eq!(row["priority"], if n % 2 == 0 { 3 } else { 4 });
            assert_eq!(json_call(&db.app(), "GET", &path(&row), &token, Value::Null).await.1, row);
        }
        let new_rows: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM tickets), (SELECT count(*) FROM auth_audit WHERE event='ticket_created')",
        ).fetch_one(&db.owner).await.unwrap();
        assert_eq!(new_rows, (12, 12));
    }).await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by node tests/tickets/run.mjs"]
async fn rejects_invalid_fields_and_verifies_priority_matrix() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (actor, token) = fixture(&db.owner, "matrix-actor").await;
        for key in [
            "title",
            "description",
            "requester",
            "department",
            "category",
        ] {
            for malformed in [None, Some(json!(" \n ")), Some(json!("null\0text"))] {
                let mut input = ticket();
                if let Some(value) = malformed {
                    input[key] = value;
                } else {
                    input.as_object_mut().unwrap().remove(key);
                }
                let result = json_call(&app, "POST", "/api/tickets", &token, input)
                    .await
                    .0;
                assert!(
                    matches!(
                        result,
                        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY
                    ),
                    "{key}"
                );
            }
        }
        for (key, value) in [
            ("title", json!("x".repeat(161))),
            ("description", json!("x".repeat(8001))),
            ("kind", json!("undefined")),
            ("category", json!("Unknown category")),
            ("asset_reference", json!("x".repeat(301))),
            ("impact", json!(0)),
            ("urgency", json!(4)),
            ("urgency", Value::Null),
            ("priority_override", json!(1)),
            ("override_reason", json!("Without a priority")),
            ("assignee_ids", json!([actor, actor])),
            ("assignee_ids", json!([actor + 1])),
            ("assignee_ids", json!([actor, actor + 1, actor + 2])),
        ] {
            let mut input = ticket();
            input[key] = value;
            let result = json_call(&app, "POST", "/api/tickets", &token, input)
                .await
                .0;
            assert!(
                matches!(
                    result,
                    StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY
                ),
                "{key} returned {result}"
            );
        }
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM tickets")
                .fetch_one(&db.owner)
                .await
                .unwrap(),
            0
        );

        // Independent approved matrix. Rows are impact, columns are urgency, from high to low.
        let matrix = [[1, 2, 3], [2, 3, 4], [3, 4, 4]];
        for (impact, row) in (1..=3).zip(matrix) {
            for (urgency, expected) in (1..=3).zip(row) {
                let mut input = ticket();
                input["impact"] = json!(impact);
                input["urgency"] = json!(urgency);
                input["title"] = json!("x".repeat(160));
                assert_eq!(
                    create(&app, &token, input).await["priority"],
                    expected,
                    "{impact}/{urgency}"
                );
            }
        }
        let row = create(&app, &token, ticket()).await;
        let mut override_input = edit(&row, "open");
        override_input["priority_override"] = json!(1);
        override_input["override_reason"] = json!("Two labs are blocked");
        let overridden = json_call(&app, "PUT", &path(&row), &token, override_input)
            .await
            .1;
        assert_eq!(overridden["priority"], 1);
        let mut remove = edit(&overridden, "open");
        remove["priority_override"] = Value::Null;
        remove["override_reason"] = Value::Null;
        let restored = json_call(&app, "PUT", &path(&row), &token, remove).await.1;
        assert_eq!(restored["priority"], 3);
        assert_eq!(
            restored["activity"][1]["snapshot"]["override_reason"],
            "Two labs are blocked"
        );
        assert_eq!(restored["activity"][1]["snapshot"]["priority"], 1);
    })
    .await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by node tests/tickets/run.mjs"]
async fn enforces_all_49_documented_status_pairs() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (actor, token) = fixture(&db.owner, "workflow-actor").await;
        let statuses = ["open", "in_progress", "pending", "resolved", "closed", "reopened", "cancelled"];
        let permitted = [
            [true,true,true,true,false,false,true], // Open
            [false,true,true,true,false,false,true], // In Progress
            [false,true,true,true,false,false,true], // Pending
            [false,false,false,true,true,true,false], // Resolved
            [false,false,false,false,true,true,false], // Closed
            [false,true,true,true,false,true,true], // Reopened
            [false,false,false,false,false,true,true], // Cancelled
        ];
        for (from, expected) in statuses.into_iter().zip(permitted) {
            for (to, valid) in statuses.into_iter().zip(expected) {
                let id: i64 = sqlx::query_scalar(
                    "INSERT INTO tickets(created_by, quick, title, description, kind, requester, department, category,
                    impact, urgency, status, pending_reason, resolution_notes)
                    VALUES ($1,false,'Matrix','Lab','incident','Fixture','Lab','Network',2,2,$2,
                    CASE WHEN $2='pending' THEN 'Reason' END, CASE WHEN $2 IN ('resolved','closed') THEN 'Resolution' END)
                    RETURNING id",
                ).bind(actor).bind(from).fetch_one(&db.owner).await.unwrap();
                let url = format!("/api/tickets/{id}");
                let old = json_call(&app, "GET", &url, &token, Value::Null).await.1;
                let result = json_call(&app, "PUT", &url, &token, edit(&old,to)).await;
                assert_eq!(result.0, if valid {StatusCode::OK} else {StatusCode::BAD_REQUEST}, "{from} -> {to}");
                let (_, persisted) = json_call(&app, "GET", &url, &token, Value::Null).await;
                assert_eq!(persisted["status"], if valid {to} else {from});
                assert_eq!(persisted["version"], if valid {2} else {1});
                if !valid { assert_eq!(persisted, old); }
            }
        }
    }).await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by node tests/tickets/run.mjs"]
async fn separates_assignment_from_work_and_counts_distinct_outcomes() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (first, first_token) = fixture(&db.owner, "first-tech").await;
        let (second, second_token) = fixture(&db.owner, "second-tech").await;
        let mut input = ticket();
        input["assignee_ids"] = json!([first]);
        let single = create(&app, &first_token, input.clone()).await;
        assert_eq!(single["assignees"][0]["id"], first);
        input["assignee_ids"] = json!([first, second]);
        let open = create(&app, &first_token, input).await;
        let endpoint = path(&open);
        let updates = format!("{endpoint}/updates");
        let outcome = || async {
            sqlx::query_as::<_, (i64,i64,i64)>(
                "SELECT COUNT(DISTINCT t.id), COUNT(DISTINCT h.actor_id), COUNT(*) FILTER (WHERE h.kind='resolved')
                 FROM tickets t JOIN ticket_activity h ON h.ticket_id=t.id AND h.kind IN ('work_update','resolved')
                 WHERE t.status IN ('resolved','closed')",
            ).fetch_one(&db.owner).await.unwrap()
        };
        let (status, _) = json_call(&app,"POST",&updates,&second_token,json!({"kind":"comment","note":"Waiting"})).await;
        assert_eq!(status, StatusCode::OK);
        let (_, resolved) = json_call(&app, "PUT",&endpoint,&first_token,edit(&open,"resolved")).await;
        assert_eq!(outcome().await, (1,1,1)); // Second is assigned and has only commented.
        let (_, reopened) = json_call(&app, "PUT",&endpoint,&second_token,edit(&resolved,"reopened")).await;
        assert_eq!(outcome().await, (0,0,0));
        for (token, false_actor) in [(&first_token, second), (&second_token, first)] {
            assert_eq!(json_call(&app, "POST",&updates,token,json!({
                "kind":"work_update","note":"Verified actual work","actor_id":false_actor,"actor":"Other person"
            })).await.0,StatusCode::OK);
        }
        let (_, second_resolution) = json_call(&app, "PUT",&endpoint,&second_token,edit(&reopened,"resolved")).await;
        assert_eq!(outcome().await, (1,2,2));
        let updates = second_resolution["activity"].as_array().unwrap().iter()
            .filter(|h| h["kind"]=="work_update").map(|h|h["actor_id"].as_i64().unwrap()).collect::<Vec<_>>();
        assert_eq!(updates, [second, first]);
        let (_, reopened) = json_call(&app, "PUT",&endpoint,&first_token,edit(&second_resolution,"reopened")).await;
        let (cancelled, _) = json_call(&app,"PUT",&endpoint,&first_token,edit(&reopened,"cancelled")).await;
        assert_eq!(cancelled,StatusCode::OK);
        assert_eq!(outcome().await,(0,0,0));
    }).await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by node tests/tickets/run.mjs"]
async fn searches_literal_fields_and_pages_with_stable_tie_breaking() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (actor, token) = fixture(&db.owner, "search-actor").await;
        let mut input = ticket();
        input["assignee_ids"] = json!([actor]);
        let row = create(&app,&token,input).await;
        for term in [row["reference"].as_str().unwrap(), "router", "UPLINK", "Emilia%20Sample", "Payroll", "Network", "lab-ref-771"] {
            let (_, result) = json_call(&app,"GET",&format!("/api/tickets?q={term}"),&token,Value::Null).await;
            assert_eq!(result["items"][0]["id"],row["id"],"{term}");
        }
        let (_, literal) = json_call(&app,"GET","/api/tickets?q=%25_%27",&token,Value::Null).await;
        assert_eq!(literal["items"],json!([]));
        assert_eq!(literal["has_next"],false);
        let (_, filtered) = json_call(&app,"GET",&format!("/api/tickets?assignee={actor}&status=open&kind=incident&category=Network&priority=3"),&token,Value::Null).await;
        assert_eq!(filtered["items"].as_array().unwrap().len(),1);
        let (_, wrong_assignee) = json_call(&app,"GET",&format!("/api/tickets?assignee={}",actor+1),&token,Value::Null).await;
        assert_eq!(wrong_assignee["items"],json!([]));
        for query in ["page=0","page=10001","priority=5","assignee=-1","q=%00","sort=unknown"] {
            assert_eq!(json_call(&app,"GET",&format!("/api/tickets?{query}"),&token,Value::Null).await.0,StatusCode::BAD_REQUEST);
        }
        let (max_page, empty) = json_call(&app,"GET","/api/tickets?page=10000",&token,Value::Null).await;
        assert_eq!(max_page,StatusCode::OK);
        assert_eq!(empty["items"], json!([]));
        sqlx::query(
            "INSERT INTO tickets(created_by, quick, title, description, kind, requester, department,
                category, impact, urgency, status, updated_at)
             SELECT $1,false,'Boundary ' || n,'Lab','incident','Synthetic','Lab','General',2,2,'open',
                '2020-01-01T00:00:00Z'::timestamptz FROM generate_series(1,50) AS n",
        ).bind(actor).execute(&db.owner).await.unwrap();
        for (sort, descending) in [("updated",true),("newest",true),("oldest",false),("priority",true)] {
            let mut all = Vec::new();
            for page in 1..=3 {
                let url = format!("/api/tickets?q=boundary&sort={sort}&page={page}");
                let (_, result) = json_call(&app,"GET",&url,&token,Value::Null).await;
                assert_eq!(result["has_next"],page==1,"{url}");
                let items = result["items"].as_array().unwrap();
                assert_eq!(items.len(),if page<=2 {25} else {0});
                all.extend(items.iter().map(|entry|entry["id"].as_i64().unwrap()));
            }
            assert!(all.windows(2).all(|pair| if descending {pair[0]>pair[1]} else {pair[0]<pair[1]}),"{sort}");
        }
    }).await;
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by node tests/tickets/run.mjs"]
async fn enforces_staff_policy_and_attachment_scope_without_assignee_restrictions() {
    Sandbox::with(|db| async move {
        let app = db.app();
        let (admin, token) = fixture(&db.owner,"attachment-admin").await;
        let (operator, operator_token) = fixture(&db.owner,"attachment-operator").await;
        sqlx::query("UPDATE auth_users SET role='operator' WHERE id=$1").bind(operator).execute(&db.owner).await.unwrap();
        let mut input = ticket();
        input["assignee_ids"] = json!([admin]);
        let primary = create(&app,&token,input.clone()).await;
        let other = create(&app,&operator_token,input).await;
        let upload = format!("{}/attachments",path(&primary));
        let payload = "Private synthetic evidence\n";
        let pending = hex::encode(super::super::crypto::random::<32>());
        sqlx::query("INSERT INTO auth_sessions(token_hash,user_id,verified,expires_at) VALUES ($1,$2,false,now()+interval '1 hour')")
            .bind(super::super::crypto::digest(&pending)).bind(operator).execute(&db.owner).await.unwrap();
        let locations = ["", pending.as_str()];
        for identity in locations {
            assert_eq!(send(&app,"POST",&format!("{upload}?name=evidence.txt"),identity,ORIGIN,Body::from(payload)).await.0,StatusCode::UNAUTHORIZED);
        }
        for (name, bytes) in [
            ("..%2Fevidence.txt", b"hello".as_slice()),("report.exe",b"hello"),("nothing.txt",b""),
            ("video.pdf",b"not a pdf"),("bogus.jpg",b"fake"),("binary.txt",b"bad\0text"),
        ] {
            assert_eq!(send(&app,"POST",&format!("{upload}?name={name}"),&token,ORIGIN,Body::from(bytes)).await.0,StatusCode::BAD_REQUEST,"{name}");
        }
        let (status, _, result) = send(&app,"POST",&format!("{upload}?name=evidence.txt"),&operator_token,ORIGIN,Body::from(payload)).await;
        assert_eq!(status,StatusCode::CREATED);
        let row:Value = serde_json::from_slice(&result).unwrap();
        assert_eq!(row["attachments"][0]["actor"],"attachment-operator");
        let id = &row["attachments"][0]["id"];
        let physical: Vec<u8> = sqlx::query_scalar("SELECT file_bytes FROM ticket_attachments WHERE id=$1")
            .bind(id.as_i64().unwrap()).fetch_one(&db.owner).await.unwrap();
        assert_eq!(physical,payload.as_bytes());
        let restored_app = db.app();
        let location = format!("{upload}/{id}");
        let (ok, headers, bytes) = send(&restored_app,"GET",&location,&token,ORIGIN,Body::empty()).await;
        assert_eq!(ok,StatusCode::OK);
        assert_eq!(bytes.as_ref(),payload.as_bytes());
        assert_eq!(headers[header::CONTENT_TYPE],"application/octet-stream");
        assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS],"nosniff");
        assert_eq!(headers[header::CACHE_CONTROL],"no-store");
        assert_eq!(send(&restored_app,"GET",&format!("{}/attachments/{id}", path(&other)),&operator_token,ORIGIN,Body::empty()).await.0,StatusCode::NOT_FOUND);
        assert_eq!(send(&restored_app,"GET",&location,&pending,ORIGIN,Body::empty()).await.0,StatusCode::UNAUTHORIZED);
        assert_eq!(json_call(&app,"POST","/api/auth/users",&operator_token,json!({
            "username":"synthetic-denied","password":"synthetic passphrase","role":"admin"
        })).await.0,StatusCode::FORBIDDEN);
        sqlx::query("DELETE FROM auth_sessions WHERE user_id=$1").bind(operator).execute(&db.owner).await.unwrap();
        assert_eq!(send(&restored_app,"GET",&location,&operator_token,ORIGIN,Body::empty()).await.0,StatusCode::UNAUTHORIZED);
    }).await;
}
