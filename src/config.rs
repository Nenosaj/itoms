use axum::http::Uri;
use sqlx::postgres::PgConnectOptions;
use std::{
    env, fs, io,
    net::{IpAddr, SocketAddr},
};

pub(crate) fn production() -> io::Result<bool> {
    match env::var("ITOMS_ENV").as_deref() {
        Ok("production") => Ok(true),
        Ok("development") | Err(env::VarError::NotPresent) => Ok(false),
        _ => Err(invalid("ITOMS_ENV")),
    }
}

fn invalid(key: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("Missing or invalid {key}"),
    )
}

fn setting(key: &str, default: Option<&str>) -> io::Result<String> {
    let value = match env::var(key) {
        Ok(value) => value,
        Err(env::VarError::NotPresent) => default.ok_or_else(|| invalid(key))?.into(),
        Err(_) => return Err(invalid(key)),
    };
    if value.is_empty() || value.trim() != value || value.chars().any(char::is_control) {
        return Err(invalid(key));
    }
    Ok(value)
}

fn secret(key: &str, from_file: bool) -> io::Result<String> {
    if from_file {
        let file_key = format!("{key}_FILE");
        let mut value =
            fs::read_to_string(setting(&file_key, None)?).map_err(|_| invalid(&file_key))?;
        if value.ends_with('\n') {
            value.pop();
            if value.ends_with('\r') {
                value.pop();
            }
        }
        if value.is_empty() || value.trim() != value || value.chars().any(char::is_control) {
            return Err(invalid(&file_key));
        }
        Ok(value)
    } else {
        setting(key, None)
    }
}

pub(crate) fn database(production: bool, owner: bool) -> io::Result<PgConnectOptions> {
    let password_key = match (production, owner) {
        (true, true) => "ITOMS_OWNER_PASSWORD",
        (false, true) => "ITOMS_DEV_PASSWORD",
        (_, false) => "ITOMS_RUNTIME_PASSWORD",
    };
    let password = secret(password_key, production)?;
    if production && password.len() < 24 {
        return Err(invalid(&format!("{password_key}_FILE")));
    }
    let host = setting("ITOMS_DB_HOST", (!production).then_some("127.0.0.1"))?;
    if !host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b))
    {
        return Err(invalid("ITOMS_DB_HOST"));
    }
    let port = setting(
        "ITOMS_DB_PORT",
        Some(if production { "5432" } else { "55432" }),
    )?
    .parse::<u16>()
    .ok()
    .filter(|port| *port != 0)
    .ok_or_else(|| invalid("ITOMS_DB_PORT"))?;
    let name = setting("ITOMS_DB_NAME", (!production).then_some("itoms_dev"))?;
    if name.len() > 63
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err(invalid("ITOMS_DB_NAME"));
    }
    let username = match (production, owner) {
        (true, true) => "itoms_owner",
        (false, true) => "itoms_dev",
        (_, false) => "itoms_runtime",
    };
    Ok(PgConnectOptions::new()
        .host(&host)
        .port(port)
        .database(&name)
        .username(username)
        .password(&password))
}

pub(crate) struct WebConfig {
    pub(crate) bind: SocketAddr,
    pub(crate) origin: String,
    pub(crate) secure: bool,
    pub(crate) authority: String,
    pub(crate) proxy: Option<IpAddr>,
    pub(crate) key: [u8; 32],
    pub(crate) log_info: bool,
}

impl WebConfig {
    pub(crate) fn read(production: bool) -> io::Result<Self> {
        let bind = setting("ITOMS_BIND", (!production).then_some("127.0.0.1:38180"))?
            .parse::<SocketAddr>()
            .map_err(|_| invalid("ITOMS_BIND"))?;
        if bind.port() == 0 || production == bind.ip().is_loopback() {
            return Err(invalid("ITOMS_BIND"));
        }
        let origin = setting(
            "ITOMS_AUTH_ORIGIN",
            (!production).then_some("http://127.0.0.1:5173"),
        )?;
        let (secure, authority) = canonical_origin(&origin, production)?;
        let proxy = if production {
            let address = setting("ITOMS_TRUSTED_PROXY_IP", None)?
                .parse::<IpAddr>()
                .map_err(|_| invalid("ITOMS_TRUSTED_PROXY_IP"))?
                .to_canonical();
            // Production terminates HTTPS at a separately addressed proxy.
            if address.is_loopback() || address.is_multicast() || address.is_unspecified() {
                return Err(invalid("ITOMS_TRUSTED_PROXY_IP"));
            }
            Some(address)
        } else {
            None
        };
        let mut key = [0; 32];
        let key_name = if production {
            "ITOMS_AUTH_KEY_FILE"
        } else {
            "ITOMS_AUTH_KEY"
        };
        hex::decode_to_slice(secret("ITOMS_AUTH_KEY", production)?, &mut key)
            .map_err(|_| invalid(key_name))?;
        if production && key.iter().all(|byte| *byte == key[0]) {
            return Err(invalid(key_name));
        }
        let log_info = match setting("ITOMS_LOG_LEVEL", Some("info"))?.as_str() {
            "info" => true,
            "warn" => false,
            _ => return Err(invalid("ITOMS_LOG_LEVEL")),
        };
        Ok(Self {
            bind,
            origin,
            secure,
            authority,
            proxy,
            key,
            log_info,
        })
    }
}

fn canonical_origin(origin: &str, production: bool) -> io::Result<(bool, String)> {
    let error = || invalid("ITOMS_AUTH_ORIGIN");
    let uri = origin.parse::<Uri>().map_err(|_| error())?;
    let scheme = uri.scheme_str().ok_or_else(error)?;
    let secure = scheme == "https";
    if !(secure || !production && origin == "http://127.0.0.1:5173") {
        return Err(error());
    }
    let authority = uri.authority().ok_or_else(error)?;
    let host = authority.host();
    // Browsers serialize default HTTPS ports away and lowercase DNS names.
    if origin != format!("{scheme}://{authority}")
        || authority.as_str().contains('@')
        || host.bytes().any(|byte| byte.is_ascii_uppercase())
        || host.ends_with('.')
        || (secure && matches!(authority.port_u16(), Some(0 | 443)))
        || (authority.as_str() != host && authority.port_u16().is_none())
        || authority
            .port()
            .is_some_and(|port| port.as_str().starts_with('0'))
        || (!host.starts_with('[') && !valid_dns_name(host))
    {
        return Err(error());
    }
    Ok((secure, authority.to_string()))
}

fn valid_dns_name(host: &str) -> bool {
    host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
}

#[cfg(test)]
mod tests {
    use super::canonical_origin;

    #[test]
    fn production_auth_origin_requires_exact_browser_https_origin() {
        assert!(canonical_origin("https://itoms.example.test", true).is_ok());
        assert!(canonical_origin("https://itoms.example.test:8443", true).is_ok());
        for value in [
            "http://127.0.0.1:5173",
            "https://itoms.example.test:443",
            "https://itoms.example.test:0443",
            "https://Itoms.example.test",
            "https://itoms.example.test/",
            "https://itoms.example.test?x=1",
            "https://itoms.example.test#fragment",
            "https://user@itoms.example.test",
            "https://itoms.example.test:99999",
        ] {
            assert!(canonical_origin(value, true).is_err(), "{value}");
        }
        assert!(canonical_origin("http://127.0.0.1:5173", false).is_ok());
    }
}
