use crate::jobs::JobError;
use crate::jobs::worker::JobHandler;
use std::collections::HashMap;

use crate::repositories::RepositoryError;
use crate::repositories::app_settings;
use crate::repositories::downloads as downloads_repo;
use crate::repositories::jobs as jobs_repo;
use crate::repositories::watch as watch_repo;
use crate::services::upgrade::import_meets_target;
use crate::state::AppState;
use crate::types::WatchPatternStreamEvent;
use crate::watch::service::{pattern_media_want, resolve_quality_profile};
use async_trait::async_trait;
use nats_jobs::WatchPatternDelete;
use serde_json::Value;
use time::OffsetDateTime;
use tokio_util::sync::CancellationToken;
use tracing::info;
use uuid::Uuid;

/// Handler for watch pattern delete jobs.
pub struct WatchPatternDeleteHandler {
    state: AppState,
}

impl WatchPatternDeleteHandler {
    pub fn new(state: AppState) -> Self {
        Self { state }
    }
}

#[async_trait]
impl JobHandler for WatchPatternDeleteHandler {
    fn job_type(&self) -> &'static str {
        "watch_pattern_delete"
    }

    /// Only 1 at a time.
    fn max_concurrent(&self) -> usize {
        1
    }

    async fn execute(
        &self,
        job_id: Uuid,
        payload: Value,
        cancel: CancellationToken,
    ) -> Result<Value, JobError> {
        nats_jobs::check_cancelled(&cancel)?;

        let delete: WatchPatternDelete = serde_json::from_value(payload)?;

        info!(
            source_system = %delete.source_system,
            source_id = %delete.source_id,
            "Deleting watch pattern"
        );

        let removed_at = jobs_repo::enqueued_at(&self.state.pool, job_id)
            .await?
            .unwrap_or_else(OffsetDateTime::now_utc);
        watch_repo::record_removed_want(
            &self.state.pool,
            &delete.source_system,
            &delete.source_id,
            removed_at,
        )
        .await?;
        let id = watch_repo::get_pattern_by_source(
            &self.state.pool,
            &delete.source_system,
            &delete.source_id,
        )
        .await?
        .map(|p| p.id);
        let deleted = match id {
            Some(id) => !delete_patterns(&self.state, &[id]).await?.is_empty(),
            None => false,
        };

        info!(
            source_system = %delete.source_system,
            source_id = %delete.source_id,
            deleted = deleted,
            "Watch pattern delete completed"
        );

        Ok(serde_json::json!({
            "source_system": delete.source_system,
            "source_id": delete.source_id,
            "deleted": deleted
        }))
    }
}

/// A person removing patterns, which also turns away want requests still queued for them.
pub(crate) async fn remove_wants(
    state: &AppState,
    ids: &[Uuid],
) -> Result<Vec<watch_repo::DeletedPattern>, RepositoryError> {
    let deleted = delete_patterns(state, ids).await?;
    let now = OffsetDateTime::now_utc();
    for pattern in &deleted {
        watch_repo::record_removed_want(
            &state.pool,
            &pattern.source_system,
            &pattern.source_id,
            now,
        )
        .await?;
    }
    Ok(deleted)
}

/// The one way a pattern is removed, whoever asks. The source is told so
/// Kobbler resets what it wanted.
pub(crate) async fn delete_patterns(
    state: &AppState,
    ids: &[Uuid],
) -> Result<Vec<watch_repo::DeletedPattern>, RepositoryError> {
    let download_ids = downloads_repo::get_download_ids_for_patterns(&state.pool, ids)
        .await
        .unwrap_or_default();
    let deleted = watch_repo::bulk_delete_patterns(&state.pool, ids).await?;
    let _ = downloads_repo::hard_delete_orphaned_hidden_downloads(&state.pool, &download_ids).await;
    for pattern in &deleted {
        publish_watch_pattern_deleted(
            state,
            &pattern.source_system,
            &pattern.source_id,
            pattern.metadata.clone(),
        )
        .await;
        let _ = state
            .watch_pattern_events
            .send(WatchPatternStreamEvent::Deleted { id: pattern.id });
    }
    Ok(deleted)
}

/// Ends the upgrade watches whose window ran out with every import at the
/// want's target; a window still short of it renews and keeps upgrading.
pub async fn expire_upgrade_windows(
    state: &AppState,
) -> Result<Vec<watch_repo::DeletedPattern>, RepositoryError> {
    let pool = &state.pool;
    let mut profiles = HashMap::new();
    let mut at_target = Vec::new();
    for id in watch_repo::expired_upgrade_ids(pool).await? {
        let Some(pattern) = watch_repo::get_pattern_by_id(pool, id).await? else {
            continue;
        };
        let profile = resolve_quality_profile(pool, &pattern, &mut profiles).await;
        let want = pattern_media_want(pool, &pattern).await;
        let imports = watch_repo::best_import_per_key(pool, id).await?;
        if imports.iter().all(|(title, score)| {
            import_meets_target(title, *score, want.as_ref(), profile.as_ref())
        }) {
            at_target.push(id);
        } else {
            let hours = app_settings::get_upgrade_defaults(pool)
                .await
                .unwrap_or_default()
                .upgrade_window_hours
                .unwrap_or(720);
            let until = OffsetDateTime::now_utc() + time::Duration::hours(i64::from(hours));
            watch_repo::set_upgrade_until(pool, id, until).await?;
            info!(pattern_id = %id, upgrade_until = %until, "Upgrade window renewed: imports below target");
        }
    }
    if at_target.is_empty() {
        return Ok(Vec::new());
    }
    delete_patterns(state, &at_target).await
}

async fn publish_watch_pattern_deleted(
    state: &AppState,
    source_system: &str,
    source_id: &str,
    metadata: Option<serde_json::Value>,
) {
    let event = nats_jobs::WatchPatternDeletedEvent {
        source_system: source_system.to_string(),
        source_id: source_id.to_string(),
        metadata,
    };
    if let Ok(payload) = serde_json::to_value(&event) {
        state
            .nats
            .publisher()
            .publish_event("watch_pattern.deleted", payload)
            .await;
    }
}
