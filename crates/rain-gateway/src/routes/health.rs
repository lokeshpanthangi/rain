//! `GET /healthz`: is the process up and can it reach its database?

use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use serde::Serialize;

use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/healthz", get(health))
}

#[derive(Debug, Serialize)]
pub struct Health {
    status: &'static str,
    version: &'static str,
    database: &'static str,
}

async fn health(State(state): State<AppState>) -> (StatusCode, Json<Health>) {
    let db_ok = match rain_store::ping(&state.db).await {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(%error, "health check could not reach the database");
            false
        }
    };
    let status = if db_ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    let body = Health {
        status: if db_ok { "ok" } else { "degraded" },
        version: state.version,
        database: if db_ok { "ok" } else { "unreachable" },
    };
    (status, Json(body))
}
