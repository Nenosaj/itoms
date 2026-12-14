use super::*;
use axum::body::{Body, to_bytes};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tower::ServiceExt;

const ORIGIN: &str = "https://itoms.test";
const PASSWORD: &str = "synthetic passphrase only";

async fn call(
    app: &Router,
    path: &str,
    cookie: &str,
    origin: &str,
    json: Option<Value>,
) -> (StatusCode, String, Value) {
    let mut request = Request::builder()
        .uri(format!("/api/auth/{path}"))
        .header(header::COOKIE, cookie);
    if let Some(ref json) = json {
        request = request
            .method("POST")
            .header(header::CONTENT_TYPE, "application/json");
        if !origin.is_empty() {
            request = request.header(header::ORIGIN, origin);
        }
        assert!(json.is_object());
    }
    let response = app
        .clone()
        .oneshot(
            request
                .body(json.map_or(Body::empty(), |value| Body::from(value.to_string())))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let mut cookie = String::new();
    if let Some(value) = response.headers().get(header::SET_COOKIE) {
        let value = value.to_str().unwrap();
        assert!(value.starts_with("__Host-itoms_session="));
        for setting in ["Path=/", "HttpOnly", "SameSite=Strict", "Secure"] {
            assert!(value.split("; ").any(|part| part == setting));
        }
        cookie = value.split(';').next().unwrap().to_owned();
    }
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
    (
        status,
        cookie,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn login(app: &Router, user: &str, password: &str) -> (String, Value) {
    let (status, cookie, body) = call(
        app,
        "login",
        "",
        ORIGIN,
        Some(json!({"username": user, "password": password})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    (cookie, body["enrollment_key"].clone())
}

async fn enroll(app: &Router, user: &str) -> (String, String, Value, totp_rs::TOTP) {
    let (pending, seed) = login(app, user, PASSWORD).await;
    assert_eq!(
        call(app, "session", &pending, "", None).await.0,
        StatusCode::UNAUTHORIZED
    );
    let secret = totp_rs::Secret::Encoded(seed.as_str().unwrap().to_owned())
        .to_bytes()
        .unwrap();
    let totp = totp_rs::TOTP::new(totp_rs::Algorithm::SHA1, 6, 0, 30, secret).unwrap();
    let code = totp.generate_current().unwrap();
    let (status, cookie, body) =
        call(app, "mfa", &pending, ORIGIN, Some(json!({"code": code}))).await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(cookie, pending);
    assert_eq!(body["recovery_codes"].as_array().unwrap().len(), 10);
    assert_eq!(
        call(app, "mfa", &pending, ORIGIN, Some(json!({"code": code})))
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    (cookie, code, body["recovery_codes"].clone(), totp)
}

pub(super) fn test_db_options() -> PgConnectOptions {
    let port = std::env::var("ITOMS_TEST_PG_PORT")
        .expect("Run node tests/tickets/run.mjs for an isolated PostgreSQL database")
        .parse::<u16>()
        .expect("Invalid test database port");
    assert!(port > 1024 && port != 55432, "Use a disposable test port");
    PgConnectOptions::new()
        .host("127.0.0.1")
        .port(port)
        .username("itoms_dev")
        .database("itoms_dev")
        .password(&std::env::var("ITOMS_TEST_PG_PASSWORD").expect("Missing test database password"))
}

#[tokio::test]
#[ignore = "requires the disposable PostgreSQL provisioned by node tests/tickets/run.mjs"]
async fn auth_workflows() {
    let options = test_db_options();
    let base = PgPool::connect_with(options.clone()).await.unwrap();
    let schema = format!("auth_test_{}", hex::encode(crypto::random::<8>()));
    sqlx::query(&format!("CREATE SCHEMA {schema}"))
        .execute(&base)
        .await
        .unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options.clone().options([("search_path", schema.as_str())]))
        .await
        .unwrap();
    sqlx::migrate::Migrator::new(std::path::Path::new("migrations"))
        .await
        .unwrap()
        .run(&pool)
        .await
        .unwrap();

    let (first, concurrent) = tokio::join!(
        bootstrap(&pool, "first-admin", PASSWORD.into()),
        bootstrap(&pool, "concurrent-admin", PASSWORD.into()),
    );
    let admin = match (first, concurrent) {
        (Ok(()), Err(Error::Conflict)) => "first-admin",
        (Err(Error::Conflict), Ok(())) => "concurrent-admin",
        result => panic!("Unexpected bootstrap results: {result:?}"),
    };
    let runtime = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(
            options.options([("search_path", schema.as_str()), ("role", "itoms_runtime")]),
        )
        .await
        .unwrap();
    for query in [
        "SELECT * FROM auth_audit",
        "UPDATE auth_users SET role = 'operator'",
        "DELETE FROM auth_users",
        "ALTER TABLE auth_audit DISABLE TRIGGER ALL",
        "UPDATE auth_audit SET event = 'forged'",
        "TRUNCATE auth_audit",
        "CREATE TABLE unauthorized (id integer)",
        "CREATE TEMP TABLE unauthorized (id integer)",
        "SELECT * FROM _sqlx_migrations",
    ] {
        let error = sqlx::query(query).execute(&runtime).await.expect_err(query);
        assert_eq!(
            error.as_database_error().unwrap().code().as_deref(),
            Some("42501"),
            "{query}"
        );
    }
    let app = routes(Arc::new(Auth {
        pool: runtime.clone(),
        key: crypto::random::<32>(),
        origin: ORIGIN.into(),
        secure: true,
        dummy_hash: crypto::hash("synthetic timing placeholder".into())
            .await
            .unwrap(),
    }));
    for origin in ["", "https://wrong.test", "null"] {
        assert_eq!(
            call(&app, "login", "", origin, Some(json!({}))).await.0,
            StatusCode::FORBIDDEN
        );
    }
    let credentials = json!({"username": admin, "password": "wrong"});
    assert_eq!(
        call(&app, "login", "", ORIGIN, Some(credentials)).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (signed, totp, codes, _) = enroll(&app, admin).await;
    let (pending, seed) = login(&app, admin, PASSWORD).await;
    assert!(seed.is_null());
    assert_eq!(
        call(&app, "mfa", &pending, ORIGIN, Some(json!({"code": totp})))
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let (other_pending, _) = login(&app, admin, PASSWORD).await;
    let recovery = json!({"code": codes[0], "recovery": true});
    let (a, b) = tokio::join!(
        call(&app, "mfa", &pending, ORIGIN, Some(recovery.clone())),
        call(&app, "mfa", &other_pending, ORIGIN, Some(recovery)),
    );
    let recovered = match (a, b) {
        ((StatusCode::OK, cookie, _), (StatusCode::UNAUTHORIZED, _, _))
        | ((StatusCode::UNAUTHORIZED, _, _), (StatusCode::OK, cookie, _)) => cookie,
        _ => panic!("Exactly one recovery request must succeed"),
    };

    let peer = json!({"username": "second-admin", "password": PASSWORD, "role": "admin"});
    assert_eq!(
        call(&app, "users", "", ORIGIN, Some(peer.clone())).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&app, "users", &signed, "", Some(peer.clone())).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&app, "users", &signed, ORIGIN, Some(peer)).await.0,
        StatusCode::CREATED
    );
    let (second, _, second_codes, _) = enroll(&app, "second-admin").await;
    let operator = json!({"username": "operator-one", "password": PASSWORD, "role": "operator"});
    assert_eq!(
        call(&app, "users", &second, ORIGIN, Some(operator.clone()))
            .await
            .0,
        StatusCode::CREATED
    );
    let (operator_cookie, _, operator_codes, operator_totp) = enroll(&app, "operator-one").await;
    assert_eq!(
        call(&app, "users", &operator_cookie, ORIGIN, Some(operator))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let renew = json!({"password": PASSWORD, "code": operator_totp.generate(now + 30)});
    let (a, b) = tokio::join!(
        call(
            &app,
            "recovery-codes",
            &operator_cookie,
            ORIGIN,
            Some(renew.clone())
        ),
        call(
            &app,
            "recovery-codes",
            &operator_cookie,
            ORIGIN,
            Some(renew)
        ),
    );
    let renewed = match (a, b) {
        ((StatusCode::OK, _, body), (StatusCode::UNAUTHORIZED, _, _))
        | ((StatusCode::UNAUTHORIZED, _, _), (StatusCode::OK, _, body)) => body,
        _ => panic!("Exactly one renewal must succeed"),
    };
    assert_eq!(renewed["recovery_codes"].as_array().unwrap().len(), 10);
    let (operator_pending, _) = login(&app, "operator-one", PASSWORD).await;
    assert_eq!(
        call(
            &app,
            "mfa",
            &operator_pending,
            ORIGIN,
            Some(json!({
                "code": operator_codes[0], "recovery":true,
            }))
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&app, "logout", &operator_cookie, ORIGIN, Some(json!({})))
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&app, "session", &operator_cookie, "", None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&app, "mfa/reset", &second, ORIGIN, Some(json!({})))
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let last_code = second_codes[0].as_str().unwrap();
    sqlx::query(
        "DELETE FROM auth_recovery_codes WHERE user_id = (SELECT id FROM auth_users WHERE username = 'second-admin')
         AND code_hash <> $1",
    ).bind(crypto::digest(last_code)).execute(&pool).await.unwrap();
    let (reset, _) = login(&app, "second-admin", PASSWORD).await;
    let factor = json!({"recovery":true,"code": last_code});
    assert_eq!(
        call(&app, "mfa", &reset, ORIGIN, Some(factor)).await.0,
        StatusCode::CONFLICT
    );
    let (status, _, challenge) = call(&app, "mfa/reset", &reset, ORIGIN, Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK);
    let secret = totp_rs::Secret::Encoded(challenge["enrollment_key"].as_str().unwrap().into())
        .to_bytes()
        .unwrap();
    let replacement = totp_rs::TOTP::new(totp_rs::Algorithm::SHA1, 6, 0, 30, secret)
        .unwrap()
        .generate_current()
        .unwrap();
    assert_eq!(
        call(
            &app,
            "mfa",
            &reset,
            ORIGIN,
            Some(json!({
                "recovery":true,"code":"invalid","replacement_code":replacement,
            }))
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&app, "session", &second, "", None).await.0,
        StatusCode::OK
    );
    let finish = json!({"recovery":true,"code":last_code,"replacement_code":replacement});
    let (a, b) = tokio::join!(
        call(&app, "mfa", &reset, ORIGIN, Some(finish.clone())),
        call(&app, "mfa", &reset, ORIGIN, Some(finish)),
    );
    assert!(
        (a.0 == StatusCode::OK && b.0 == StatusCode::UNAUTHORIZED)
            || (b.0 == StatusCode::OK && a.0 == StatusCode::UNAUTHORIZED)
    );
    assert_eq!(
        call(&app, "session", &second, "", None).await.0,
        StatusCode::UNAUTHORIZED
    );

    let new_password = "changed synthetic passphrase only";
    assert_eq!(
        call(
            &app,
            "password",
            &signed,
            ORIGIN,
            Some(json!({
                "current_password": PASSWORD, "new_password": new_password,
            }))
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    for cookie in [&signed, &recovered] {
        assert_eq!(
            call(&app, "session", cookie, "", None).await.0,
            StatusCode::UNAUTHORIZED
        );
    }
    let (_, seed) = login(&app, admin, new_password).await;
    assert!(seed.is_null());
    for _ in 0..3 {
        assert_eq!(
            call(
                &app,
                "login",
                "",
                ORIGIN,
                Some(json!({
                    "username": admin, "password": PASSWORD,
                }))
            )
            .await
            .0,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        call(
            &app,
            "login",
            "",
            ORIGIN,
            Some(json!({
                "username": admin, "password": new_password,
            }))
        )
        .await
        .0,
        StatusCode::TOO_MANY_REQUESTS
    );
    for attempt in 0..9 {
        let expected = if attempt < 8 {
            StatusCode::UNAUTHORIZED
        } else {
            StatusCode::TOO_MANY_REQUESTS
        };
        assert_eq!(
            call(
                &app,
                "login",
                "",
                ORIGIN,
                Some(json!({
                    "username":"nonexistent-account", "password":"wrong"
                }))
            )
            .await
            .0,
            expected
        );
    }

    let hashes: Vec<String> = sqlx::query_scalar("SELECT password_hash FROM auth_users")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(
        hashes
            .iter()
            .all(|hash| hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"))
    );
    let events: Vec<String> = sqlx::query_scalar("SELECT event FROM auth_audit")
        .fetch_all(&pool)
        .await
        .unwrap();
    for event in [
        "initial_admin_created",
        "login_failed",
        "mfa_enrolled",
        "mfa_failed",
        "recovery_used",
        "account_created",
        "login_succeeded",
        "logout",
        "password_changed",
        "account_creation_denied",
        "final_recovery_code_preserved",
        "mfa_reset_completed",
        "recovery_codes_regenerated",
    ] {
        assert!(events.iter().any(|name| name == event), "Missing {event}");
    }
    assert!(
        sqlx::query("DELETE FROM auth_audit")
            .execute(&pool)
            .await
            .is_err()
    );
    runtime.close().await;
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&base)
        .await
        .unwrap();
}

#[tokio::test]
async fn cryptography_round_trip() {
    let hash = crypto::hash(PASSWORD.into()).await.unwrap();
    assert!(crypto::verify(PASSWORD.into(), hash.clone()).await.unwrap());
    assert!(!crypto::verify("wrong password".into(), hash).await.unwrap());
    let key = crypto::random::<32>();
    let secret = crypto::random::<20>();
    let mut ciphertext = crypto::seal(&key, &secret).unwrap();
    assert_eq!(crypto::open(&key, &ciphertext).unwrap(), secret);
    ciphertext[13] ^= 1;
    assert!(crypto::open(&key, &ciphertext).is_err());
}
