use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;
use sqlx::PgPool;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::debrid::DebridProviderResolver;
use crate::debrid::accounts::refresh_all;
use crate::jobs::JobError;
use crate::jobs::worker::JobHandler;

pub struct DebridAccountRefreshHandler {
    pool: PgPool,
    http_client: reqwest::Client,
    resolver: Arc<dyn DebridProviderResolver>,
}

impl DebridAccountRefreshHandler {
    pub fn new(
        pool: PgPool,
        http_client: reqwest::Client,
        resolver: Arc<dyn DebridProviderResolver>,
    ) -> Self {
        Self {
            pool,
            http_client,
            resolver,
        }
    }
}

#[async_trait]
impl JobHandler for DebridAccountRefreshHandler {
    fn job_type(&self) -> &'static str {
        "debrid_account_refresh"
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
        let stats = refresh_all(&self.pool, self.resolver.as_ref(), &self.http_client)
            .await
            .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
        Ok(serde_json::to_value(stats).unwrap_or_default())
    }
}
