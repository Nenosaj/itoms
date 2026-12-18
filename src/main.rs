mod auth;
mod calendar;
mod health;
mod maintenance;
mod operations;
mod projects;
mod reports;
mod resources;
mod service;
mod tasks;
mod tickets;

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
    let args: Vec<_> = env::args().skip(1).collect();
    let (username, password) = match args.as_slice() {
        [] => (
            "itoms_runtime",
            env::var("ITOMS_RUNTIME_PASSWORD")
                .ok()
                .filter(|value| !value.trim().is_empty())
                .ok_or_else(|| io::Error::other("Set ITOMS_RUNTIME_PASSWORD"))?,
        ),
        [command] if command == "migrate" => ("itoms_dev", dev_password()?),
        [command, _] if command == "bootstrap-admin" => ("itoms_dev", dev_password()?),
        _ => {
            return Err(io::Error::other(
                "Expected migrate, bootstrap-admin <username>, or no arguments",
            ));
        }
    };
    let options = PgConnectOptions::new()
        .host("127.0.0.1")
        .port(55432)
        .username(username)
        .database("itoms_dev")
        .password(&password);
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .acquire_timeout(Duration::from_secs(2))
        .connect_lazy_with(options);
    match args.as_slice() {
        [command] if command == "migrate" => {
            let migrator = sqlx::migrate::Migrator::new(std::path::Path::new("migrations"))
                .await
                .map_err(io::Error::other)?;
            return migrator.run(&pool).await.map_err(io::Error::other);
        }
        [command, name] if command == "bootstrap-admin" => {
            let password = rpassword::prompt_password("Initial administrator password: ")?;
            if password != rpassword::prompt_password("Confirm password: ")? {
                return Err(io::Error::other("Passwords did not match"));
            }
            return auth::bootstrap(&pool, name, password)
                .await
                .map_err(|error| {
                    io::Error::other(format!("Administrator provisioning failed: {error:?}"))
                });
        }
        [] => {}
        _ => {
            return Err(io::Error::other(
                "Expected migrate, bootstrap-admin <username>, or no arguments",
            ));
        }
    }
    let authentication = auth::router(pool.clone()).await.map_err(|_| {
        io::Error::other("Check ITOMS_AUTH_ORIGIN and the 32-byte hex ITOMS_AUTH_KEY")
    })?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:38180").await?;
    tokio::spawn(maintenance::run(pool.clone()));
    axum::serve(listener, health::router(pool).merge(authentication)).await
}
