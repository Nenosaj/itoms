use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use serde::Serialize;
use sqlx::PgPool;
use std::time::Duration;

pub fn router(pool: PgPool) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/ready", get(ready))
        .with_state(pool)
}

#[derive(Serialize)]
struct Probe {
    status: &'static str,
}

async fn health() -> Json<Probe> {
    Json(Probe { status: "ok" })
}

async fn ready(State(pool): State<PgPool>) -> (StatusCode, Json<Probe>) {
    let query = sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(&pool);
    let result = tokio::time::timeout(Duration::from_secs(3), query).await;
    if matches!(result, Ok(Ok(1))) {
        (StatusCode::OK, Json(Probe { status: "ready" }))
    } else {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(Probe {
                status: "unavailable",
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

    #[tokio::test]
    async fn closed_pool_only_affects_readiness() {
        let pool = PgPoolOptions::new().connect_lazy_with(PgConnectOptions::new());
        pool.close().await;
        let (code, Json(body)) = ready(State(pool)).await;
        assert_eq!(code, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body.status, "unavailable");
        assert_eq!(health().await.status, "ok");
    }
}
