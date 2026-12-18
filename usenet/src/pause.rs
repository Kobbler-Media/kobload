use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use usenet_proto::JobStatus;

use crate::error::ApiError;
use crate::jobs::wire;
use crate::state::AppState;

pub async fn pause_all(State(state): State<AppState>) -> StatusCode {
    state.engine.pause_jobs().await;
    tracing::info!("all jobs paused");
    StatusCode::NO_CONTENT
}

pub async fn resume_all(State(state): State<AppState>) -> StatusCode {
    state.engine.resume_jobs().await;
    tracing::info!("all jobs resumed");
    StatusCode::NO_CONTENT
}

pub async fn pause(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<JobStatus>, ApiError> {
    let status = state.engine.pause_job(&id).await?;
    tracing::info!(job = id, state = ?status.state, "job paused");
    Ok(Json(wire(&state, status)))
}

pub async fn resume(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<JobStatus>, ApiError> {
    let status = state.engine.resume_job(&id).await?;
    tracing::info!(job = id, state = ?status.state, "job resumed");
    Ok(Json(wire(&state, status)))
}
