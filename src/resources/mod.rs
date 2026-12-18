mod activity;
mod hub;
mod knowledge;

use crate::auth::{self, Auth, Staff};
use axum::{
    Json, Router,
    http::{StatusCode, Uri},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Transaction};
use std::sync::Arc;

#[derive(Debug)]
enum Error {
    Auth(auth::Error),
    Invalid(&'static str),
    Missing,
    Stale,
    Internal,
}
type Result<T> = std::result::Result<T, Error>;

impl From<auth::Error> for Error {
    fn from(error: auth::Error) -> Self {
        Self::Auth(error)
    }
}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::Database(ref db) if db.is_foreign_key_violation() => Self::Missing,
            _ => Self::Internal,
        }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::Auth(error) => return error.into_response(),
            Self::Invalid(message) => (StatusCode::BAD_REQUEST, message),
            Self::Missing => (StatusCode::NOT_FOUND, "Record not found."),
            Self::Stale => (
                StatusCode::CONFLICT,
                "This record changed. Reload it before saving.",
            ),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "The request could not be completed.",
            ),
        };
        (status, Json(json!({"error":message}))).into_response()
    }
}

pub(crate) fn routes() -> Router<Arc<Auth>> {
    knowledge::routes()
        .merge(hub::routes())
        .merge(activity::routes())
}

async fn write(pool: &PgPool, staff: &Staff) -> Result<Transaction<'static, Postgres>> {
    let mut tx = pool.begin().await?;
    staff.recheck(&mut tx).await?;
    Ok(tx)
}

fn field(value: &str, max: usize, required: bool) -> bool {
    !value.contains('\0') && value.chars().count() <= max && (!required || !value.trim().is_empty())
}

fn search(value: &str) -> Result<&str> {
    if !field(value, 160, false) {
        return Err(Error::Invalid("Search is limited to 160 characters."));
    }
    Ok(value.trim())
}

fn page(value: Option<i64>) -> Result<i64> {
    let value = value.unwrap_or(1);
    if !(1..=400).contains(&value) {
        return Err(Error::Invalid(
            "Page must be between 1 and 400. Refine the filters for older results.",
        ));
    }
    Ok((value - 1) * 25)
}

fn valid_url(value: &str) -> bool {
    if value.len() > 2048
        || value
            .bytes()
            .any(|b| b.is_ascii_control() || b == b' ' || b == b'\\')
    {
        return false;
    }
    if value.as_bytes().iter().enumerate().any(|(index, &byte)| {
        byte == b'%'
            && !value
                .as_bytes()
                .get(index + 1..index + 3)
                .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit))
    }) {
        return false;
    }
    // http::Uri omits a fragment from the parsed URI. Validate and store the original URL.
    let Some(prefix) = value.get(..value.find("://").unwrap_or(0)) else {
        return false;
    };
    if !prefix.eq_ignore_ascii_case("http") && !prefix.eq_ignore_ascii_case("https") {
        return false;
    }
    let Some((_, tail)) = value.split_once("://") else {
        return false;
    };
    let without_fragment = tail.split('#').next().unwrap_or_default();
    let Ok(uri) = format!("http://{without_fragment}").parse::<Uri>() else {
        return false;
    };
    let Some(authority) = uri.authority() else {
        return false;
    };
    if authority.as_str().contains(['@', '%']) {
        return false;
    }
    let host = authority.host();
    if authority.as_str() != host
        && authority
            .port()
            .and_then(|port| port.as_str().parse::<u16>().ok())
            .is_none()
    {
        return false;
    }
    if let Some(ip) = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
    {
        return ip.parse::<std::net::Ipv6Addr>().is_ok();
    }
    let hostname = host.strip_suffix('.').unwrap_or(host);
    // Browsers interpret hosts ending in a number as IPv4, including legacy
    // short, hexadecimal and octal forms. Accept only canonical dotted IPv4.
    let last = hostname.rsplit('.').next().unwrap_or_default();
    let lower = last.to_ascii_lowercase();
    if last.bytes().all(|b| b.is_ascii_digit())
        || lower
            .strip_prefix("0x")
            .is_some_and(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return hostname
            .parse::<std::net::Ipv4Addr>()
            .is_ok_and(|ip| ip.to_string() == host);
    }
    hostname.len() <= 253
        && hostname.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

#[derive(Clone, Copy)]
enum AuditRecord {
    Knowledge,
    Application,
}

async fn audit(
    tx: &mut Transaction<'_, Postgres>,
    source: AuditRecord,
    id: i64,
    actor: i64,
    event: &str,
    details: Value,
) -> Result<()> {
    let (knowledge, application) = match source {
        AuditRecord::Knowledge => (Some(id), None),
        AuditRecord::Application => (None, Some(id)),
    };
    sqlx::query("INSERT INTO auth_audit(actor_id,event,knowledge_id,application_id,change_details) VALUES ($1,$2,$3,$4,$5)")
        .bind(actor).bind(event).bind(knowledge).bind(application).bind(details).execute(&mut **tx).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn internal_http_urls_and_only_safe_authorities_are_accepted() {
        for value in [
            "http://intranet",
            "http://10.0.9.1:8080/docs#intake",
            "https://it.example.test./?a=1&b=2",
            "https://[fd00::1]:443/",
            "HTTP://lab",
        ] {
            assert!(valid_url(value), "{value}");
        }
        for value in [
            "javascript:alert(1)",
            "//intranet",
            "https:///intranet",
            "https://",
            "https://user:pass@intranet",
            "https://intranet:65536",
            "http://intranet:",
            "http://intranet\\@other",
            "http://%69ntranet",
            "http://2130706433",
            "http://127.1",
            "http://0177.0.0.1",
            "http://0x7f000001",
            "http://intranet.123",
            "http://intranet/%xx",
            "https://intranet/#foo\nbar",
            "file:///test",
        ] {
            assert!(!valid_url(value), "{value}");
        }
    }
}
