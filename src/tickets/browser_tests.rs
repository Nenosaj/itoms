use super::{Auth, Sandbox, routes};
use crate::auth::{bootstrap, crypto};
use std::{process::Command, sync::Arc};

#[tokio::test]
#[ignore = "run node tests/tickets/run.mjs browser for the disposable DB and Chrome"]
async fn ticket_browser_live() {
    assert_eq!(std::env::var("ITOMS_TEST_BROWSER").as_deref(), Ok("1"));
    Sandbox::with(|db| async move {
        let password = hex::encode(crypto::random::<24>());
        bootstrap(&db.owner, "browser-review-admin", password.clone()).await.unwrap();
        sqlx::query("INSERT INTO auth_users(username,password_hash,role)
                     SELECT fixture.name,password_hash,'admin' FROM auth_users
                     CROSS JOIN (VALUES ('browser-peer-admin'), ('browser-task-author'),
                                        ('browser-task-peer'), ('browser-task-history'),
                                        ('browser-task-relationships'), ('browser-project-reviewer'),
                                        ('browser-calendar-reviewer'), ('browser-operations-alpha'),
                                        ('browser-operations-beta')) AS fixture(name)
                     WHERE username='browser-review-admin'")
            .execute(&db.owner).await.unwrap();
        let front = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let front_port = front.local_addr().unwrap().port();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = format!("http://{}", listener.local_addr().unwrap());
        let origin = format!("http://127.0.0.1:{front_port}");
        let app = routes(Arc::new(Auth {
            pool: db.runtime.clone(), key: crypto::random::<32>(), origin,
            secure: false, dummy_hash: crypto::hash(hex::encode(crypto::random::<32>())).await.unwrap(),
        })).merge(crate::health::router(db.runtime.clone(), false));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let result = tokio::task::spawn_blocking(move || {
            let mut command = Command::new("node");
            command.args(["--test", "web/tests/live.mjs", "web/tests/tickets.browser.test.mjs"])
                .env("ITOMS_BROWSER_API", api)
                .env("ITOMS_BROWSER_FRONT_PORT", front_port.to_string())
                .env("ITOMS_BROWSER_SYNTHETIC_PASSWORD", &password)
                .env_remove("ITOMS_TEST_PG_PASSWORD")
                .env_remove("ITOMS_TEST_DOWN");
            drop(front);
            let output = command.output().expect("Start Node browser tests");
            let redacted = |bytes| String::from_utf8_lossy(bytes).replace(&password, "[fixture redacted]");
            (output.status, redacted(&output.stdout), redacted(&output.stderr))
        }).await.unwrap();
        server.abort();
        println!("{}", result.1);
        assert!(result.0.success(), "Browser suite failed\n{}", result.2);

        let (id, status): (i64, String) = sqlx::query_as(
            "SELECT id,status FROM tickets WHERE title='Browser joint network ticket'",
        ).fetch_one(&db.owner).await.unwrap();
        assert_eq!(status, "resolved");
        let history: Vec<(String, String)> = sqlx::query_as(
            "SELECT h.kind,u.username FROM ticket_activity h JOIN auth_users u ON u.id=h.actor_id
             WHERE h.ticket_id=$1 ORDER BY h.id",
        ).bind(id).fetch_all(&db.owner).await.unwrap();
        let expected = [
            ("created","browser-review-admin"), ("work_update","browser-review-admin"),
            ("work_update","browser-peer-admin"), ("attachment","browser-peer-admin"),
            ("updated","browser-review-admin"), ("updated","browser-review-admin"),
            ("resolved","browser-review-admin"), ("updated","browser-peer-admin"),
            ("work_update","browser-peer-admin"), ("updated","browser-peer-admin"),
            ("resolved","browser-peer-admin"),
        ].map(|(kind,actor)| (kind.into(),actor.into()));
        assert_eq!(history, expected);
        let audit: Vec<(String,String)> = sqlx::query_as(
            "SELECT e.event,u.username FROM auth_audit e JOIN auth_users u ON u.id=e.actor_id
             WHERE e.ticket_id=$1 ORDER BY e.id",
        ).bind(id).fetch_all(&db.owner).await.unwrap();
        assert_eq!(audit, [
            ("ticket_created","browser-review-admin"),("ticket_note_added","browser-review-admin"),
            ("ticket_note_added","browser-peer-admin"),("ticket_attachment_added","browser-peer-admin"),
            ("ticket_updated","browser-review-admin"),("ticket_updated","browser-review-admin"),
            ("ticket_updated","browser-peer-admin"),("ticket_note_added","browser-peer-admin"),
            ("ticket_updated","browser-peer-admin"),
        ].map(|(event,actor)| (event.into(),actor.into())));
        let stats: (i64,i64,i64) = sqlx::query_as(
            "SELECT count(DISTINCT t.id),count(DISTINCT h.actor_id),count(*) FILTER (WHERE h.kind='resolved')
             FROM tickets t JOIN ticket_activity h ON h.ticket_id=t.id AND h.kind IN ('resolved','work_update')
             WHERE t.department='Browser lab' AND t.status IN ('resolved','closed')",
        ).fetch_one(&db.owner).await.unwrap();
        assert_eq!(stats, (1,2,2));
        let cancelled: i64 = sqlx::query_scalar("SELECT count(*) FROM tickets WHERE status='cancelled'")
            .fetch_one(&db.owner).await.unwrap();
        assert_eq!(cancelled, 1);
    }).await;
}
