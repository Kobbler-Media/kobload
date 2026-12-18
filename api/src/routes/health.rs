use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;

use crate::auth::require_auth;
use crate::health::{self, fix};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/health", get(report))
        .route("/api/v1/health/fix", post(apply_fix))
}

async fn report(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(health::report(&state).await).into_response()
}

#[derive(Deserialize)]
struct FixRequest {
    action: String,
}

async fn apply_fix(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<FixRequest>,
) -> Response {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match fix::apply(&state, &request.action).await {
        Ok(message) => Json(serde_json::json!({ "ok": true, "message": message })).into_response(),
        Err(e @ fix::FixError::Unknown(_)) => {
            (StatusCode::BAD_REQUEST, e.to_string()).into_response()
        }
        Err(e @ fix::FixError::NotFound) => (StatusCode::NOT_FOUND, e.to_string()).into_response(),
        Err(fix::FixError::Repository(e)) => {
            tracing::warn!(error = %e, "Health fix failed on the database");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
    }
}
