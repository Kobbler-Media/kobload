use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};

use crate::auth::require_auth;
use crate::repositories::Result;
use crate::services::stream::source_list::{self, Groups, ListedGroups};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/admin/stream-sources", get(list).put(update))
}

fn answer(listed: Result<ListedGroups>) -> Response {
    match listed {
        Ok(listed) => Json(listed).into_response(),
        Err(error) => {
            tracing::warn!(%error, "Failed to load or save the stream sources");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn list(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(code) = require_auth(&state, &headers).await {
        return code.into_response();
    }
    answer(source_list::load(&state.pool, state.indexers.as_ref()).await)
}

/// No groups and nothing off goes back to the default.
async fn update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(groups): Json<Groups>,
) -> Response {
    if let Err(code) = require_auth(&state, &headers).await {
        return code.into_response();
    }
    answer(source_list::save(&state.pool, state.indexers.as_ref(), groups).await)
}
