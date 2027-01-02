//! A CRM/ERP builder. See `docs/` for the design.

mod access;
#[cfg(test)]
mod api_tests;
mod app;
mod auth;
mod catalog;
mod cli;
mod commands;
mod config;
mod db;
mod discovery;
mod error;
mod events;
mod fields;
mod files;
mod i18n;
mod jobs;
mod live;
mod locks;
mod metrics;
mod packages;
mod process;
mod ratelimit;
mod routes;
mod rules;
#[cfg(test)]
mod testkit;
mod views;
mod wiki;

pub use app::AppState;

/// Cache-buster for CSS/JS: CI sets ASSET_VERSION to the commit sha at build time.
pub const ASSET_VERSION: &str = match option_env!("ASSET_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tower_http=info".into()),
        )
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        return cli::run(&args).await;
    }
    let started = std::time::Instant::now();
    let config = config::Config::from_env()?;
    let registry = packages::load(&config.packages_dir).map_err(|e| anyhow::anyhow!("{e}"))?;
    let registry = std::sync::Arc::new(registry);
    let db = db::Db::open(&config.database_path)?;
    let reg = registry.clone();
    db.write(move |tx| db::schema_sync::sync(tx, &reg)).await?;
    tracing::info!(
        "{} packages, {} schemas ready in {} ms",
        registry.packages.len(),
        registry.schemas.len(),
        started.elapsed().as_millis()
    );
    commands::convert::convert_left(&db, &registry).await?;
    let bind = config.bind.clone();
    let state = AppState::new(config, db, registry)?;
    // Uploads never attached, left from before a restart (docs/034).
    let env = state.env();
    let stale = state
        .db
        .write(move |tx| commands::files::take_stale(tx, &env).map_err(anyhow::Error::from))
        .await?;
    files::remove_all(&stale);
    let app = app::router(state);

    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!("listening on http://{bind}");
    // The peer's address, for the limits on signing in (docs/051).
    let app = app.into_make_service_with_connect_info::<std::net::SocketAddr>();
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

/// Ctrl+C locally, SIGTERM from `docker stop`.
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = term => {},
    }
}
