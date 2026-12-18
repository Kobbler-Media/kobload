//! Home in one request, and kept live over SSE.

use std::convert::Infallible;
use std::time::Duration;

use axum::{
    Json, Router,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{
        IntoResponse,
        sse::{Event, KeepAlive, Sse},
    },
    routing::get,
};
use serde::Deserialize;
use tokio::sync::broadcast::{Receiver, error::RecvError};
use tracing::warn;

use crate::auth::{require_auth, require_auth_with_token};
use crate::services::story::overview::{self, Range};
use crate::state::AppState;
use crate::types::DownloadStreamEvent;

const DEBOUNCE: Duration = Duration::from_secs(1);
const WHILE_BUSY: Duration = Duration::from_secs(5);

#[derive(Debug, Deserialize)]
pub struct OverviewQuery {
    #[serde(default)]
    pub range: Range,
    pub token: Option<String>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/overview", get(get_overview))
        .route("/api/v1/overview/stream", get(stream_overview))
}

pub async fn get_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<OverviewQuery>,
) -> impl IntoResponse {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match overview::build(&state, query.range).await {
        Ok(overview) => Json(overview).into_response(),
        Err(err) => {
            warn!(error = %err, "Failed to build the overview");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
    }
}

/// Waits for a download change (then lets a burst settle) or, while anything downloads,
/// for the next refresh. `None` once the channel closes.
async fn next_change(rx: &mut Receiver<DownloadStreamEvent>, busy: bool) -> Option<()> {
    let change = async {
        match rx.recv().await {
            Ok(_) | Err(RecvError::Lagged(_)) => Some(()),
            Err(RecvError::Closed) => None,
        }
    };
    if busy {
        tokio::select! {
            changed = change => changed?,
            () = tokio::time::sleep(WHILE_BUSY) => return Some(()),
        }
    } else {
        change.await?;
    }
    tokio::time::sleep(DEBOUNCE).await;
    while !matches!(
        rx.try_recv(),
        Err(tokio::sync::broadcast::error::TryRecvError::Empty
            | tokio::sync::broadcast::error::TryRecvError::Closed)
    ) {}
    Some(())
}

async fn event(state: &AppState, range: Range) -> (Event, bool) {
    match overview::build(state, range).await {
        Ok(overview) => {
            let busy = !overview.active.is_empty();
            let payload = serde_json::json!({ "type": "overview", "overview": overview });
            (Event::default().data(payload.to_string()), busy)
        }
        Err(err) => {
            warn!(error = %err, "Failed to build the overview for the stream");
            (Event::default().comment("overview unavailable"), true)
        }
    }
}

pub async fn stream_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<OverviewQuery>,
) -> impl IntoResponse {
    if require_auth_with_token(&state, &headers, query.token.as_deref())
        .await
        .is_err()
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let rx = state.download_events.subscribe();
    let range = query.range;
    let stream = futures::stream::unfold(
        (state, rx, None::<bool>),
        move |(state, mut rx, busy)| async move {
            if let Some(busy) = busy {
                next_change(&mut rx, busy).await?;
            }
            let (event, busy) = event(&state, range).await;
            Some((Ok::<_, Infallible>(event), (state, rx, Some(busy))))
        },
    );
    Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(30)))
        .into_response()
}
