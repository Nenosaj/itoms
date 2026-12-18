use super::*;
use axum::{extract::Path, routing::put};
use serde_json::{Value, json};

pub(super) fn routes() -> Router<Arc<Auth>> {
    Router::new()
        .route("/api/settings/profile", get(profile).put(update_profile))
        .route("/api/settings/users", get(users))
        .route("/api/settings/users/{id}", put(status))
        .route("/api/settings/sessions/revoke-others", post(revoke_others))
        .route("/api/settings/system", get(system))
}

fn require_admin(staff: &Staff) -> Result<()> {
    if staff.is_admin() {
        Ok(())
    } else {
        Err(Error::Forbidden)
    }
}

#[derive(Deserialize)]
struct ProfileEdit {
    version: i64,
    display_name: String,
}

async fn profile(State(auth): State<Arc<Auth>>, staff: Staff) -> Result<Json<Value>> {
    let data = sqlx::query_scalar(
        "SELECT jsonb_build_object('username',username,'role',role,'display_name',display_name,'version',settings_version,
         'authenticator_enrolled',totp_secret IS NOT NULL,
         'other_sessions',(SELECT count(*) FROM auth_sessions WHERE user_id=u.id AND verified
                            AND expires_at>clock_timestamp() AND token_hash<>$2))
         FROM auth_users u WHERE id=$1",
    ).bind(staff.id).bind(staff.token).fetch_one(&auth.pool).await?;
    Ok(Json(data))
}

async fn update_profile(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Json(data): Json<ProfileEdit>,
) -> Result<StatusCode> {
    if data.display_name.chars().count() > 100 || data.display_name.chars().any(char::is_control) {
        return Err(Error::Invalid);
    }
    let mut tx = auth.pool.begin().await?;
    sqlx::query("SELECT id FROM auth_users WHERE id=$1 FOR NO KEY UPDATE")
        .bind(staff.id)
        .execute(&mut *tx)
        .await?;
    staff.recheck(&mut tx).await?;
    let changed = sqlx::query(
        "UPDATE auth_users SET display_name=$2,settings_version=settings_version+1
                              WHERE id=$1 AND settings_version=$3",
    )
    .bind(staff.id)
    .bind(data.display_name.trim())
    .bind(data.version)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if changed == 0 {
        return Err(Error::StaleSettings);
    }
    audit(&mut tx, "profile_updated", Some(staff.id), Some(staff.id)).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct UsersPage {
    after: Option<i64>,
}

async fn users(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    axum::extract::Query(page): axum::extract::Query<UsersPage>,
) -> Result<Json<Value>> {
    require_admin(&staff)?;
    let rows: Vec<Value> = sqlx::query_scalar(
        "SELECT jsonb_build_object('id',id,'username',username,'role',role,'active',active,
                                  'version',settings_version,'authenticator_enrolled',totp_secret IS NOT NULL)
         FROM auth_users WHERE id>$1 ORDER BY id LIMIT 51",
    ).bind(page.after.unwrap_or(0)).fetch_all(&auth.pool).await?;
    Ok(Json(
        json!({"items":&rows[..rows.len().min(50)],"more":rows.len()>50}),
    ))
}

#[derive(Deserialize)]
struct StatusEdit {
    version: i64,
    active: bool,
    password: String,
    code: String,
}

async fn status(
    State(auth): State<Arc<Auth>>,
    staff: Staff,
    Path(id): Path<i64>,
    Json(data): Json<StatusEdit>,
) -> Result<StatusCode> {
    require_admin(&staff)?;
    if id == staff.id {
        return Err(Error::SelfStatusChange);
    }
    limit(&auth.pool, &format!("mfa:{}", staff.id), 8).await?;
    let (hash, previous): (String, i64) =
        sqlx::query_as("SELECT password_hash,password_version FROM auth_users WHERE id=$1")
            .bind(staff.id)
            .fetch_one(&auth.pool)
            .await?;
    if data.password.len() > 256 || !crypto::verify(data.password, hash).await? {
        audit(
            &mut *auth.pool.acquire().await?,
            "account_status_denied",
            Some(staff.id),
            None,
        )
        .await?;
        return Err(Error::Unauthenticated);
    }
    let mut tx = auth.pool.begin().await?;
    // Serialize active-administrator decisions, and lock accounts before sessions.
    sqlx::query("SELECT pg_advisory_xact_lock(284712921)")
        .execute(&mut *tx)
        .await?;
    sqlx::query("SELECT id FROM auth_users WHERE id IN ($1,$2) ORDER BY id FOR NO KEY UPDATE")
        .bind(staff.id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    staff.recheck(&mut tx).await?;
    let (secret, last, current): (Vec<u8>, i64, i64) = sqlx::query_as(
        "SELECT totp_secret,last_totp_step,password_version FROM auth_users WHERE id=$1",
    )
    .bind(staff.id)
    .fetch_one(&mut *tx)
    .await?;
    if current != previous {
        return Err(Error::Unauthenticated);
    }
    let Some(step) = checked_totp(&auth, &secret, data.code.trim(), last)? else {
        audit(&mut tx, "account_status_denied", Some(staff.id), None).await?;
        tx.commit().await?;
        return Err(Error::Unauthenticated);
    };
    let (version, active, role): (i64, bool, String) =
        sqlx::query_as("SELECT settings_version,active,role FROM auth_users WHERE id=$1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Error::MissingAccount)?;
    if version != data.version {
        return Err(Error::StaleSettings);
    }
    if active == data.active {
        return Ok(StatusCode::NO_CONTENT);
    }
    if !data.active && role == "admin" {
        let others: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM auth_users WHERE role='admin' AND active AND id<>$1)",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if !others {
            return Err(Error::SelfStatusChange);
        }
    }
    sqlx::query("UPDATE auth_users SET last_totp_step=$2 WHERE id=$1")
        .bind(staff.id)
        .bind(step)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE auth_users SET active=$2,settings_version=settings_version+1 WHERE id=$1")
        .bind(id)
        .bind(data.active)
        .execute(&mut *tx)
        .await?;
    if !data.active {
        sqlx::query("DELETE FROM auth_sessions WHERE user_id=$1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("INSERT INTO auth_audit(event,actor_id,subject_id,change_details) VALUES($1,$2,$3,$4)")
        .bind(if data.active {"account_activated"} else {"account_deactivated"}).bind(staff.id).bind(id)
        .bind(json!({"before_active":active,"after_active":data.active,"before_version":version,"after_version":version+1}))
        .execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn revoke_others(State(auth): State<Arc<Auth>>, staff: Staff) -> Result<StatusCode> {
    let mut tx = auth.pool.begin().await?;
    sqlx::query("SELECT id FROM auth_users WHERE id=$1 FOR NO KEY UPDATE")
        .bind(staff.id)
        .execute(&mut *tx)
        .await?;
    staff.recheck(&mut tx).await?;
    sqlx::query("DELETE FROM auth_sessions WHERE user_id=$1 AND token_hash<>$2")
        .bind(staff.id)
        .bind(&staff.token)
        .execute(&mut *tx)
        .await?;
    audit(&mut tx, "other_sessions_revoked", Some(staff.id), None).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn system(_staff: Staff) -> Json<Value> {
    Json(
        json!({"application":"ITOMS","version":env!("CARGO_PKG_VERSION"),"timezone":"Asia/Manila"}),
    )
}
