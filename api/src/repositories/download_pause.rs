//! Pause state: the global pause in app_settings and each download's own choice.

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{Result, app_settings};

const KEY: &str = "downloads_pause";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GlobalPause {
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub until: Option<OffsetDateTime>,
}

pub async fn global(pool: &PgPool) -> Result<Option<GlobalPause>> {
    Ok(app_settings::get(pool, KEY)
        .await?
        .and_then(|value| serde_json::from_value(value).ok()))
}

/// A fresh global pause also drops the per-download "keep going" choices made under the last one.
pub async fn set_global(pool: &PgPool, pause: &GlobalPause) -> Result<()> {
    let mut tx = pool.begin().await?;
    app_settings::set(
        &mut *tx,
        KEY,
        &serde_json::to_value(pause).unwrap_or_default(),
    )
    .await?;
    clear_running(&mut tx).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn clear_global(pool: &PgPool) -> Result<()> {
    let mut tx = pool.begin().await?;
    app_settings::delete(&mut *tx, KEY).await?;
    clear_running(&mut tx).await?;
    tx.commit().await?;
    Ok(())
}

async fn clear_running(tx: &mut sqlx::PgConnection) -> Result<()> {
    sqlx::query!("UPDATE downloads SET pause_state = NULL WHERE pause_state = 'running'")
        .execute(tx)
        .await?;
    Ok(())
}

#[derive(Debug)]
pub struct Pausable {
    pub id: Uuid,
    pub status: String,
    pub download_client_id: Option<Uuid>,
    pub external_id: Option<String>,
    pub pause_state: Option<String>,
    pub paused_at: Option<OffsetDateTime>,
    pub paused_external_id: Option<String>,
}

impl Pausable {
    pub fn wants_pause(&self, global: bool) -> bool {
        match self.pause_state.as_deref() {
            Some("paused") => true,
            Some(_) => false,
            None => global,
        }
    }

    /// Whether the client holds the pause: a resubmitted job has a new external id.
    pub fn is_paused(&self) -> bool {
        self.paused_at.is_some()
            && (self.external_id.is_none() || self.paused_external_id == self.external_id)
    }
}

pub const ACTIVE: &[&str] = &["queued", "downloading", "pending_retry"];

/// Downloads whose pause may need applying: all active ones while a global pause holds,
/// otherwise only those with a choice of their own or a pause still to lift.
pub async fn pausable(pool: &PgPool, global: bool, only: Option<Uuid>) -> Result<Vec<Pausable>> {
    let rows = sqlx::query_as!(
        Pausable,
        r#"SELECT id, status, download_client_id, external_id, pause_state, paused_at,
                  paused_external_id
           FROM downloads
           WHERE status = ANY($1)
             AND ($2 OR pause_state IS NOT NULL OR paused_at IS NOT NULL)
             AND ($3::uuid IS NULL OR id = $3)
           ORDER BY created_at"#,
        ACTIVE as &[&str],
        global,
        only,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Grabs waiting in kobload because of a pause; the poller doesn't submit them.
pub async fn held(pool: &PgPool) -> std::collections::HashSet<Uuid> {
    sqlx::query_scalar!(
        "SELECT id FROM downloads WHERE status = 'pending_retry' AND paused_at IS NOT NULL"
    )
    .fetch_all(pool)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "Could not load held downloads");
        Vec::new()
    })
    .into_iter()
    .collect()
}

pub async fn status_of(pool: &PgPool, id: Uuid) -> Result<Option<String>> {
    Ok(
        sqlx::query_scalar!("SELECT status FROM downloads WHERE id = $1", id)
            .fetch_optional(pool)
            .await?,
    )
}

pub async fn set_choice(pool: &PgPool, id: Uuid, choice: Option<&str>) -> Result<()> {
    sqlx::query!(
        "UPDATE downloads SET pause_state = $2 WHERE id = $1",
        id,
        choice
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn mark(pool: &PgPool, id: Uuid, paused: bool, external_id: Option<&str>) -> Result<()> {
    sqlx::query!(
        r#"UPDATE downloads
           SET paused_at = CASE WHEN $2 THEN NOW() END,
               paused_external_id = CASE WHEN $2 THEN $3 END,
               submission_last_attempt_at = CASE
                   WHEN NOT $2 AND status = 'pending_retry' THEN NULL
                   ELSE submission_last_attempt_at END
           WHERE id = $1"#,
        id,
        paused,
        external_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}
