//! Reads behind the downloads list, the download story and Home.

use super::super::Result;
use sqlx::{Executor, Postgres};
use time::OffsetDateTime;
use uuid::Uuid;

/// Copies of one release for one want grabbed this close together count as repeats.
pub const REPEAT_WINDOW_HOURS: i32 = 12;

#[derive(Debug, Clone)]
pub struct Facts {
    pub id: Uuid,
    pub name: String,
    pub status: String,
    pub protocol: String,
    pub media_kind: Option<String>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub started_at: Option<OffsetDateTime>,
    pub finished_at: Option<OffsetDateTime>,
    pub avg_rate_bps: Option<i64>,
    pub peak_rate_bps: Option<i64>,
    pub bytes_total: Option<i64>,
    pub progress: Option<f64>,
    pub error: Option<String>,
    pub callback_url: String,
    pub callback_sent_at: Option<OffsetDateTime>,
    pub callback_error: Option<String>,
    pub import_confirmed_at: Option<OffsetDateTime>,
    pub pause_state: Option<String>,
    pub paused_at: Option<OffsetDateTime>,
    pub release_payload: Option<serde_json::Value>,
    pub release_interpretation_json: Option<serde_json::Value>,
    pub client_data: Option<serde_json::Value>,
    pub provider_shares: Option<serde_json::Value>,
    pub files_json: Option<serde_json::Value>,
    pub source: String,
    pub quality_profile_name: Option<String>,
    pub client_type: Option<String>,
    pub client_name: Option<String>,
    pub watch_pattern_id: Option<Uuid>,
    pub want_title: Option<String>,
    pub want_source: Option<String>,
    pub match_score: Option<f64>,
    pub quality_score: Option<f64>,
    pub upgrade_until: Option<OffsetDateTime>,
    pub upgrade_of: Option<Uuid>,
    pub replaced_by: Option<Uuid>,
    pub repeat_latest: Option<Uuid>,
    pub repeat_count: i64,
    pub turned_down: bool,
    pub researched: bool,
}

pub async fn facts<'e, E>(exec: E, ids: &[Uuid]) -> Result<Vec<Facts>>
where
    E: Executor<'e, Database = Postgres>,
{
    let rows = sqlx::query_as!(
        Facts,
        r#"
        SELECT d.id AS "id!", d.name AS "name!", d.status AS "status!",
               d.protocol AS "protocol!", d.media_kind,
               d.created_at AS "created_at!", d.updated_at AS "updated_at!",
               d.started_at, d.finished_at, d.avg_rate_bps, d.peak_rate_bps, d.bytes_total,
               d.progress, d.error, d.callback_url AS "callback_url!", d.callback_sent_at,
               d.callback_error, d.import_confirmed_at, d.pause_state, d.paused_at, d.release_payload,
               d.release_interpretation_json, d.client_data, d.provider_shares, d.files_json,
               d.source AS "source!",
               qp.name AS "quality_profile_name?",
               dc.client_type AS "client_type?",
               dc.name AS "client_name?",
               wm.watch_pattern_id AS "watch_pattern_id?",
               COALESCE(wp.metadata->>'title', wp.patterns[1]) AS "want_title?",
               wp.source_system AS "want_source?",
               wm.match_score AS "match_score?",
               wm.quality_score AS "quality_score?",
               wp.upgrade_until AS "upgrade_until?",
               NULLIF(wm.release_data->>'replaces_download_id', '')::uuid AS "upgrade_of?",
               rb.id AS "replaced_by?",
               rep.latest AS "repeat_latest?",
               rep.copies AS "repeat_count!",
               EXISTS (
                   SELECT 1 FROM download_events e
                   WHERE e.download_id = d.id
                     AND e.event_type IN ('import_failed', 'import_retry_exhausted')
               ) AS "turned_down!",
               EXISTS (
                   SELECT 1 FROM download_events e
                   WHERE e.download_id = d.id AND e.event_type = 'research_triggered'
               ) AS "researched!"
        FROM downloads d
        LEFT JOIN quality_profiles qp ON qp.id = d.quality_profile_id
        LEFT JOIN download_clients dc ON dc.id = d.download_client_id
        LEFT JOIN LATERAL (
            SELECT m.watch_pattern_id, m.match_score, m.quality_score, m.release_data
            FROM watch_matches m WHERE m.download_id = d.id
            ORDER BY m.created_at DESC LIMIT 1
        ) wm ON true
        LEFT JOIN watch_patterns wp ON wp.id = wm.watch_pattern_id
        LEFT JOIN LATERAL (
            SELECT n.id FROM watch_matches m
            JOIN downloads n ON n.id = m.download_id
            WHERE m.release_data->>'replaces_download_id' = d.id::text
              AND n.import_confirmed_at IS NOT NULL
            ORDER BY n.created_at DESC LIMIT 1
        ) rb ON true
        LEFT JOIN LATERAL (
            SELECT COUNT(*) AS copies,
                   (array_agg(o.id ORDER BY o.created_at DESC, o.id DESC))[1] AS latest
            FROM downloads o
            WHERE o.name = d.name
              AND NOT o.hidden
              AND o.status <> 'cancelled'
              AND o.created_at BETWEEN d.created_at - make_interval(hours => $2)
                                   AND d.created_at + make_interval(hours => $2)
              AND (
                  SELECT m.watch_pattern_id FROM watch_matches m
                  WHERE m.download_id = o.id ORDER BY m.created_at DESC LIMIT 1
              ) IS NOT DISTINCT FROM wm.watch_pattern_id
        ) rep ON true
        WHERE d.id = ANY($1)
        "#,
        ids,
        REPEAT_WINDOW_HOURS,
    )
    .fetch_all(exec)
    .await?;
    Ok(rows)
}

#[derive(Debug, Clone)]
pub struct Pick {
    pub session_id: Uuid,
    pub trigger_type: String,
    pub considered: i64,
    pub rank: i64,
    pub best_total: Option<f64>,
}

/// The search that picked this download, when the search log recorded it.
pub async fn pick<'e, E>(exec: E, download_id: Uuid) -> Result<Option<Pick>>
where
    E: Executor<'e, Database = Postgres>,
{
    let row = sqlx::query_as!(
        Pick,
        r#"
        SELECT s.id AS session_id, s.trigger_type,
               (SELECT COUNT(*) FROM decision_log_releases r
                WHERE r.session_id = s.id AND r.decision <> 'rejected_no_match') AS "considered!",
               1 + (SELECT COUNT(*) FROM decision_log_releases r
                    WHERE r.session_id = s.id
                      AND r.decision IN ('candidate', 'best')
                      AND r.total_score > COALESCE(best.total_score, 'Infinity'::float8)) AS "rank!",
               best.total_score AS "best_total?"
        FROM decision_log_sessions s
        LEFT JOIN LATERAL (
            SELECT r.total_score FROM decision_log_releases r
            WHERE r.session_id = s.id AND r.is_best LIMIT 1
        ) best ON true
        WHERE s.download_id = $1
        ORDER BY s.created_at DESC
        LIMIT 1
        "#,
        download_id,
    )
    .fetch_optional(exec)
    .await?;
    Ok(row)
}

/// Other downloads for the same want, newest first.
pub async fn same_want<'e, E>(
    exec: E,
    watch_pattern_id: Uuid,
    except: Uuid,
    limit: i64,
) -> Result<Vec<Uuid>>
where
    E: Executor<'e, Database = Postgres>,
{
    let ids = sqlx::query_scalar!(
        r#"
        SELECT d.id FROM downloads d
        WHERE d.id <> $2 AND NOT d.hidden
          AND EXISTS (SELECT 1 FROM watch_matches m
                      WHERE m.download_id = d.id AND m.watch_pattern_id = $1)
        ORDER BY d.created_at DESC
        LIMIT $3
        "#,
        watch_pattern_id,
        except,
        limit,
    )
    .fetch_all(exec)
    .await?;
    Ok(ids)
}

/// Usenet account names by kobload server id, for "from Newsgroup Ninja (82%)".
pub async fn usenet_server_names<'e, E>(exec: E) -> Result<Vec<(Uuid, String)>>
where
    E: Executor<'e, Database = Postgres>,
{
    let rows = sqlx::query!("SELECT id, name FROM usenet_servers")
        .fetch_all(exec)
        .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.name)).collect())
}

/// Downloads, newest first, whose last change is at or after `since` and that have ended.
pub async fn ended_since<'e, E>(exec: E, since: OffsetDateTime, limit: i64) -> Result<Vec<Uuid>>
where
    E: Executor<'e, Database = Postgres>,
{
    let ids = sqlx::query_scalar!(
        r#"
        SELECT id FROM downloads
        WHERE NOT hidden
          AND status IN ('completed', 'failed')
          AND COALESCE(finished_at, updated_at) >= $1
        ORDER BY COALESCE(finished_at, updated_at) DESC
        LIMIT $2
        "#,
        since,
        limit,
    )
    .fetch_all(exec)
    .await?;
    Ok(ids)
}

/// Active and waiting downloads, oldest first.
pub async fn in_flight<'e, E>(exec: E) -> Result<Vec<Uuid>>
where
    E: Executor<'e, Database = Postgres>,
{
    let ids = sqlx::query_scalar!(
        r#"
        SELECT id FROM downloads
        WHERE NOT hidden
          AND status IN ('submitting', 'queued', 'downloading', 'pending_retry')
        ORDER BY created_at
        LIMIT 50
        "#,
    )
    .fetch_all(exec)
    .await?;
    Ok(ids)
}

#[derive(Debug, Clone)]
pub struct DayCount {
    pub day: time::Date,
    pub finished: i64,
    pub failed: i64,
}

pub async fn day_counts<'e, E>(exec: E, since: time::Date) -> Result<Vec<DayCount>>
where
    E: Executor<'e, Database = Postgres>,
{
    let rows = sqlx::query_as!(
        DayCount,
        r#"
        SELECT (COALESCE(finished_at, updated_at) AT TIME ZONE 'UTC')::date AS "day!",
               COUNT(*) FILTER (WHERE status = 'completed') AS "finished!",
               COUNT(*) FILTER (WHERE status = 'failed') AS "failed!"
        FROM downloads
        WHERE status IN ('completed', 'failed')
          AND (COALESCE(finished_at, updated_at) AT TIME ZONE 'UTC')::date >= $1
        GROUP BY 1
        ORDER BY 1
        "#,
        since,
    )
    .fetch_all(exec)
    .await?;
    Ok(rows)
}

/// When Kobbler last answered kobload, and whether its latest answer was an error.
pub async fn kobbler_last_heard<'e, E>(exec: E) -> Result<Option<(OffsetDateTime, bool)>>
where
    E: Executor<'e, Database = Postgres>,
{
    let row = sqlx::query!(
        r#"
        SELECT created_at, event_type FROM download_events
        WHERE event_type IN ('callback_sent', 'callback_failed', 'import_confirmed', 'import_failed')
        ORDER BY created_at DESC LIMIT 1
        "#,
    )
    .fetch_optional(exec)
    .await?;
    Ok(row.map(|r| (r.created_at, r.event_type == "callback_failed")))
}

#[derive(Debug, Clone)]
pub struct SourceCounts {
    pub enabled: i64,
    pub total: i64,
    pub failing: i64,
}

pub async fn source_counts<'e, E>(exec: E) -> Result<SourceCounts>
where
    E: Executor<'e, Database = Postgres>,
{
    let row = sqlx::query_as!(
        SourceCounts,
        r#"
        SELECT COUNT(*) FILTER (WHERE enabled) AS "enabled!",
               COUNT(*) AS "total!",
               COUNT(*) FILTER (WHERE enabled AND (consecutive_failures > 2 OR auth_failed_at IS NOT NULL)) AS "failing!"
        FROM indexer_sources
        "#,
    )
    .fetch_one(exec)
    .await?;
    Ok(row)
}

#[derive(Debug, Clone)]
pub struct DebridAccount {
    pub name: String,
    pub premium: Option<bool>,
    pub expires_at: Option<OffsetDateTime>,
    pub error: Option<String>,
}

pub async fn debrid_accounts<'e, E>(exec: E) -> Result<Vec<DebridAccount>>
where
    E: Executor<'e, Database = Postgres>,
{
    let rows = sqlx::query_as!(
        DebridAccount,
        r#"
        SELECT name, account_premium AS premium, account_expires_at AS expires_at,
               account_error AS error
        FROM debrid_providers
        WHERE enabled AND provider_type <> 'usenet'
        ORDER BY priority, name
        "#,
    )
    .fetch_all(exec)
    .await?;
    Ok(rows)
}

pub async fn has_event<'e, E>(exec: E, download_id: Uuid, event_type: &str) -> Result<bool>
where
    E: Executor<'e, Database = Postgres>,
{
    let found = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM download_events WHERE download_id = $1 AND event_type = $2) AS "found!""#,
        download_id,
        event_type,
    )
    .fetch_one(exec)
    .await?;
    Ok(found)
}

#[derive(Debug, Clone)]
pub struct PlayingStream {
    pub title: String,
    pub kind: String,
    pub source: String,
}

/// Plays Kobbler has going now (the always-on play record).
pub async fn playing_streams<'e, E>(exec: E) -> Result<Vec<PlayingStream>>
where
    E: Executor<'e, Database = Postgres>,
{
    let rows = sqlx::query_as!(
        PlayingStream,
        r#"
        SELECT title, kind, source FROM stream_plays
        WHERE outcome = 'playing' AND updated_at > NOW() - INTERVAL '6 hours'
        ORDER BY updated_at DESC
        LIMIT 5
        "#,
    )
    .fetch_all(exec)
    .await?;
    Ok(rows)
}

pub async fn want_titles<'e, E>(exec: E, ids: &[Uuid]) -> Result<Vec<(Uuid, String)>>
where
    E: Executor<'e, Database = Postgres>,
{
    let rows = sqlx::query!(
        r#"SELECT id, COALESCE(metadata->>'title', patterns[1]) AS "title?"
           FROM watch_patterns WHERE id = ANY($1)"#,
        ids,
    )
    .fetch_all(exec)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|r| Some((r.id, r.title?)))
        .collect())
}
