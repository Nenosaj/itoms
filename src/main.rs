mod health;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::{env, io, time::Duration};

fn dev_password() -> io::Result<String> {
    env::var("ITOMS_DEV_PASSWORD")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| io::Error::other("Set ITOMS_DEV_PASSWORD for local development"))
}

#[tokio::main]
async fn main() -> io::Result<()> {
    let options = PgConnectOptions::new()
        .host("127.0.0.1")
        .port(55432)
        .username("itoms_dev")
        .database("itoms_dev")
        .password(&dev_password()?);
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .acquire_timeout(Duration::from_secs(2))
        .connect_lazy_with(options);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:38180").await?;
    axum::serve(listener, health::router(pool)).await
}
