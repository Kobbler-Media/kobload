use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use serde::Deserialize;
use torrent_proto::{
    AddRequest, EngineStatus, ReleaseRequest, ScrapeRequest, ScrapeResponse, TorrentStatus,
};

use crate::error::Error;
use crate::state::AppState;

pub async fn add(
    State(state): State<AppState>,
    Json(request): Json<AddRequest>,
) -> Result<Json<TorrentStatus>, Error> {
    let known = state.engine.library.get(&request.info_hash).is_ok();
    if !known && request.torrent_base64.is_none() {
        state.engine.connected().await?;
    }
    Ok(Json(state.engine.library.add(&request).await?.status()))
}

pub async fn scrape(
    State(state): State<AppState>,
    Json(request): Json<ScrapeRequest>,
) -> Json<ScrapeResponse> {
    Json(state.engine.library.scrape(&request).await)
}

pub async fn list(State(state): State<AppState>) -> Json<Vec<TorrentStatus>> {
    Json(state.engine.library.list())
}

pub async fn get(
    State(state): State<AppState>,
    Path(hash): Path<String>,
) -> Result<Json<TorrentStatus>, Error> {
    Ok(Json(state.engine.library.get(&hash)?.status()))
}

#[derive(Deserialize)]
pub struct Removal {
    #[serde(default)]
    delete_files: bool,
}

pub async fn remove(
    State(state): State<AppState>,
    Path(hash): Path<String>,
    Query(removal): Query<Removal>,
) -> Result<StatusCode, Error> {
    let engine = Arc::clone(&state.engine);
    tokio::task::spawn_blocking(move || engine.library.remove(&hash, removal.delete_files))
        .await
        .map_err(std::io::Error::other)??;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn release(
    State(state): State<AppState>,
    Path(hash): Path<String>,
    Json(request): Json<ReleaseRequest>,
) -> Result<StatusCode, Error> {
    state.engine.library.release(&hash, request.watched)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn pause(
    State(state): State<AppState>,
    Path(hash): Path<String>,
) -> Result<Json<TorrentStatus>, Error> {
    Ok(Json(state.engine.library.set_paused(&hash, true)?.status()))
}

pub async fn resume(
    State(state): State<AppState>,
    Path(hash): Path<String>,
) -> Result<Json<TorrentStatus>, Error> {
    Ok(Json(
        state.engine.library.set_paused(&hash, false)?.status(),
    ))
}

pub async fn warm(
    State(state): State<AppState>,
    Path((hash, file)): Path<(String, usize)>,
) -> Result<StatusCode, Error> {
    let entry = state.engine.library.get(&hash)?;
    if !entry.has_file(file) {
        return Err(Error::UnknownFile);
    }
    entry.warm(file);
    Ok(StatusCode::NO_CONTENT)
}

pub async fn status(State(state): State<AppState>) -> Json<EngineStatus> {
    Json(state.engine.status())
}

pub async fn refresh(State(state): State<AppState>) -> StatusCode {
    state.refresh.notify_one();
    StatusCode::NO_CONTENT
}

pub async fn public_ip(State(state): State<AppState>) -> Result<Json<serde_json::Value>, Error> {
    let seen = state
        .engine
        .public_ip()
        .await
        .map_err(|e| Error::VpnDown(e.to_string()))?;
    Ok(Json(serde_json::json!({ "ip": seen.ip })))
}

pub async fn healthz(State(state): State<AppState>) -> (StatusCode, String) {
    let vpn = state.engine.vpn();
    if vpn.connected {
        return (StatusCode::OK, "ok".to_owned());
    }
    let reason = vpn.reason.unwrap_or_default();
    (StatusCode::SERVICE_UNAVAILABLE, format!("vpn: {reason}"))
}
