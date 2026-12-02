//! Deletes watch patterns whose upgrade window has expired.

use crate::jobs::JobError;
use crate::jobs::worker::JobHandler;
use crate::state::AppState;
use async_trait::async_trait;
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info};
use uuid::Uuid;

pub struct UpgradeCleanupHandler {
    state: AppState,
}

impl UpgradeCleanupHandler {
    pub fn new(state: AppState) -> Self {
        Self { state }
    }
}

#[async_trait]
impl JobHandler for UpgradeCleanupHandler {
    fn job_type(&self) -> &'static str {
        "upgrade_cleanup"
    }

    fn max_concurrent(&self) -> usize {
        1
    }

    async fn execute(
        &self,
        _job_id: Uuid,
        _payload: Value,
        cancel: CancellationToken,
    ) -> Result<Value, JobError> {
        nats_jobs::check_cancelled(&cancel)?;

        let deleted = super::expire_upgrade_windows(&self.state)
            .await
            .map_err(|e| JobError::ExecutionFailed(e.to_string()))?
            .len();

        if deleted > 0 {
            info!(
                deleted,
                "Deleted watch patterns with expired upgrade windows"
            );
        } else {
            debug!("No expired upgrade windows to clean up");
        }

        Ok(serde_json::json!({ "deleted": deleted }))
    }
}
