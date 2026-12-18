mod auth;
mod calendar;
mod config;
mod health;
mod maintenance;
mod operations;
mod production;
mod projects;
mod reports;
mod resources;
mod service;
mod tasks;
mod tickets;

use sqlx::postgres::PgPoolOptions;
use std::{env, io, time::Duration};

#[tokio::main]
async fn main() -> io::Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let production = config::production()?;
    let owner = match args.as_slice() {
        [] => false,
        [command] if command == "migrate" => true,
        [command, _] if command == "bootstrap-admin" => true,
        [command, port] if command == "probe" => {
            let port = port
                .parse()
                .map_err(|_| io::Error::other("Invalid probe port"))?;
            return production::probe(port).await;
        }
        _ => {
            return Err(io::Error::other(
                "Expected migrate, bootstrap-admin <username>, probe <port>, or no arguments",
            ));
        }
    };
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .acquire_timeout(Duration::from_secs(2))
        .connect_lazy_with(config::database(production, owner)?);
    match args.as_slice() {
        [command] if command == "migrate" => {
            let migrator = sqlx::migrate::Migrator::new(std::path::Path::new("migrations"))
                .await
                .map_err(|_| io::Error::other("Migration files could not be read"))?;
            return migrator.run(&pool).await.map_err(|_| {
                io::Error::other(
                    "Database migration failed. Check the authorized database diagnostics.",
                )
            });
        }
        [command, name] if command == "bootstrap-admin" => {
            let password = rpassword::prompt_password("Initial administrator password: ")?;
            if password != rpassword::prompt_password("Confirm password: ")? {
                return Err(io::Error::other("Passwords did not match"));
            }
            return auth::bootstrap(&pool, name, password)
                .await
                .map_err(|_| io::Error::other("Administrator provisioning failed"));
        }
        [] => {}
        _ => {
            return Err(io::Error::other(
                "Expected migrate, bootstrap-admin <username>, or no arguments",
            ));
        }
    }
    let web = config::WebConfig::read(production)?;
    if production && !health::database_ready(&pool, true).await {
        return Err(io::Error::other("Production database schema is not ready"));
    }
    let authentication = auth::router(pool.clone(), &web)
        .await
        .map_err(|_| io::Error::other("Authentication could not initialize"))?;
    let mut app = health::router(pool.clone(), production).merge(authentication);
    if let Some(proxy) = web.proxy {
        app = production::router(app, proxy, web.authority).await?;
    }
    let listener = tokio::net::TcpListener::bind(web.bind).await?;
    let scheduler = tokio::spawn(maintenance::run(pool.clone()));
    if web.log_info {
        eprintln!("ITOMS HTTP server started");
    }
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        production::shutdown_signal().await;
        scheduler.abort();
        if web.log_info {
            eprintln!("ITOMS shutting down");
        }
    })
    .await
}
