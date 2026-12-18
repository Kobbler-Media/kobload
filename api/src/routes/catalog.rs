use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::auth::require_auth;
use crate::catalog::{self, Entry, Kind};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/catalog", get(list))
}

#[derive(Deserialize)]
struct CatalogQuery {
    kind: Option<String>,
}

#[derive(Serialize)]
struct CatalogResponse {
    items: Vec<Entry>,
}

async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CatalogQuery>,
) -> Response {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let items = match query.kind.as_deref() {
        None => catalog::all(&state.definitions),
        Some(raw) => match Kind::parse(raw) {
            Some(kind) => catalog::entries(kind, &state.definitions),
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    format!("Unknown catalogue kind {raw}"),
                )
                    .into_response();
            }
        },
    };
    Json(CatalogResponse { items }).into_response()
}
