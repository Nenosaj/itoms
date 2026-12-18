#[cfg(test)]
#[path = "../calendar/integration.rs"]
mod calendar_tests;
mod crypto;
#[cfg(test)]
#[path = "../service/governance_tests.rs"]
mod governance_tests;
#[cfg(test)]
#[path = "../maintenance/tests.rs"]
mod maintenance_tests;
#[cfg(test)]
#[path = "../operations/integration.rs"]
mod operations_tests;
#[cfg(test)]
#[path = "../projects/integration.rs"]
mod project_tests;
#[cfg(test)]
mod reports_tests;
#[cfg(test)]
mod resources_tests;
#[cfg(test)]
#[path = "../service/integration.rs"]
mod service_tests;
mod settings;
#[cfg(test)]
#[path = "../tasks/integration.rs"]
mod task_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
#[path = "../tickets/tests.rs"]
mod ticket_tests;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use std::{env, sync::Arc};

type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Invalid,
    Unauthenticated,
    Forbidden,
    Conflict,
    StaleSettings,
    SelfStatusChange,
    MissingAccount,
    FinalRecoveryCode,
    Limited,
    Internal,
}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        if matches!(&error, sqlx::Error::Database(db) if db.is_unique_violation()) {
            Self::Conflict
        } else {
            Self::Internal
        }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::Invalid => (StatusCode::BAD_REQUEST, "Invalid account details"),
            Self::Unauthenticated => (
                StatusCode::UNAUTHORIZED,
                "Credentials or session were not accepted",
            ),
            Self::Forbidden => (StatusCode::FORBIDDEN, "Request forbidden"),
            Self::Conflict => (StatusCode::CONFLICT, "Account or enrollment already exists"),
            Self::StaleSettings => (
                StatusCode::CONFLICT,
                "Account settings changed. Reload before saving.",
            ),
            Self::SelfStatusChange => (
                StatusCode::FORBIDDEN,
                "You cannot change your own account status or deactivate the last active administrator.",
            ),
            Self::MissingAccount => (StatusCode::NOT_FOUND, "Account not found"),
            Self::FinalRecoveryCode => (
                StatusCode::CONFLICT,
                "Use Reset authenticator with your final recovery code to keep access to your account",
            ),
            Self::Limited => (
                StatusCode::TOO_MANY_REQUESTS,
                "Too many attempts. Try again in a minute.",
            ),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Authentication unavailable",
            ),
        };
        #[derive(Serialize)]
        struct Body {
            error: &'static str,
        }
        (status, Json(Body { error: message })).into_response()
    }
}

pub(crate) struct Auth {
    pub(crate) pool: PgPool,
    key: [u8; 32],
    origin: String,
    secure: bool,
    dummy_hash: String,
}

pub async fn router(pool: PgPool) -> Result<Router> {
    let origin = env::var("ITOMS_AUTH_ORIGIN").map_err(|_| Error::Invalid)?;
    let uri: Uri = origin.parse().map_err(|_| Error::Invalid)?;
    let secure = uri.scheme_str() == Some("https");
    if !secure && origin != "http://127.0.0.1:5173" {
        return Err(Error::Invalid);
    }
    let authority = uri.authority().ok_or(Error::Invalid)?;
    if !uri.path().eq("/")
        || uri.query().is_some()
        || authority.as_str().contains('@')
        || origin != format!("{}://{authority}", uri.scheme_str().ok_or(Error::Invalid)?)
    {
        return Err(Error::Invalid);
    }
    let mut key = [0; 32];
    hex::decode_to_slice(
        env::var("ITOMS_AUTH_KEY").map_err(|_| Error::Invalid)?,
        &mut key,
    )
    .map_err(|_| Error::Invalid)?;
    let auth = Arc::new(Auth {
        pool,
        key,
        origin,
        secure,
        dummy_hash: crypto::hash(hex::encode(crypto::random::<32>())).await?,
    });
    Ok(routes(auth))
}

fn routes(auth: Arc<Auth>) -> Router {
    Router::new()
        .route("/api/auth/login", post(login))
        .route("/api/auth/mfa", post(mfa))
        .route("/api/auth/mfa/reset", post(start_reset))
        .route("/api/auth/recovery-codes", post(regenerate))
        .route("/api/auth/session", get(session))
        .route("/api/auth/logout", post(logout))
        .route("/api/auth/password", post(password))
        .route("/api/auth/users", post(create_user))
        .merge(crate::tickets::routes())
        .merge(crate::tasks::routes())
        .merge(crate::maintenance::routes())
        .merge(crate::projects::routes())
        .merge(crate::calendar::routes())
        .merge(crate::operations::routes())
        .merge(crate::reports::routes())
        .merge(crate::service::routes())
        .merge(crate::resources::routes())
        .merge(settings::routes())
        .layer(DefaultBodyLimit::max(4096))
        .layer(middleware::from_fn_with_state(
            auth.clone(),
            browser_boundary,
        ))
        .with_state(auth)
}

pub(crate) struct Staff {
    pub(crate) id: i64,
    token: Vec<u8>,
    admin: bool,
}

impl axum::extract::FromRequestParts<Arc<Auth>> for Staff {
    type Rejection = Error;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        auth: &Arc<Auth>,
    ) -> Result<Self> {
        let token = active_token(auth, &parts.headers)?;
        let (id, _, role) = principal(&mut *auth.pool.acquire().await?, &token).await?;
        if !matches!(role.as_str(), "admin" | "operator") {
            return Err(Error::Forbidden);
        }
        Ok(Self {
            id,
            token,
            admin: role == "admin",
        })
    }
}

impl Staff {
    pub(crate) fn is_admin(&self) -> bool {
        self.admin
    }

    pub(crate) async fn recheck(&self, conn: &mut PgConnection) -> Result<()> {
        principal(conn, &self.token).await?;
        Ok(())
    }
}

async fn browser_boundary(State(auth): State<Arc<Auth>>, req: Request, next: Next) -> Response {
    let mut origins = req.headers().get_all(header::ORIGIN).iter();
    let mut response = if req.method().is_safe()
        || (origins
            .next()
            .is_some_and(|origin| origin.as_bytes() == auth.origin.as_bytes())
            && origins.next().is_none())
    {
        next.run(req).await
    } else {
        Error::Forbidden.into_response()
    };
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[derive(Deserialize)]
struct Credentials {
    username: String,
    password: String,
}

#[derive(Serialize)]
struct Profile {
    username: String,
    role: String,
}

#[derive(Serialize)]
struct Challenge {
    enrollment_key: Option<String>,
}

#[derive(Deserialize)]
struct Factor {
    code: String,
    #[serde(default)]
    recovery: bool,
    replacement_code: Option<String>,
}

#[derive(Deserialize)]
struct Regenerate {
    password: String,
    code: String,
}

#[derive(Serialize)]
struct SignedIn {
    recovery_codes: Vec<String>,
}

#[derive(Deserialize)]
struct PasswordChange {
    current_password: String,
    new_password: String,
}

#[derive(Deserialize)]
struct NewUser {
    username: String,
    password: String,
    role: Role,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Role {
    Admin,
    Operator,
}

impl Role {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Operator => "operator",
        }
    }
}

fn username(input: &str) -> Result<String> {
    if !(3..=64).contains(&input.len())
        || !input.as_bytes()[0].is_ascii_alphanumeric()
        || !input
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
    {
        return Err(Error::Invalid);
    }
    Ok(input.to_ascii_lowercase())
}

fn new_password(input: &str) -> Result<()> {
    if input.chars().count() < 15 || input.len() > 256 {
        return Err(Error::Invalid);
    }
    Ok(())
}

fn cookie_name(auth: &Auth) -> &'static str {
    if auth.secure {
        "__Host-itoms_session"
    } else {
        "itoms_dev_session"
    }
}

fn token(auth: &Auth, headers: &HeaderMap) -> Option<Vec<u8>> {
    let mut tokens = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter(|(key, _)| *key == cookie_name(auth))
        .map(|(_, value)| value);
    let value = tokens.next()?;
    (tokens.next().is_none() && value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| crypto::digest(value))
}

fn with_cookie(
    auth: &Auth,
    value: &str,
    seconds: i64,
    body: impl IntoResponse,
) -> Result<Response> {
    let secure = if auth.secure { "; Secure" } else { "" };
    let cookie = format!(
        "{}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={seconds}{secure}",
        cookie_name(auth)
    );
    let mut response = body.into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie).map_err(|_| Error::Internal)?,
    );
    Ok(response)
}

async fn audit(
    conn: &mut PgConnection,
    event: &str,
    actor: Option<i64>,
    subject: Option<i64>,
) -> Result<()> {
    sqlx::query("INSERT INTO auth_audit(event, actor_id, subject_id) VALUES ($1, $2, $3)")
        .bind(event)
        .bind(actor)
        .bind(subject)
        .execute(conn)
        .await?;
    Ok(())
}

async fn limit(pool: &PgPool, scope: &str, max: i32) -> Result<()> {
    let count: Option<i32> = sqlx::query_scalar(
        "INSERT INTO auth_rate_limits VALUES ($1, now(), 1)
         ON CONFLICT (scope) DO UPDATE SET
           attempts = CASE WHEN auth_rate_limits.window_start <= now() - interval '1 minute'
                           THEN 1 ELSE auth_rate_limits.attempts + 1 END,
           window_start = CASE WHEN auth_rate_limits.window_start <= now() - interval '1 minute'
                               THEN now() ELSE auth_rate_limits.window_start END
         WHERE auth_rate_limits.attempts < $2 OR auth_rate_limits.window_start <= now() - interval '1 minute'
         RETURNING attempts")
         .bind(scope).bind(max).fetch_optional(pool).await?;
    if count.is_none() {
        return Err(Error::Limited);
    }
    Ok(())
}

async fn issue(
    tx: &mut Transaction<'_, Postgres>,
    id: i64,
    verified: bool,
    secret: Option<Vec<u8>>,
    seconds: i64,
) -> Result<String> {
    let value = hex::encode(crypto::random::<32>());
    sqlx::query(
        "INSERT INTO auth_sessions VALUES ($1, $2, $3, $4, now() + $5 * interval '1 second')",
    )
    .bind(crypto::digest(&value))
    .bind(id)
    .bind(verified)
    .bind(secret)
    .bind(seconds as f64)
    .execute(&mut **tx)
    .await?;
    Ok(value)
}

async fn login(
    State(auth): State<Arc<Auth>>,
    headers: HeaderMap,
    Json(input): Json<Credentials>,
) -> Result<Response> {
    limit(&auth.pool, "login", 40).await?;
    let name = username(&input.username).unwrap_or_default();
    // Use the same attempt budget for an existing name and an unknown one.
    // The global budget bounds new buckets, and idle login buckets expire.
    sqlx::query(
        "DELETE FROM auth_rate_limits WHERE scope IN (
            SELECT scope FROM auth_rate_limits
            WHERE scope LIKE 'login-name:%' AND window_start <= now() - interval '5 minutes'
            ORDER BY window_start LIMIT 32 FOR UPDATE SKIP LOCKED
        )",
    )
    .execute(&auth.pool)
    .await?;
    let bucket = hex::encode(crypto::digest(&name));
    limit(&auth.pool, &format!("login-name:{bucket}"), 8).await?;
    let mut conn = auth.pool.acquire().await?;
    let account: Option<(i64, String, i64)> = sqlx::query_as(
        "SELECT id, password_hash, password_version FROM auth_users WHERE username = $1 AND active",
    )
    .bind(name)
    .fetch_optional(&mut *conn)
    .await?;
    drop(conn);
    let hash = account
        .as_ref()
        .map_or_else(|| auth.dummy_hash.clone(), |row| row.1.clone());
    let valid = input.password.len() <= 256 && crypto::verify(input.password, hash).await?;
    let subject = account.as_ref().map(|row| row.0);
    let Some((id, _, version)) = account.filter(|_| valid) else {
        audit(
            &mut *auth.pool.acquire().await?,
            "login_failed",
            None,
            subject,
        )
        .await?;
        return Err(Error::Unauthenticated);
    };
    // Avoid locking unrelated expired sessions while holding an account lock.
    sqlx::query(
        "DELETE FROM auth_sessions WHERE token_hash IN (
            SELECT token_hash FROM auth_sessions WHERE expires_at <= now()
            ORDER BY expires_at LIMIT 32 FOR UPDATE SKIP LOCKED
        )",
    )
    .execute(&auth.pool)
    .await?;
    let mut tx = auth.pool.begin().await?;
    let enrolled: Option<bool> = sqlx::query_scalar(
        "SELECT totp_secret IS NOT NULL FROM auth_users WHERE id = $1 AND password_version = $2 AND active FOR UPDATE",
    ).bind(id).bind(version).fetch_optional(&mut *tx).await?;
    let enrolled = enrolled.ok_or(Error::Unauthenticated)?;
    if let Some(prior) = token(&auth, &headers) {
        sqlx::query("DELETE FROM auth_sessions WHERE token_hash = $1")
            .bind(prior)
            .execute(&mut *tx)
            .await?;
    }
    let (key, sealed) = if enrolled {
        (None, None)
    } else {
        let secret = crypto::random::<20>().to_vec();
        let sealed = crypto::seal(&auth.key, &secret)?;
        (Some(crypto::encoded(secret)), Some(sealed))
    };
    let value = issue(&mut tx, id, false, sealed, 300).await?;
    audit(&mut tx, "password_verified", Some(id), None).await?;
    tx.commit().await?;
    with_cookie(
        &auth,
        &value,
        300,
        Json(Challenge {
            enrollment_key: key,
        }),
    )
}

async fn pending_identity(auth: &Auth, headers: &HeaderMap) -> Result<(i64, Vec<u8>)> {
    limit(&auth.pool, "mfa", 60).await?;
    let token = active_token(auth, headers)?;
    let id: i64 = sqlx::query_scalar(
        "SELECT user_id FROM auth_sessions WHERE token_hash = $1 AND NOT verified AND expires_at > now()",
    ).bind(&token).fetch_optional(&auth.pool).await?.ok_or(Error::Unauthenticated)?;
    limit(&auth.pool, &format!("mfa:{id}"), 8).await?;
    Ok((id, token))
}

async fn start_reset(State(auth): State<Arc<Auth>>, headers: HeaderMap) -> Result<Json<Challenge>> {
    let (id, token) = pending_identity(&auth, &headers).await?;
    let secret = crypto::random::<20>().to_vec();
    let sealed = crypto::seal(&auth.key, &secret)?;
    let mut tx = auth.pool.begin().await?;
    let enrolled: bool = sqlx::query_scalar(
        "SELECT totp_secret IS NOT NULL FROM auth_users WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if !enrolled {
        return Err(Error::Unauthenticated);
    }
    let changed = sqlx::query(
        "UPDATE auth_sessions SET enrollment_secret = $2
         WHERE token_hash = $1 AND NOT verified AND expires_at > clock_timestamp()",
    )
    .bind(token)
    .bind(sealed)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if changed != 1 {
        return Err(Error::Unauthenticated);
    }
    audit(&mut tx, "mfa_reset_started", Some(id), None).await?;
    tx.commit().await?;
    Ok(Json(Challenge {
        enrollment_key: Some(crypto::encoded(secret)),
    }))
}

async fn mfa(
    State(auth): State<Arc<Auth>>,
    headers: HeaderMap,
    Json(input): Json<Factor>,
) -> Result<Response> {
    let (id, token) = pending_identity(&auth, &headers).await?;
    let mut tx = auth.pool.begin().await?;
    let (secret, last): (Option<Vec<u8>>, i64) = sqlx::query_as(
        "SELECT totp_secret, last_totp_step FROM auth_users WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    let pending: Option<Vec<u8>> = sqlx::query_scalar(
        "SELECT enrollment_secret FROM auth_sessions
         WHERE token_hash = $1 AND NOT verified AND expires_at > clock_timestamp() FOR UPDATE",
    )
    .bind(&token)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::Unauthenticated)?;
    let enrolling = secret.is_none();
    let resetting = !enrolling && input.replacement_code.is_some() && pending.is_some();
    if (!enrolling && pending.is_some() && !resetting)
        || (input.replacement_code.is_some() && !resetting)
    {
        return Err(Error::Unauthenticated);
    }
    let replacement_step = if resetting {
        let blob = pending.as_deref().ok_or(Error::Internal)?;
        let replacement = input.replacement_code.as_deref().ok_or(Error::Internal)?;
        let step = checked_totp(&auth, blob, replacement, -1)?;
        if step.is_none() {
            audit(&mut tx, "mfa_reset_failed", Some(id), None).await?;
            tx.commit().await?;
            return Err(Error::Unauthenticated);
        }
        step
    } else {
        None
    };
    let code = input.code.trim();
    let mut step = None;
    let valid = if input.recovery && !enrolling && code.len() == 32 {
        let digest = crypto::digest(&code.to_ascii_lowercase());
        // Keep the final code usable for an atomic reset, even if a user
        // abandons the flow after proving their password.
        if !resetting {
            let (matches, remaining): (bool, i64) = sqlx::query_as(
                "SELECT COALESCE(bool_or(code_hash = $2), false), count(*)
                 FROM auth_recovery_codes WHERE user_id = $1",
            )
            .bind(id)
            .bind(&digest)
            .fetch_one(&mut *tx)
            .await?;
            if matches && remaining == 1 {
                audit(&mut tx, "final_recovery_code_preserved", Some(id), None).await?;
                tx.commit().await?;
                return Err(Error::FinalRecoveryCode);
            }
        }
        sqlx::query("DELETE FROM auth_recovery_codes WHERE user_id = $1 AND code_hash = $2")
            .bind(id)
            .bind(digest)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 1
    } else if !input.recovery {
        let blob = secret
            .as_deref()
            .or(pending.as_deref())
            .ok_or(Error::Internal)?;
        step = checked_totp(&auth, blob, code, last)?;
        step.is_some()
    } else {
        false
    };
    if !valid {
        audit(
            &mut tx,
            if resetting {
                "mfa_reset_failed"
            } else {
                "mfa_failed"
            },
            Some(id),
            None,
        )
        .await?;
        tx.commit().await?;
        return Err(Error::Unauthenticated);
    }

    if let Some(step) = replacement_step {
        sqlx::query("UPDATE auth_users SET last_totp_step = $2, totp_secret = $3 WHERE id = $1")
            .bind(id)
            .bind(step)
            .bind(&pending)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM auth_sessions WHERE user_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        audit(&mut tx, "mfa_reset_completed", Some(id), None).await?;
    } else if let Some(step) = step {
        sqlx::query("UPDATE auth_users SET last_totp_step = $2, totp_secret = COALESCE(totp_secret, $3) WHERE id = $1")
            .bind(id).bind(step).bind(&pending).execute(&mut *tx).await?;
    }
    let recovery_codes = if enrolling || resetting {
        rotate_codes(&mut tx, id).await?
    } else {
        Vec::new()
    };
    if enrolling {
        audit(&mut tx, "mfa_enrolled", Some(id), None).await?;
    }
    sqlx::query("DELETE FROM auth_sessions WHERE token_hash = $1")
        .bind(token)
        .execute(&mut *tx)
        .await?;
    let value = issue(&mut tx, id, true, None, 28_800).await?;
    audit(
        &mut tx,
        if input.recovery {
            "recovery_used"
        } else {
            "login_succeeded"
        },
        Some(id),
        None,
    )
    .await?;
    tx.commit().await?;
    with_cookie(&auth, &value, 28_800, Json(SignedIn { recovery_codes }))
}

fn checked_totp(auth: &Auth, blob: &[u8], code: &str, last: i64) -> Result<Option<i64>> {
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(None);
    }
    crypto::totp_step(crypto::open(&auth.key, blob)?, code, last)
}

async fn rotate_codes(conn: &mut PgConnection, id: i64) -> Result<Vec<String>> {
    sqlx::query("DELETE FROM auth_recovery_codes WHERE user_id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    let mut codes = Vec::with_capacity(10);
    for _ in 0..10 {
        let code = hex::encode(crypto::random::<16>());
        sqlx::query("INSERT INTO auth_recovery_codes VALUES ($1, $2)")
            .bind(id)
            .bind(crypto::digest(&code))
            .execute(&mut *conn)
            .await?;
        codes.push(code);
    }
    Ok(codes)
}

async fn regenerate(
    State(auth): State<Arc<Auth>>,
    headers: HeaderMap,
    Json(input): Json<Regenerate>,
) -> Result<Json<SignedIn>> {
    let token = active_token(&auth, &headers)?;
    let (id, _, _) = principal(&mut *auth.pool.acquire().await?, &token).await?;
    limit(&auth.pool, &format!("mfa:{id}"), 8).await?;
    let (hash, version): (String, i64) =
        sqlx::query_as("SELECT password_hash, password_version FROM auth_users WHERE id = $1")
            .bind(id)
            .fetch_one(&auth.pool)
            .await?;
    if input.password.len() > 256 || !crypto::verify(input.password, hash).await? {
        audit(
            &mut *auth.pool.acquire().await?,
            "recovery_regeneration_failed",
            Some(id),
            None,
        )
        .await?;
        return Err(Error::Unauthenticated);
    }
    let mut tx = auth.pool.begin().await?;
    let (secret, last, current): (Vec<u8>, i64, i64) = sqlx::query_as(
        "SELECT totp_secret, last_totp_step, password_version FROM auth_users WHERE id = $1 FOR UPDATE",
    ).bind(id).fetch_one(&mut *tx).await?;
    principal(&mut tx, &token).await?;
    if current != version {
        return Err(Error::Unauthenticated);
    }
    let Some(step) = checked_totp(&auth, &secret, input.code.trim(), last)? else {
        audit(&mut tx, "recovery_regeneration_failed", Some(id), None).await?;
        tx.commit().await?;
        return Err(Error::Unauthenticated);
    };
    sqlx::query("UPDATE auth_users SET last_totp_step = $2 WHERE id = $1")
        .bind(id)
        .bind(step)
        .execute(&mut *tx)
        .await?;
    let recovery_codes = rotate_codes(&mut tx, id).await?;
    audit(&mut tx, "recovery_codes_regenerated", Some(id), None).await?;
    tx.commit().await?;
    Ok(Json(SignedIn { recovery_codes }))
}

fn active_token(auth: &Auth, headers: &HeaderMap) -> Result<Vec<u8>> {
    token(auth, headers).ok_or(Error::Unauthenticated)
}

async fn principal(conn: &mut PgConnection, token: &[u8]) -> Result<(i64, String, String)> {
    sqlx::query_as(
        "SELECT u.id, u.username, u.role FROM auth_sessions s JOIN auth_users u ON u.id = s.user_id
         WHERE s.token_hash = $1 AND s.verified AND s.expires_at > clock_timestamp() AND u.active
         FOR SHARE OF s",
    )
    .bind(token)
    .fetch_optional(conn)
    .await?
    .ok_or(Error::Unauthenticated)
}

async fn session(State(auth): State<Arc<Auth>>, headers: HeaderMap) -> Result<Json<Profile>> {
    let (_, username, role) = principal(
        &mut *auth.pool.acquire().await?,
        &active_token(&auth, &headers)?,
    )
    .await?;
    Ok(Json(Profile { username, role }))
}

async fn logout(State(auth): State<Arc<Auth>>, headers: HeaderMap) -> Result<Response> {
    if let Some(token) = token(&auth, &headers) {
        let mut tx = auth.pool.begin().await?;
        let id =
            sqlx::query_scalar("DELETE FROM auth_sessions WHERE token_hash = $1 RETURNING user_id")
                .bind(token)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some(id) = id {
            audit(&mut tx, "logout", Some(id), None).await?;
        }
        tx.commit().await?;
    }
    with_cookie(&auth, "", 0, StatusCode::NO_CONTENT)
}

async fn password(
    State(auth): State<Arc<Auth>>,
    headers: HeaderMap,
    Json(input): Json<PasswordChange>,
) -> Result<Response> {
    let token = active_token(&auth, &headers)?;
    let (id, _, _) = principal(&mut *auth.pool.acquire().await?, &token).await?;
    limit(&auth.pool, &format!("password:{id}"), 5).await?;
    new_password(&input.new_password)?;
    let (hash, version): (String, i64) =
        sqlx::query_as("SELECT password_hash, password_version FROM auth_users WHERE id = $1")
            .bind(id)
            .fetch_one(&auth.pool)
            .await?;
    if input.current_password.len() > 256 || !crypto::verify(input.current_password, hash).await? {
        audit(
            &mut *auth.pool.acquire().await?,
            "password_change_failed",
            Some(id),
            None,
        )
        .await?;
        return Err(Error::Unauthenticated);
    }
    let hash = crypto::hash(input.new_password).await?;
    let mut tx = auth.pool.begin().await?;
    let current: i64 =
        sqlx::query_scalar("SELECT password_version FROM auth_users WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    principal(&mut tx, &token).await?;
    if current != version {
        return Err(Error::Unauthenticated);
    }
    sqlx::query("UPDATE auth_users SET password_hash = $2, password_version = password_version + 1 WHERE id = $1")
        .bind(id).bind(hash).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM auth_sessions WHERE user_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    audit(&mut tx, "password_changed", Some(id), None).await?;
    tx.commit().await?;
    with_cookie(&auth, "", 0, StatusCode::NO_CONTENT)
}

async fn create_user(
    State(auth): State<Arc<Auth>>,
    headers: HeaderMap,
    Json(input): Json<NewUser>,
) -> Result<StatusCode> {
    let token = active_token(&auth, &headers)?;
    let (actor, _, role) = principal(&mut *auth.pool.acquire().await?, &token).await?;
    if role != "admin" {
        limit(&auth.pool, &format!("provision:{actor}"), 5).await?;
        audit(
            &mut *auth.pool.acquire().await?,
            "account_creation_denied",
            Some(actor),
            None,
        )
        .await?;
        return Err(Error::Forbidden);
    }
    limit(&auth.pool, &format!("provision:{actor}"), 5).await?;
    let name = username(&input.username)?;
    new_password(&input.password)?;
    let hash = crypto::hash(input.password).await?;
    let mut tx = auth.pool.begin().await?;
    principal(&mut tx, &token).await?;
    let id = insert_user(&mut tx, name, hash, input.role).await?;
    audit(&mut tx, "account_created", Some(actor), Some(id)).await?;
    tx.commit().await?;
    Ok(StatusCode::CREATED)
}

async fn insert_user(
    conn: &mut PgConnection,
    name: String,
    hash: String,
    role: Role,
) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "INSERT INTO auth_users(username, password_hash, role) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(name)
    .bind(hash)
    .bind(role.as_str())
    .fetch_one(conn)
    .await?)
}

pub async fn bootstrap(pool: &PgPool, name: &str, password: String) -> Result<()> {
    let name = username(name)?;
    new_password(&password)?;
    let hash = crypto::hash(password).await?;
    let mut tx = pool.begin().await?;
    sqlx::query("LOCK TABLE auth_users IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *tx)
        .await?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM auth_users)")
        .fetch_one(&mut *tx)
        .await?;
    if exists {
        return Err(Error::Conflict);
    }
    let id = insert_user(&mut tx, name, hash, Role::Admin).await?;
    audit(&mut tx, "initial_admin_created", None, Some(id)).await?;
    tx.commit().await?;
    Ok(())
}
