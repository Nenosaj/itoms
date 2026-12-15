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
async fn standalone_tasks_upgrade_preserves_an_existing_ticket() {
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
    let (status, before) = json_call(
        &app,
        "POST",
        "/api/tickets",
        &auth,
        json!({
            "quick":false, "title":"Existing synthetic ticket", "description":"Retain this record",
            "kind":"incident", "requester":"Synthetic Requester", "department":"Lab",
            "category":"Network", "impact":1, "urgency":2, "assignee_ids":[actor],
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let ticket_path = format!("/api/tickets/{}", before["id"]);
    migrator.run(&owner).await.unwrap();
    assert_eq!(
        json_call(&app, "GET", &ticket_path, &auth, Value::Null).await,
        (StatusCode::OK, before)
    );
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
