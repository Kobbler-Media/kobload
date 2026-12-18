//! Applies the global and per-download pause to the downloads they cover. The poller runs
//! `apply` every pass, which is also how a timed pause ends; the routes run it at once so a
//! tap shows straight away. Streams never go through downloads, so they play through a pause.

use std::collections::HashSet;

use serde::Serialize;
use sqlx::PgPool;
use time::OffsetDateTime;
use tracing::warn;
use uuid::Uuid;

use crate::download_clients::client_of_download;
use crate::helpers::{broadcast_download_updated, log_event};
use crate::repositories::download_pause::{self as repo, GlobalPause, Pausable};
use crate::state::AppState;

pub const HELD: &str = "Downloads are paused; this one starts when they resume";

#[derive(Debug, Clone, Serialize)]
pub struct PauseView {
    pub paused: bool,
    #[serde(
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    pub until: Option<OffsetDateTime>,
}

/// The global pause still in force; one whose time has passed is cleared.
pub async fn global(pool: &PgPool) -> Option<GlobalPause> {
    let pause = repo::global(pool).await.unwrap_or_else(|e| {
        warn!(error = %e, "Could not read the global pause");
        None
    })?;
    if pause
        .until
        .is_some_and(|until| until <= OffsetDateTime::now_utc())
    {
        if let Err(e) = repo::clear_global(pool).await {
            warn!(error = %e, "Could not end a timed pause");
        }
        return None;
    }
    Some(pause)
}

pub async fn view(pool: &PgPool) -> PauseView {
    let pause = global(pool).await;
    PauseView {
        paused: pause.is_some(),
        until: pause.and_then(|p| p.until),
    }
}

/// Whether a new grab should wait in kobload instead of going to its client.
pub async fn holds_new(pool: &PgPool) -> bool {
    global(pool).await.is_some()
}

/// Records a grab that was held back at submission as paused.
pub async fn mark_held(pool: &PgPool, id: Uuid) {
    if let Err(e) = repo::mark(pool, id, true, None).await {
        warn!(download_id = %id, error = %e, "Could not mark a held download paused");
    }
    log_event(
        pool,
        id,
        "paused",
        HELD,
        Some(serde_json::json!({ "by": "global" })),
    )
    .await;
}

/// Brings every download's client in line with the pause; returns the downloads now paused.
pub async fn apply(state: &AppState) -> HashSet<Uuid> {
    apply_to(state, None).await
}

pub async fn apply_one(state: &AppState, id: Uuid) {
    apply_to(state, Some(id)).await;
}

async fn apply_to(state: &AppState, only: Option<Uuid>) -> HashSet<Uuid> {
    let global = global(&state.pool).await.is_some();
    let rows = repo::pausable(&state.pool, global, only)
        .await
        .unwrap_or_else(|e| {
            warn!(error = %e, "Could not load downloads to pause");
            Vec::new()
        });
    let mut paused = HashSet::new();
    for row in rows {
        let want = row.wants_pause(global);
        if want {
            paused.insert(row.id);
        }
        if want != row.is_paused() {
            set(state, &row, want).await;
        }
    }
    paused
}

/// A client that can't be told now is told on the next pass.
async fn set(state: &AppState, row: &Pausable, paused: bool) {
    let external_id = row
        .external_id
        .as_deref()
        .filter(|_| row.status != "pending_retry");
    if let (Some(external_id), Some(client_id)) = (external_id, row.download_client_id) {
        let Ok(client) = client_of_download(&state.pool, client_id).await else {
            return;
        };
        let Some(handler) = state.download_clients.get(client.client_type.as_str()) else {
            return;
        };
        if let Err(e) = handler
            .set_paused(&state.http_client, &client, external_id, paused)
            .await
        {
            warn!(download_id = %row.id, error = %e, paused, "Could not pause or resume at the client");
            return;
        }
    }
    if let Err(e) = repo::mark(&state.pool, row.id, paused, row.external_id.as_deref()).await {
        warn!(download_id = %row.id, error = %e, "Could not record a pause");
        return;
    }
    let by = if row.pause_state.is_some() {
        "download"
    } else {
        "global"
    };
    let (event, message) = match (paused, by) {
        (true, "download") => ("paused", "Paused"),
        (true, _) => ("paused", "Paused with all downloads"),
        (false, _) => ("resumed", "Resumed"),
    };
    log_event(
        &state.pool,
        row.id,
        event,
        message,
        Some(serde_json::json!({ "by": by })),
    )
    .await;
    broadcast_download_updated(&state.pool, &state.download_events, row.id).await;
}
