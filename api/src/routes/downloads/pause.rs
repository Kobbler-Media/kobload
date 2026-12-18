use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::auth::require_auth;
use crate::repositories::download_pause::{self as repo, GlobalPause};
use crate::services::pause;
use crate::state::AppState;

#[derive(Debug, Default, Deserialize)]
pub struct PauseRequest {
    #[serde(default, with = "time::serde::rfc3339::option")]
    until: Option<OffsetDateTime>,
}

fn db_error(e: impl std::fmt::Display) -> Response {
    tracing::warn!(error = %e, "Pause update failed");
    (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
}

pub async fn get_pause(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(pause::view(&state.pool).await).into_response()
}

pub async fn pause_all(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Option<Json<PauseRequest>>,
) -> Response {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let request = body.map(|Json(b)| b).unwrap_or_default();
    if request
        .until
        .is_some_and(|u| u <= OffsetDateTime::now_utc())
    {
        return (StatusCode::BAD_REQUEST, "until must be in the future").into_response();
    }
    let global = GlobalPause {
        until: request.until,
    };
    if let Err(e) = repo::set_global(&state.pool, &global).await {
        return db_error(e);
    }
    pause::apply(&state).await;
    Json(pause::view(&state.pool).await).into_response()
}

pub async fn resume_all(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if let Err(e) = repo::clear_global(&state.pool).await {
        return db_error(e);
    }
    pause::apply(&state).await;
    Json(pause::view(&state.pool).await).into_response()
}

pub async fn pause_download(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Response {
    set_download(state, headers, id, true).await
}

pub async fn resume_download(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Response {
    set_download(state, headers, id, false).await
}

async fn set_download(state: AppState, headers: HeaderMap, id: Uuid, paused: bool) -> Response {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match repo::status_of(&state.pool, id).await {
        Ok(None) => return (StatusCode::NOT_FOUND, "download not found").into_response(),
        Ok(Some(status)) if !repo::ACTIVE.contains(&status.as_str()) => {
            return (
                StatusCode::CONFLICT,
                "this download isn't running or waiting",
            )
                .into_response();
        }
        Ok(Some(_)) => {}
        Err(e) => return db_error(e),
    }
    // Resuming one download during a global pause keeps it going until that pause ends.
    let choice = match (paused, pause::holds_new(&state.pool).await) {
        (true, _) => Some("paused"),
        (false, true) => Some("running"),
        (false, false) => None,
    };
    if let Err(e) = repo::set_choice(&state.pool, id, choice).await {
        return db_error(e);
    }
    pause::apply_one(&state, id).await;
    Json(serde_json::json!({ "id": id, "paused": paused })).into_response()
}
