use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};

use crate::auth::require_auth;
use crate::state::AppState;
use crate::torrents::{self, StreamWith, TorrentSettings};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/admin/torrents/settings", get(settings).put(update))
        .route("/api/v1/torrent/engine-config", get(engine_config))
}

/// The one place the VPN's private key leaves kobload, so it takes the engine's own key and
/// nothing else: an admin session or API key is refused.
async fn engine_config(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(engine) = state.debrid_providers.torrent_engine() else {
        return (
            StatusCode::NOT_FOUND,
            "the torrent engine is not configured",
        )
            .into_response();
    };
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or_default()
        .trim();
    if !engine.accepts_control_key(token) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match torrents::engine_config(&state.pool).await {
        Ok(config) => Json(config).into_response(),
        Err(error) => {
            tracing::warn!(%error, "Failed to load the torrent engine's config");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn settings(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(code) = require_auth(&state, &headers).await {
        return code.into_response();
    }
    match TorrentSettings::load(&state.pool).await {
        Ok(settings) => Json(settings).into_response(),
        Err(error) => {
            tracing::warn!(%error, "Failed to load torrent settings");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(settings): Json<TorrentSettings>,
) -> Response {
    if let Err(code) = require_auth(&state, &headers).await {
        return code.into_response();
    }
    if let Some(refusal) = settings.refusal() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": refusal })),
        )
            .into_response();
    }
    if let Err(error) = settings.save(&state.pool).await {
        tracing::warn!(%error, "Failed to save torrent settings");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if settings.stream_with != StreamWith::Engine
        && let Err(error) = crate::startup::ensure_torrent_provider(&state.pool).await
    {
        tracing::warn!(%error, "Failed to list torrents as a stream provider");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if let Some(engine) = state.debrid_providers.torrent_engine() {
        engine.refresh_config().await;
    }
    Json(settings).into_response()
}
