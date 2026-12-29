use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio_util::sync::CancellationToken;
use tracing::warn;
use uuid::Uuid;

use crate::indexers::{Access, IndexerContext, IndexerResolver, record_error};
use crate::jobs::JobError;
use crate::jobs::worker::JobHandler;
use crate::repositories::watch::{self as watch_repo, IndexerSourceRow};
use crate::repositories::{hash_index, indexed_pages};
use crate::services::site_index::{self, PageReads};

/// A browser check alone can take half a minute.
const FEED_TIMEOUT: Duration = Duration::from_secs(120);

const PAGES: PageReads = PageReads {
    most: 100,
    pause: Duration::from_secs(3),
};

/// Adds what the public sites list as new to the hash index.
pub struct IndexSitesHandler {
    pool: PgPool,
    http_client: reqwest::Client,
    indexers: Arc<dyn IndexerResolver>,
    pages: PageReads,
}

impl IndexSitesHandler {
    pub fn new(
        pool: PgPool,
        http_client: reqwest::Client,
        indexers: Arc<dyn IndexerResolver>,
    ) -> Self {
        Self::reading(pool, http_client, indexers, PAGES)
    }

    pub fn reading(
        pool: PgPool,
        http_client: reqwest::Client,
        indexers: Arc<dyn IndexerResolver>,
        pages: PageReads,
    ) -> Self {
        Self {
            pool,
            http_client,
            indexers,
            pages,
        }
    }

    fn is_wanted(&self, source: &IndexerSourceRow) -> bool {
        source.debrid_mode != "never"
            && !watch_repo::should_skip_source(source)
            && self
                .indexers
                .get(&source.handler_type)
                .is_some_and(|handler| {
                    handler.capabilities().supports_rss
                        && handler.access(source) == Some(Access::Public)
                })
    }

    async fn index(&self, source: &IndexerSourceRow) -> usize {
        let Some(handler) = self.indexers.get(&source.handler_type) else {
            return 0;
        };
        let ctx = IndexerContext::new(&self.pool, &self.http_client);
        let releases = match tokio::time::timeout(FEED_TIMEOUT, handler.rss(&ctx, source)).await {
            Ok(Ok(releases)) => releases,
            Ok(Err(error)) => {
                warn!(%error, source = %source.name, "Couldn't read a site's new releases");
                record_error(&self.pool, source.id, &error).await;
                return 0;
            }
            Err(_) => {
                warn!(source = %source.name, "Reading a site's new releases timed out");
                let _ = watch_repo::record_failure(&self.pool, source.id, "timed out").await;
                return 0;
            }
        };
        let _ = watch_repo::record_success(&self.pool, source.id).await;
        let indexers = self.indexers.as_ref();
        site_index::add(&self.pool, indexers, source, &releases).await
            + site_index::read_pages(&ctx, indexers, source, &releases, &self.pages).await
    }
}

#[async_trait]
impl JobHandler for IndexSitesHandler {
    fn job_type(&self) -> &'static str {
        "index_sites"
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
        let failed =
            |e: crate::repositories::RepositoryError| JobError::ExecutionFailed(e.to_string());
        if !hash_index::is_used(&self.pool).await.map_err(failed)? {
            return Ok(json!({ "skipped": "nothing plays torrents" }));
        }
        indexed_pages::forget_old(&self.pool)
            .await
            .map_err(failed)?;
        let mut sources = watch_repo::list_streaming_sources(&self.pool)
            .await
            .map_err(failed)?;
        sources.retain(|source| self.is_wanted(source));

        let reading = futures::future::join_all(sources.iter().map(|source| self.index(source)));
        let indexed = cancel.run_until_cancelled(reading).await;
        nats_jobs::check_cancelled(&cancel)?;
        Ok(json!({
            "sites": sources.len(),
            "indexed": indexed.unwrap_or_default().iter().sum::<usize>(),
        }))
    }
}
