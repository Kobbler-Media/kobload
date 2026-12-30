use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};

use crate::auth::require_auth;
use crate::repositories::Result;
use crate::services::index_settings::IndexSettings;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route(
        "/api/v1/admin/debrid/hash-index/settings",
        get(show).put(update),
    )
}

fn answer(settings: Result<IndexSettings>) -> Response {
    match settings {
        Ok(settings) => Json(settings).into_response(),
        Err(error) => {
            tracing::warn!(%error, "Hash index settings failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn show(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(code) = require_auth(&state, &headers).await {
        return code.into_response();
    }
    answer(IndexSettings::load(&state.pool).await)
}

async fn update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(settings): Json<IndexSettings>,
) -> Response {
    if let Err(code) = require_auth(&state, &headers).await {
        return code.into_response();
    }
    answer(settings.save(&state.pool).await.map(|()| settings))
}
