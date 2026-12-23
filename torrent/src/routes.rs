use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse as _, Response};
use axum::routing::{get, post};
use engine_kit::bearer;
use torrent_proto::keys_match;

use crate::state::AppState;
use crate::{jobs, proxy, stream};

// The metadata of a large pack runs to a few MB, and base64 adds a third.
const TORRENT_LIMIT: usize = 16 << 20;

async fn require_control_key(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    if bearer(&request).is_some_and(|key| keys_match(key, &state.control_key)) {
        next.run(request).await
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}

pub fn router(state: AppState) -> Router {
    let control = Router::new()
        .route(
            "/v1/torrents",
            get(jobs::list).merge(post(jobs::add).layer(DefaultBodyLimit::max(TORRENT_LIMIT))),
        )
        .route("/v1/torrents/{hash}", get(jobs::get).delete(jobs::remove))
        .route("/v1/torrents/{hash}/release", post(jobs::release))
        .route("/v1/torrents/{hash}/pause", post(jobs::pause))
        .route("/v1/torrents/{hash}/resume", post(jobs::resume))
        .route("/v1/torrents/{hash}/files/{file}/warm", post(jobs::warm))
        .route("/v1/scrape", post(jobs::scrape))
        .route("/v1/config/refresh", post(jobs::refresh))
        .route("/v1/status", get(jobs::status))
        .route("/v1/vpn/ip", get(jobs::public_ip))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_control_key,
        ));
    Router::new()
        .route("/stream/{token}", get(stream::stream).head(stream::stream))
        .route("/healthz", get(jobs::healthz))
        .merge(control)
        .fallback(async || StatusCode::NOT_FOUND)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            proxy::intercept,
        ))
        .with_state(state)
}
