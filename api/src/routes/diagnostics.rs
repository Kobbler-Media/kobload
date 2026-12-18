use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::auth::require_auth;
use crate::diagnostics;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/diagnostics/bundle", get(bundle))
}

async fn bundle(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match diagnostics::bundle(&state).await {
        Ok(bytes) => {
            let name = format!(
                "kobload-report-{}.zip",
                time::OffsetDateTime::now_utc().unix_timestamp()
            );
            (
                [
                    (header::CONTENT_TYPE, "application/zip".to_string()),
                    (
                        header::CONTENT_DISPOSITION,
                        format!("attachment; filename=\"{name}\""),
                    ),
                ],
                bytes,
            )
                .into_response()
        }
        Err(e) => {
            tracing::warn!(error = %e, "Could not build the diagnostics bundle");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not build the report",
            )
                .into_response()
        }
    }
}
