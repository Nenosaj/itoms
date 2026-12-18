use axum::{
    Json, Router,
    extract::{ConnectInfo, Path, Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use std::{
    io,
    net::{IpAddr, SocketAddr},
    path::Path as FilePath,
    time::Duration,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const WEB_ROOT: &str = "/opt/itoms/web";
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'";

pub(crate) async fn router(app: Router, proxy: IpAddr, authority: String) -> io::Result<Router> {
    if !tokio::fs::metadata(FilePath::new(WEB_ROOT).join("index.html"))
        .await
        .is_ok_and(|metadata| metadata.is_file())
    {
        return Err(io::Error::other("Production frontend bundle is missing"));
    }
    Ok(app
        .route("/", get(index))
        .route("/index.html", get(index))
        .route("/favicon.ico", get(favicon))
        .route("/assets/{file}", get(asset))
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(middleware::from_fn_with_state(
            (proxy, authority),
            proxy_boundary,
        )))
}

async fn not_found() -> Response {
    error(StatusCode::NOT_FOUND, "Resource not found")
}

async fn method_not_allowed() -> Response {
    error(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed")
}

fn error(status: StatusCode, message: &'static str) -> Response {
    (status, Json(serde_json::json!({"error": message}))).into_response()
}

async fn proxy_boundary(
    State((proxy, authority)): State<(IpAddr, String)>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: Request,
    next: Next,
) -> Response {
    let internal_probe = peer.ip().to_canonical().is_loopback()
        && req.method() == Method::GET
        && matches!(req.uri().path(), "/api/health" | "/api/ready");
    let forwarded = peer.ip().to_canonical() == proxy
        && single_header(req.headers(), header::HOST, &authority)
        && single_header(
            req.headers(),
            HeaderName::from_static("x-forwarded-proto"),
            "https",
        );
    let mut response = if internal_probe || forwarded {
        next.run(req).await
    } else {
        error(
            StatusCode::FORBIDDEN,
            "HTTPS through the configured proxy is required",
        )
    };
    let headers = response.headers_mut();
    for (name, value) in [
        ("content-security-policy", CSP),
        ("referrer-policy", "no-referrer"),
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
    ] {
        headers.insert(
            HeaderName::from_static(name),
            HeaderValue::from_static(value),
        );
    }
    if forwarded {
        headers.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000"),
        );
    }
    if !headers.contains_key(header::CACHE_CONTROL) {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

fn single_header(headers: &HeaderMap, name: HeaderName, expected: &str) -> bool {
    let mut values = headers.get_all(name).iter();
    values
        .next()
        .is_some_and(|value| value.as_bytes() == expected.as_bytes())
        && values.next().is_none()
}

async fn index() -> Response {
    file("index.html", "text/html; charset=utf-8", "no-cache").await
}

async fn favicon() -> Response {
    file("favicon.ico", "image/x-icon", "no-cache").await
}

async fn asset(Path(name): Path<String>) -> Response {
    // Vite emits flat, fingerprinted asset names. Reject decoded path separators.
    if !name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
    {
        return not_found().await;
    }
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return not_found().await;
    };
    if stem.len() <= 9 || stem.as_bytes()[stem.len() - 9] != b'-' {
        return not_found().await;
    }
    let content_type = match extension {
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "woff2" => "font/woff2",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        _ => return not_found().await,
    };
    file(
        &format!("assets/{name}"),
        content_type,
        "public, max-age=31536000, immutable",
    )
    .await
}

async fn file(path: &str, content_type: &'static str, cache: &'static str) -> Response {
    match tokio::fs::read(FilePath::new(WEB_ROOT).join(path)).await {
        Ok(contents) => (
            [
                (header::CONTENT_TYPE, content_type),
                (header::CACHE_CONTROL, cache),
            ],
            contents,
        )
            .into_response(),
        Err(err) if err.kind() == io::ErrorKind::NotFound => not_found().await,
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Static asset unavailable",
        ),
    }
}

pub(crate) async fn probe(port: u16) -> io::Result<()> {
    tokio::time::timeout(Duration::from_secs(4), async {
        let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port)).await?;
        socket
            .write_all(b"GET /api/ready HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await?;
        let mut status = [0; 12];
        socket.read_exact(&mut status).await?;
        if &status != b"HTTP/1.1 200" {
            return Err(io::Error::other("ITOMS is not ready"));
        }
        Ok(())
    })
    .await
    .map_err(|_| io::Error::other("ITOMS readiness probe timed out"))?
}

pub(crate) async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate()).expect("install SIGTERM handler");
        tokio::select! {
            _ = terminate.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}
