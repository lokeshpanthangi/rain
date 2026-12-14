//! `rain-server`: loads config, opens and migrates the database, and serves
//! the web app until Ctrl-C or SIGTERM.
//!
//! Later milestones start the scheduler and channel workers here too, so the
//! whole assistant stays one process.

use anyhow::Context;
use rain_config::Config;
use std::net::SocketAddr;

use rain_gateway::{AppState, AuthSettings};
use rain_store::StoreOptions;
use tracing_subscriber::{EnvFilter, fmt, prelude::*};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // A local .env is optional; real deployments set the environment directly.
    let _ = dotenvy::dotenv();

    let config = Config::load().context("loading configuration")?;
    init_tracing(&config);

    let db = rain_store::connect(&StoreOptions {
        url: config.database.url.clone(),
        max_connections: config.database.max_connections,
    })
    .await
    .context("opening the database")?;
    rain_store::migrate(&db)
        .await
        .context("running migrations")?;

    let swept = rain_store::auth::delete_idle_sessions(&db)
        .await
        .context("removing idle sessions")?;
    if swept > 0 {
        tracing::info!(sessions = swept, "removed idle sign-in sessions");
    }

    let state = AppState::with_settings(
        db.clone(),
        AuthSettings {
            secure_cookies: config.server.secure_cookies,
            trust_forwarded_for: config.server.trust_forwarded_for,
        },
    );
    let addr = config.server.addr();
    if rain_store::users::count_users(&db)
        .await
        .context("counting users")?
        == 0
    {
        // Only someone who can read this log can claim the new server.
        tracing::warn!(
            "no owner account yet: open http://{addr}/setup and enter the setup code {}",
            state.auth.setup_code()
        );
    }
    let app = rain_gateway::router(state);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("binding {addr}"))?;
    tracing::info!(%addr, version = env!("CARGO_PKG_VERSION"), "rAIn is listening");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .context("serving HTTP")?;

    db.close().await;
    tracing::info!("rAIn stopped");
    Ok(())
}

fn init_tracing(config: &Config) {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(&config.log.filter));
    let registry = tracing_subscriber::registry().with(filter);
    if config.log.json {
        registry.with(fmt::layer().json()).init();
    } else {
        registry.with(fmt::layer()).init();
    }
}

/// Resolves on Ctrl-C, or SIGTERM on Unix (what systemd sends).
async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "could not listen for Ctrl-C");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "could not listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received, finishing open requests");
}
