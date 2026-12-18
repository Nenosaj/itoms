use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use serde::Serialize;
use sqlx::PgPool;
use std::time::Duration;

pub fn router(pool: PgPool, production: bool) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/ready", get(ready))
        .with_state((pool, production))
}

#[derive(Serialize)]
struct Probe {
    status: &'static str,
}

async fn health() -> Json<Probe> {
    Json(Probe { status: "ok" })
}

async fn ready(State((pool, production)): State<(PgPool, bool)>) -> (StatusCode, Json<Probe>) {
    if database_ready(&pool, production).await {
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

pub(crate) async fn database_ready(pool: &PgPool, production: bool) -> bool {
    let statement = if production {
        "SELECT (count(*) = 12 AND count(*) FILTER (
            WHERE version BETWEEN 1 AND 12 AND success
        ) = 12)::int FROM _sqlx_migrations"
    } else {
        "SELECT 1"
    };
    let query = sqlx::query_scalar::<_, i32>(statement).fetch_one(pool);
    matches!(
        tokio::time::timeout(Duration::from_secs(3), query).await,
        Ok(Ok(1))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

    #[tokio::test]
    async fn closed_pool_only_affects_readiness() {
        let pool = PgPoolOptions::new().connect_lazy_with(PgConnectOptions::new());
        pool.close().await;
        let (code, Json(body)) = ready(State((pool, false))).await;
        assert_eq!(code, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body.status, "unavailable");
        assert_eq!(health().await.status, "ok");
    }
}
