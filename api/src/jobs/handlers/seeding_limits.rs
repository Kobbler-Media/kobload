//! Stops torrents that have seeded for as long as their indexer asks.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;
use sqlx::PgPool;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;

use crate::download_clients::DownloadClientResolver;
use crate::jobs::JobError;
use crate::jobs::worker::JobHandler;
use crate::repositories::downloads::{SeedingTorrent, clear_seed_time, seeding_torrents};
use crate::repositories::{RepositoryError, clients as clients_repo};

pub struct SeedingLimitsHandler {
    pool: PgPool,
    http_client: reqwest::Client,
    download_clients: Arc<dyn DownloadClientResolver>,
}

impl SeedingLimitsHandler {
    pub fn new(
        pool: PgPool,
        http_client: reqwest::Client,
        download_clients: Arc<dyn DownloadClientResolver>,
    ) -> Self {
        Self {
            pool,
            http_client,
            download_clients,
        }
    }

    async fn stop_finished(
        &self,
        client_id: Uuid,
        torrents: &[SeedingTorrent],
    ) -> Result<usize, RepositoryError> {
        let Some(client) = clients_repo::get_client_by_id(&self.pool, client_id).await? else {
            return Ok(0);
        };
        let Some(handler) = self.download_clients.get(&client.client_type) else {
            return Ok(0);
        };
        let ids: Vec<&str> = torrents.iter().map(|t| t.external_id.as_str()).collect();
        let seeded = match handler
            .seconds_seeding(&self.http_client, &client, &ids)
            .await
        {
            Ok(seeded) => seeded,
            Err(e) => {
                warn!(client = %client.name, error = %e, "Failed to read seeding times");
                return Ok(0);
            }
        };

        let mut stopped = 0;
        for torrent in torrents {
            if let Some(seconds) = seeded.get(&torrent.external_id) {
                if *seconds < i64::from(torrent.seed_time_minutes) * 60 {
                    continue;
                }
                if let Err(e) = handler
                    .set_paused(&self.http_client, &client, &torrent.external_id, true)
                    .await
                {
                    warn!(external_id = %torrent.external_id, error = %e, "Failed to stop seeding");
                    continue;
                }
                info!(external_id = %torrent.external_id, minutes = seconds / 60, "Seeded long enough, stopped");
                stopped += 1;
            }
            clear_seed_time(&self.pool, client_id, &torrent.external_id).await?;
        }
        Ok(stopped)
    }
}

#[async_trait]
impl JobHandler for SeedingLimitsHandler {
    fn job_type(&self) -> &'static str {
        "seeding_limits"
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
        let failed = |e: RepositoryError| JobError::ExecutionFailed(e.to_string());
        let mut by_client: HashMap<Uuid, Vec<SeedingTorrent>> = HashMap::new();
        for torrent in seeding_torrents(&self.pool).await.map_err(failed)? {
            by_client
                .entry(torrent.download_client_id)
                .or_default()
                .push(torrent);
        }

        let mut stopped = 0;
        for (client_id, torrents) in &by_client {
            nats_jobs::check_cancelled(&cancel)?;
            stopped += self
                .stop_finished(*client_id, torrents)
                .await
                .map_err(failed)?;
        }
        Ok(serde_json::json!({ "stopped": stopped }))
    }
}
