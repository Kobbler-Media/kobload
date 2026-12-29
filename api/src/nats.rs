//! NATS JetStream integration for cross-service communication.

use std::sync::Arc;

use nats_jobs::{
    DownloadCompletedEvent, JobHandler as NatsJobHandler, JobStatusDb, NatsClient, NatsConfig,
    OptionalPublisher, Publisher, ScheduledJob, Scheduler, WorkerConfig,
};
use tokio::sync::watch;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use crate::jobs::handlers::{
    BacklogSearchHandler, BitmagnetSyncHandler, CacheCleanupHandler, DebridAccountRefreshHandler,
    DefinitionUpdateHandler, GrabHeldMatchHandler, HashIndexBootstrapHandler,
    HashIndexImportHandler, IndexCatalogsHandler, IndexSitesHandler, IndexerSyncHandler,
    JobCleanupHandler, MetadataExtractionHandler, RefreshIndexerCapsHandler, ReviewQueueHandler,
    SearchPatternNowHandler, SearchRequestHandler, SeedingLimitsHandler, TrashFilterSyncHandler,
    UpgradeCleanupHandler, WantRequestHandler, WatchDirectoryNotifyHandler,
    WatchDirectoryScanCheckHandler, WatchDirectoryScanHandler, WatchPatternDeleteHandler,
};
use crate::jobs::worker::JobHandler;

/// NATS state for the application.
#[derive(Clone)]
pub struct NatsState {
    /// The NATS client (optional - may not be configured).
    pub client: Option<NatsClient>,
    /// Publisher for enqueuing jobs and publishing events.
    pub publisher: OptionalPublisher,
}

impl NatsState {
    /// Create a new NATS state with optional connection.
    pub fn new(client: Option<NatsClient>) -> Self {
        let publisher = OptionalPublisher::new(client.clone(), "kobload");
        Self { client, publisher }
    }

    /// Check if NATS is available.
    pub fn is_available(&self) -> bool {
        self.client.is_some()
    }

    /// Get the publisher (may be unavailable).
    pub fn publisher(&self) -> &OptionalPublisher {
        &self.publisher
    }
}

/// Initialize NATS connection.
pub async fn init_nats() -> Option<NatsClient> {
    let config = NatsConfig::from_env("kobload");

    match NatsClient::try_connect(&config).await {
        Some(client) => {
            info!("Connected to NATS at {}", config.url);
            Some(client)
        }
        None => {
            warn!(
                "NATS not available at {}. Running without cross-service communication.",
                config.url
            );
            None
        }
    }
}

/// Adapter to use Kobload's JobHandler trait with nats-jobs.
struct HandlerAdapter<H: JobHandler> {
    inner: H,
}

impl<H: JobHandler> HandlerAdapter<H> {
    fn new(handler: H) -> Self {
        Self { inner: handler }
    }
}

#[async_trait::async_trait]
impl<H: JobHandler + 'static> NatsJobHandler for HandlerAdapter<H> {
    fn job_type(&self) -> &'static str {
        self.inner.job_type()
    }

    fn max_concurrent(&self) -> usize {
        self.inner.max_concurrent()
    }

    async fn execute(
        &self,
        job_id: Uuid,
        payload: serde_json::Value,
        cancel: tokio_util::sync::CancellationToken,
    ) -> Result<serde_json::Value, nats_jobs::JobError> {
        self.inner
            .execute(job_id, payload, cancel)
            .await
            .map_err(|e| match e {
                crate::jobs::JobError::Cancelled => nats_jobs::JobError::Cancelled,
                e if e.is_retryable() => nats_jobs::JobError::retryable(e.to_string()),
                e => nats_jobs::JobError::permanent(e.to_string()),
            })
    }
}

/// Start the NATS-based job worker.
pub async fn start_nats_worker(
    nats: NatsClient,
    state: &crate::state::AppState,
    shutdown_rx: watch::Receiver<bool>,
) {
    let job_db = JobStatusDb::new(state.pool.clone());
    let config = WorkerConfig::for_service("kobload");
    let nats_for_cleanup = nats.clone();

    let mut worker = nats_jobs::JobWorker::new(nats, config).with_job_db(job_db);

    // Register handlers using the adapter
    worker.register_handler(HandlerAdapter::new(WatchPatternDeleteHandler::new(
        state.clone(),
    )));
    worker.register_handler(HandlerAdapter::new(SearchRequestHandler::new(
        state.pool.clone(),
        state.http_client.clone(),
        state.indexers.clone(),
    )));
    worker.register_handler(HandlerAdapter::new(WantRequestHandler::new(
        state.pool.clone(),
        state.nats.clone(),
        state.http_client.clone(),
        state.download_events.clone(),
        state.download_clients.clone(),
        state.indexers.clone(),
        state.xem_cache.clone(),
        state.scene_mappings.clone(),
        Arc::clone(&state.trash_filters),
        state.pattern_search_locks.clone(),
    )));

    worker.register_handler(HandlerAdapter::new(MetadataExtractionHandler::new(
        state.pool.clone(),
        state.nats.clone(),
        state.http_client.clone(),
        state.download_events.clone(),
        state.download_clients.clone(),
    )));

    // Scheduled job handlers
    worker.register_handler(HandlerAdapter::new(IndexerSyncHandler::new(
        state.pool.clone(),
        state.http_client.clone(),
    )));
    worker.register_handler(HandlerAdapter::new(DefinitionUpdateHandler::new(
        state.http_client.clone(),
        state.definitions.clone(),
    )));
    worker.register_handler(HandlerAdapter::new(BacklogSearchHandler::new(
        state.clone(),
    )));
    worker.register_handler(HandlerAdapter::new(SearchPatternNowHandler::new(
        state.clone(),
    )));
    worker.register_handler(HandlerAdapter::new(GrabHeldMatchHandler::new(
        state.clone(),
    )));
    worker.register_handler(HandlerAdapter::new(CacheCleanupHandler::new(
        state.pool.clone(),
    )));
    worker.register_handler(HandlerAdapter::new(TrashFilterSyncHandler::new(
        state.pool.clone(),
        state.http_client.clone(),
        Arc::clone(&state.trash_filters),
    )));
    worker.register_handler(HandlerAdapter::new(UpgradeCleanupHandler::new(
        state.clone(),
    )));
    worker.register_handler(HandlerAdapter::new(ReviewQueueHandler::new(state.clone())));
    worker.register_handler(HandlerAdapter::new(RefreshIndexerCapsHandler::new(
        state.pool.clone(),
        state.http_client.clone(),
    )));
    worker.register_handler(HandlerAdapter::new(DebridAccountRefreshHandler::new(
        state.pool.clone(),
        state.http_client.clone(),
        state.debrid_providers.clone(),
    )));

    worker.register_handler(HandlerAdapter::new(SeedingLimitsHandler::new(
        state.pool.clone(),
        state.http_client.clone(),
        state.download_clients.clone(),
    )));

    // Watch directory handlers
    worker.register_handler(HandlerAdapter::new(WatchDirectoryScanCheckHandler::new(
        state.pool.clone(),
        state.nats.clone(),
    )));
    worker.register_handler(HandlerAdapter::new(WatchDirectoryScanHandler::new(
        state.pool.clone(),
        state.nats.clone(),
    )));
    worker.register_handler(HandlerAdapter::new(WatchDirectoryNotifyHandler::new(state)));
    worker.register_handler(HandlerAdapter::new(JobCleanupHandler::new(
        state.pool.clone(),
        nats_for_cleanup,
    )));

    // Hash index import (triggered manually via API)
    worker.register_handler(HandlerAdapter::new(HashIndexImportHandler::new(
        state.pool.clone(),
    )));

    // Hash index bootstrap (upload + COPY via temp table)
    worker.register_handler(HandlerAdapter::new(HashIndexBootstrapHandler::new(
        state.pool.clone(),
    )));

    // BitMagnet DHT sync (scheduled every 15 minutes)
    worker.register_handler(HandlerAdapter::new(BitmagnetSyncHandler::new(
        state.pool.clone(),
        state.http_client.clone(),
    )));

    worker.register_handler(HandlerAdapter::new(IndexSitesHandler::new(
        state.pool.clone(),
        state.http_client.clone(),
        state.indexers.clone(),
    )));
    worker.register_handler(HandlerAdapter::new(IndexCatalogsHandler::new(
        state.pool.clone(),
        state.http_client.clone(),
    )));

    info!("Starting NATS job worker");
    if let Err(e) = worker.run(shutdown_rx).await {
        error!("NATS job worker error: {}", e);
    }
}

/// Start the scheduler for periodic jobs.
pub async fn start_scheduler(nats: NatsClient, shutdown_rx: watch::Receiver<bool>) {
    let publisher = Publisher::new(nats, "kobload");
    let mut scheduler = Scheduler::new(publisher);

    // Sync Prowlarr indexers hourly (with 5 minute initial delay to let system stabilize)
    scheduler.register(ScheduledJob::new(
        "indexer-sync",
        "kobload",
        "indexer_sync",
        std::time::Duration::from_secs(3600), // hourly
    ));

    // Update Cardigann definitions weekly
    scheduler.register(ScheduledJob::new(
        "definition-update",
        "kobload",
        "definition_update",
        std::time::Duration::from_secs(7 * 24 * 3600), // weekly
    ));

    // Backlog search every 5 minutes (processes 1-3 patterns per run)
    scheduler.register(ScheduledJob::new(
        "backlog-search",
        "kobload",
        "backlog_search",
        std::time::Duration::from_secs(300), // 5 minutes
    ));

    // Cache cleanup every 15 minutes
    scheduler.register(ScheduledJob::new(
        "cache-cleanup",
        "kobload",
        "cache_cleanup",
        std::time::Duration::from_secs(900), // 15 minutes
    ));

    scheduler.register(ScheduledJob::new(
        "trash-filter-sync",
        "kobload",
        "trash_filter_sync",
        std::time::Duration::from_secs(86400), // daily
    ));

    // Upgrade cleanup hourly (delete patterns with expired upgrade windows)
    scheduler.register(ScheduledJob::new(
        "upgrade-cleanup",
        "kobload",
        "upgrade_cleanup",
        std::time::Duration::from_secs(3600), // hourly
    ));

    scheduler.register(ScheduledJob::new(
        "review-queue",
        "kobload",
        "review_queue",
        std::time::Duration::from_secs(3600), // hourly
    ));

    // Refresh Newznab indexer capabilities daily
    scheduler.register(ScheduledJob::new(
        "refresh-indexer-caps",
        "kobload",
        "refresh_indexer_caps",
        std::time::Duration::from_secs(24 * 3600), // daily
    ));

    scheduler.register(
        ScheduledJob::new(
            "debrid-account-refresh",
            "kobload",
            "debrid_account_refresh",
            std::time::Duration::from_secs(24 * 3600),
        )
        .run_immediately(),
    );

    // Job cleanup hourly — reset orphaned running jobs, delete old records
    scheduler.register(
        ScheduledJob::new(
            "job-cleanup",
            "kobload",
            "job_cleanup",
            std::time::Duration::from_secs(3600), // hourly
        )
        .run_immediately(),
    );

    scheduler.register(ScheduledJob::new(
        "seeding-limits",
        "kobload",
        "seeding_limits",
        std::time::Duration::from_secs(300),
    ));

    // Watch directory scan check every 5 minutes
    scheduler.register(ScheduledJob::new(
        "watch-directory-scan-check",
        "kobload",
        "watch_directory_scan_check",
        std::time::Duration::from_secs(300), // 5 minutes
    ));

    // BitMagnet DHT sync every 5 minutes
    scheduler.register(ScheduledJob::new(
        "bitmagnet-sync",
        "kobload",
        "bitmagnet_sync",
        std::time::Duration::from_secs(300), // 5 minutes
    ));

    scheduler.register(
        ScheduledJob::new(
            "index-sites",
            "kobload",
            "index_sites",
            std::time::Duration::from_secs(1800), // 30 minutes
        )
        .run_immediately(),
    );

    scheduler.register(
        ScheduledJob::new(
            "index-catalogs",
            "kobload",
            "index_catalogs",
            std::time::Duration::from_secs(3600), // hourly
        )
        .run_immediately(),
    );

    info!("Starting NATS scheduler");
    scheduler.run(shutdown_rx).await;
}

/// Publish a download completed event.
pub async fn publish_download_completed(nats: &NatsState, event: &DownloadCompletedEvent) {
    if !nats.is_available() {
        return;
    }

    let payload = match serde_json::to_value(event) {
        Ok(p) => p,
        Err(e) => {
            error!("Failed to serialize download completed event: {}", e);
            return;
        }
    };

    nats.publisher()
        .publish_event("download.completed", payload)
        .await;
}

/// Publish a watch matched event.
pub async fn publish_watch_matched(nats: &NatsState, event: &nats_jobs::WatchMatchedEvent) {
    if !nats.is_available() {
        return;
    }

    let payload = match serde_json::to_value(event) {
        Ok(p) => p,
        Err(e) => {
            error!("Failed to serialize watch matched event: {}", e);
            return;
        }
    };

    nats.publisher()
        .publish_event("download.watch_matched", payload)
        .await;
}

/// Publish ingest-ready event via NATS so kobbler can process files asynchronously.
/// Returns true if the event was published successfully, false otherwise.
pub async fn publish_ingest_ready(
    nats: &NatsState,
    pool: &sqlx::PgPool,
    download: &crate::repositories::downloads::PendingDownload,
    files: &[crate::download_clients::ScannedFile],
    release_interpretation: Option<&crate::parsing::ParsedRelease>,
) -> bool {
    if !nats.is_available() {
        return false;
    }

    // Get or create idempotency key
    let idempotency_key = match crate::repositories::downloads::get_or_create_idempotency_key(
        pool,
        download.id,
    )
    .await
    {
        Ok(key) => Some(key),
        Err(e) => {
            warn!(download_id = %download.id, error = %e, "Failed to get/create idempotency key for NATS publish");
            None
        }
    };

    let payload = crate::jobs::handlers::build_callback_from_enriched(
        download.id,
        &download.name,
        &download.status,
        &download.metadata,
        files,
        release_interpretation,
        download.error.clone(),
        download.files_scan_error.clone(),
        idempotency_key,
        download.release_payload.clone(),
    );

    let payload_json = match serde_json::to_value(&payload) {
        Ok(p) => p,
        Err(e) => {
            error!("Failed to serialize ingest ready payload: {}", e);
            return false;
        }
    };

    match nats
        .publisher()
        .publish_event("ingest.ready", payload_json)
        .await
    {
        Some(_) => {
            info!(download_id = %download.id, "Published ingest.ready event via NATS");
            let _ = crate::repositories::downloads::update_callback_attempt(
                pool,
                download.id,
                download.callback_attempts + 1,
            )
            .await;
            // Mark callback as sent since NATS delivery succeeded
            let _ = crate::repositories::downloads::mark_callback_sent(pool, download.id).await;
            true
        }
        None => {
            warn!(download_id = %download.id, "Failed to publish ingest.ready event via NATS");
            false
        }
    }
}

/// Subscribe to ingest-result events from kobbler.
///
/// When kobbler finishes (or fails) processing an ingest, it publishes
/// `events.ingest.result` with an `IngestResultEvent`. This subscriber
/// handles cleanup: confirming imports or triggering re-search on failure.
pub async fn subscribe_ingest_result_events(nats: NatsClient, state: crate::state::AppState) {
    use crate::services::import_outcome;
    use futures::StreamExt;
    use nats_jobs::{Event, IngestResultEvent, IngestResultStatus};

    let mut reconnect_rx = nats.subscribe_reconnect();
    let mut backoff = std::time::Duration::from_secs(1);

    let consumer_config = async_nats::jetstream::consumer::pull::Config {
        durable_name: Some("kobload-ingest-result".to_string()),
        filter_subject: "events.ingest.result".to_string(),
        ..Default::default()
    };

    'reconnect: loop {
        let stream = match nats.jetstream().get_stream("EVENTS").await {
            Ok(s) => s,
            Err(e) => {
                error!(
                    "Failed to get EVENTS stream for ingest-result: {}, retrying in {:?}",
                    e, backoff
                );
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(std::time::Duration::from_secs(30));
                continue 'reconnect;
            }
        };

        let consumer = match stream
            .get_or_create_consumer("kobload-ingest-result", consumer_config.clone())
            .await
        {
            Ok(c) => c,
            Err(e) => {
                error!(
                    "Failed to create ingest-result consumer: {}, retrying in {:?}",
                    e, backoff
                );
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(std::time::Duration::from_secs(30));
                continue 'reconnect;
            }
        };

        let mut messages = match consumer.messages().await {
            Ok(m) => m,
            Err(e) => {
                error!(
                    "Failed to get ingest-result messages stream: {}, retrying in {:?}",
                    e, backoff
                );
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(std::time::Duration::from_secs(30));
                continue 'reconnect;
            }
        };

        info!("Subscribed to ingest-result events from Kobbler");
        backoff = std::time::Duration::from_secs(1);

        loop {
            tokio::select! {
                _ = reconnect_rx.recv() => {
                    info!("Ingest-result consumer received reconnect signal, recreating consumer");
                    continue 'reconnect;
                }

                msg_result = messages.next() => {
                    match msg_result {
                        Some(Ok(msg)) => {
                            let event: Event = match serde_json::from_slice(&msg.payload) {
                                Ok(e) => e,
                                Err(e) => {
                                    error!("Failed to deserialize ingest-result event: {}", e);
                                    let _ = msg.ack().await;
                                    continue;
                                }
                            };

                            let result: IngestResultEvent = match serde_json::from_value(event.payload) {
                                Ok(r) => r,
                                Err(e) => {
                                    error!("Failed to deserialize IngestResultEvent payload: {}", e);
                                    let _ = msg.ack().await;
                                    continue;
                                }
                            };

                            info!(
                                download_id = %result.download_id,
                                status = ?result.status,
                                "Received ingest-result event"
                            );

                            match result.status {
                                IngestResultStatus::Imported => {
                                    match import_outcome::confirm_import(&state, result.download_id).await {
                                        Ok(true) => {}
                                        Ok(false) => debug!(download_id = %result.download_id, "Import already confirmed or download not found, skipping"),
                                        Err(e) => error!(download_id = %result.download_id, error = %e, "Failed to confirm import via NATS"),
                                    }
                                }
                                IngestResultStatus::Failed => {
                                    import_outcome::fail_import(&state, result.download_id, result.error.as_deref()).await;
                                }
                                IngestResultStatus::Retry => {
                                    import_outcome::retry_import(&state, result.download_id, result.error.as_deref()).await;
                                }
                                IngestResultStatus::Deferred => {
                                    import_outcome::defer_import(&state, result.download_id, result.error.as_deref()).await;
                                }
                            }

                            let _ = msg.ack().await;
                        }
                        Some(Err(e)) => {
                            error!(
                                "Error receiving ingest-result event: {}, reconnecting",
                                e
                            );
                            tokio::time::sleep(backoff).await;
                            backoff = (backoff * 2).min(std::time::Duration::from_secs(30));
                            continue 'reconnect;
                        }
                        None => {
                            error!("Ingest-result events stream ended, reconnecting");
                            tokio::time::sleep(backoff).await;
                            backoff = (backoff * 2).min(std::time::Duration::from_secs(30));
                            continue 'reconnect;
                        }
                    }
                }
            }
        }
    }
}

/// Subscribe to review-completed events from koblem.
///
/// Phase 1: log-only. koblem publishes `events.review.completed` after
/// processing a review job. This subscriber logs the verdicts so the user
/// can validate LLM decisions before enabling automated actions (Phase 2).
pub async fn subscribe_review_result_events(nats: NatsClient, state: crate::state::AppState) {
    use futures::StreamExt;
    use koblem_client::types::ReviewCompletedEvent;
    use nats_jobs::Event;

    let _ = &state; // will be used in Phase 2

    let mut reconnect_rx = nats.subscribe_reconnect();
    let mut backoff = std::time::Duration::from_secs(1);

    let consumer_config = async_nats::jetstream::consumer::pull::Config {
        durable_name: Some("kobload-review-result".to_string()),
        filter_subject: "events.review.completed".to_string(),
        ..Default::default()
    };

    'reconnect: loop {
        let stream = match nats.jetstream().get_stream("EVENTS").await {
            Ok(s) => s,
            Err(e) => {
                error!(
                    "Failed to get EVENTS stream for review-result: {}, retrying in {:?}",
                    e, backoff
                );
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(std::time::Duration::from_secs(30));
                continue 'reconnect;
            }
        };

        let consumer = match stream
            .get_or_create_consumer("kobload-review-result", consumer_config.clone())
            .await
        {
            Ok(c) => c,
            Err(e) => {
                error!(
                    "Failed to create review-result consumer: {}, retrying in {:?}",
                    e, backoff
                );
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(std::time::Duration::from_secs(30));
                continue 'reconnect;
            }
        };

        let mut messages = match consumer.messages().await {
            Ok(m) => m,
            Err(e) => {
                error!(
                    "Failed to get review-result messages stream: {}, retrying in {:?}",
                    e, backoff
                );
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(std::time::Duration::from_secs(30));
                continue 'reconnect;
            }
        };

        info!("Subscribed to review-result events from koblem");
        backoff = std::time::Duration::from_secs(1);

        loop {
            tokio::select! {
                _ = reconnect_rx.recv() => {
                    info!("Review-result consumer received reconnect signal, recreating consumer");
                    continue 'reconnect;
                }

                msg_result = messages.next() => {
                    match msg_result {
                        Some(Ok(msg)) => {
                            let event: Event = match serde_json::from_slice(&msg.payload) {
                                Ok(e) => e,
                                Err(e) => {
                                    error!("Failed to deserialize review-result event: {}", e);
                                    let _ = msg.ack().await;
                                    continue;
                                }
                            };

                            let result: ReviewCompletedEvent = match serde_json::from_value(event.payload) {
                                Ok(r) => r,
                                Err(e) => {
                                    error!("Failed to deserialize ReviewCompletedEvent payload: {}", e);
                                    let _ = msg.ack().await;
                                    continue;
                                }
                            };

                            info!(
                                correlation_id = %result.correlation_id,
                                agreed = result.response.agreed.len(),
                                vetoed = result.response.vetoed.len(),
                                promoted = result.response.promoted.len(),
                                queue_wait_ms = ?result.queue_wait_ms,
                                llm_ms = ?result.response.llm_inference_ms,
                                notes = ?result.response.notes,
                                "Received koblem review result"
                            );

                            // Phase 1: log vetoed/promoted items for human validation
                            for delta in &result.response.vetoed {
                                warn!(
                                    correlation_id = %result.correlation_id,
                                    release = %delta.name,
                                    reason = ?delta.reason,
                                    "Koblem vetoed release (log-only, no action)"
                                );
                            }
                            for delta in &result.response.promoted {
                                info!(
                                    correlation_id = %result.correlation_id,
                                    release = %delta.name,
                                    reason = ?delta.reason,
                                    "Koblem promoted release (log-only, no action)"
                                );
                            }

                            let _ = msg.ack().await;
                        }
                        Some(Err(e)) => {
                            error!(
                                "Error receiving review-result event: {}, reconnecting",
                                e
                            );
                            tokio::time::sleep(backoff).await;
                            backoff = (backoff * 2).min(std::time::Duration::from_secs(30));
                            continue 'reconnect;
                        }
                        None => {
                            error!("Review-result events stream ended, reconnecting");
                            tokio::time::sleep(backoff).await;
                            backoff = (backoff * 2).min(std::time::Duration::from_secs(30));
                            continue 'reconnect;
                        }
                    }
                }
            }
        }
    }
}
