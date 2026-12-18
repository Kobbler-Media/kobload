use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use tracing::warn;

use crate::auth::require_auth;
use crate::connect::sab_import::{self, ImportError, ImportRequest};
use crate::connect::{self, CheckError, CheckRequest};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/connect/check", post(check))
        .route("/api/v1/connect/import/sabnzbd", post(import_sabnzbd))
}

async fn check(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CheckRequest>,
) -> Response {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match connect::check(&state, &request).await {
        Ok(result) => Json(result).into_response(),
        Err(CheckError::NotFound) => (StatusCode::NOT_FOUND, "not found").into_response(),
        Err(CheckError::Repository(e)) => {
            warn!(error = %e, "Connection check failed on the database");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

async fn import_sabnzbd(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ImportRequest>,
) -> Response {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match sab_import::import(&state, request).await {
        Ok(result) => Json(result).into_response(),
        Err(ImportError::NotSab) => {
            (StatusCode::NOT_FOUND, ImportError::NotSab.to_string()).into_response()
        }
        Err(e @ ImportError::Unreachable(_)) => {
            (StatusCode::BAD_GATEWAY, e.to_string()).into_response()
        }
        Err(ImportError::Repository(e)) => {
            warn!(error = %e, "SABnzbd import failed on the database");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
    }
}
