use std::time::Duration;

use axum::http::StatusCode;
use kob_pace::{Pace, Rate, SendError};
use reqwest::{RequestBuilder, Response};

use super::IndexerError;

/// For sites, as against APIs with a daily allowance.
pub(super) const SITE: Rate = Rate::every(Duration::from_secs(2));

/// Sends in turn with everything else that asks the indexer. Fails at once while the indexer
/// wants to be left alone: callers have others to ask.
pub(crate) async fn send(request: RequestBuilder, rate: Rate) -> Result<Response, IndexerError> {
    Pace::shared()
        .send(request, None, rate, Duration::ZERO)
        .await
        .map_err(|error| match error {
            SendError::Paused(paused) => IndexerError::rate_limited(Some(paused.0.as_secs())),
            SendError::Http(error) => IndexerError::new(StatusCode::BAD_GATEWAY, error.to_string()),
        })
}
