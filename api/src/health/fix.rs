use uuid::Uuid;

use crate::debrid::accounts;
use crate::repositories::{health as repo, watch as watch_repo};
use crate::state::AppState;

#[derive(Debug, thiserror::Error)]
pub enum FixError {
    #[error("Unknown fix {0}")]
    Unknown(String),
    #[error("Nothing to fix there any more")]
    NotFound,
    #[error(transparent)]
    Repository(#[from] crate::repositories::RepositoryError),
}

/// Runs a fix the health check offered, and says what it did.
pub async fn apply(state: &AppState, action: &str) -> Result<String, FixError> {
    match action.split_once(':') {
        None if action == "resend_deliveries" => {
            let n = repo::resend_undelivered(&state.pool).await?;
            Ok(format!("Sending {n} again now."))
        }
        None if action == "check_debrid" => {
            let stats = accounts::refresh_all(
                &state.pool,
                state.debrid_providers.as_ref(),
                &state.http_client,
            )
            .await?;
            Ok(format!(
                "Checked {} accounts; {} couldn't be reached.",
                stats.checked, stats.failed
            ))
        }
        Some(("reset_indexer", id)) => {
            let id: Uuid = id
                .parse()
                .map_err(|_| FixError::Unknown(action.to_string()))?;
            if watch_repo::reset_indexer_health(&state.pool, id).await? {
                Ok("Cleared; it's searched again on the next round.".to_string())
            } else {
                Err(FixError::NotFound)
            }
        }
        _ => Err(FixError::Unknown(action.to_string())),
    }
}
