use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use reqwest::Url;

use crate::auth::require_auth;
use crate::indexers::cardigann_sites::SolverSettings;
use crate::repositories::RepositoryError;
use crate::state::AppState;

const TEST_PAGE: &str = "https://example.com/";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/admin/solver", get(show).put(update))
        .route("/api/v1/admin/solver/test", post(test))
}

fn failed(error: &RepositoryError) -> Response {
    tracing::warn!(%error, "Solver settings failed");
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

async fn show(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(code) = require_auth(&state, &headers).await {
        return code.into_response();
    }
    match SolverSettings::load(&state.pool).await {
        Ok(settings) => Json(settings).into_response(),
        Err(e) => failed(&e),
    }
}

async fn update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SolverSettings>,
) -> Response {
    if let Err(code) = require_auth(&state, &headers).await {
        return code.into_response();
    }
    let settings = SolverSettings {
        address: body
            .address
            .map(|address| address.trim().to_string())
            .filter(|address| !address.is_empty()),
    };
    let usable = |address: &str| {
        Url::parse(address)
            .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
    };
    if !settings.address.as_deref().is_none_or(usable) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "That needs to be an address such as http://byparr:8191" })),
        )
            .into_response();
    }
    match settings.save(&state.pool).await {
        Ok(()) => Json(settings).into_response(),
        Err(e) => failed(&e),
    }
}

async fn test(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(code) = require_auth(&state, &headers).await {
        return code.into_response();
    }
    let solver = match SolverSettings::load(&state.pool).await {
        Ok(settings) => settings.solver(),
        Err(e) => return failed(&e),
    };
    let page = Url::parse(TEST_PAGE).expect("static address");
    let (success, message) = match solver {
        None => (false, "No solver is set up".to_string()),
        Some(solver) => match solver.solve(&page).await {
            Ok(_) => (true, "It opened a page in its browser".to_string()),
            Err(reason) => (false, reason),
        },
    };
    Json(serde_json::json!({ "success": success, "message": message })).into_response()
}
