use std::io::ErrorKind;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use engine_kit::Head;
use serde_json::json;
use time::OffsetDateTime;

use crate::repositories::torrent_listings;
use crate::services::stream::transmission_resolve::{STREAM_PATH, started, stream_secret};
use crate::state::AppState;
use crate::torrents::playback::Playback;

/// Inside the 10 s Kobbler waits for an answer, so that it hears to ask again.
const GAP: Duration = Duration::from_secs(8);

pub fn routes() -> Router<AppState> {
    Router::new().route(&format!("{STREAM_PATH}/{{token}}"), get(stream))
}

fn failed(error: impl std::fmt::Display) -> Response {
    tracing::warn!(%error, "Transmission stream refused");
    StatusCode::BAD_GATEWAY.into_response()
}

/// The usenet engine's answer for the same thing, which Kobbler waits out.
fn not_yet() -> Response {
    let body = Json(json!({ "error": "timeout" }));
    (StatusCode::SERVICE_UNAVAILABLE, body).into_response()
}

/// The signed token is the login: players send no other.
async fn stream(
    State(state): State<AppState>,
    method: Method,
    Path(token): Path<String>,
    headers: HeaderMap,
) -> Result<Response, Response> {
    let secret = stream_secret(&state.pool).await.map_err(failed)?;
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let claims = torrent_proto::verify(secret.as_bytes(), &token, now)
        .map_err(|_| StatusCode::FORBIDDEN.into_response())?;
    let gone = || StatusCode::NOT_FOUND.into_response();
    let listing = torrent_listings::get(&state.pool, &claims.release_key)
        .await
        .map_err(failed)?
        .ok_or_else(gone)?;
    let (transmission, hash, torrent) = started(&state.pool, &state.http_client, &listing)
        .await
        .map_err(failed)?
        .ok_or_else(gone)?;
    let file = torrent.files.get(claims.output).cloned().ok_or_else(gone)?;
    let (reply, start, count) = match engine_kit::head(&headers, &file.name, file.len) {
        Head::Unsatisfiable(response) => return response.map_err(failed),
        Head::Serve {
            reply,
            start,
            count,
            ..
        } => (reply, start, count),
    };
    if method == Method::HEAD || count == 0 {
        return reply.body(Body::empty()).map_err(failed);
    }
    let mut playback = Playback::new(transmission, hash, torrent, file, (start, count), GAP);
    let first = playback.next().await.map_err(|error| match error.kind() {
        ErrorKind::TimedOut => not_yet(),
        _ => failed(error),
    })?;
    reply
        .body(Body::from_stream(playback.into_stream(first)))
        .map_err(failed)
}
