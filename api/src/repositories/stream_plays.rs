//! Always-on record of plays: one row per title and source, repeat plays folded in.

use serde::Serialize;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::Result;

pub const RETENTION_DAYS: i32 = 90;
/// Kobbler reports when a play starts, never when it ends, so a play counts as going on for
/// this long after its last news.
pub const PLAYING_MINUTES: i32 = 120;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct StreamPlay {
    pub id: Uuid,
    pub fold_key: String,
    pub title: String,
    pub kind: String,
    pub source: String,
    pub provider: Option<String>,
    pub quality: Option<String>,
    pub release_key: Option<String>,
    pub file_id: Option<i32>,
    pub search_id: Option<Uuid>,
    pub options_ranked: Option<i32>,
    pub options_tried: i32,
    pub started_in_ms: Option<i64>,
    pub outcome: String,
    pub reason: Option<String>,
    pub plays: i32,
    pub played_at: Vec<OffsetDateTime>,
    pub play_started_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

pub struct NewPlay<'a> {
    pub fold_key: &'a str,
    pub title: &'a str,
    pub kind: &'a str,
    pub source: &'a str,
    pub provider: Option<&'a str>,
    pub quality: Option<&'a str>,
    pub release_key: Option<&'a str>,
    pub file_id: Option<i32>,
    pub search_id: Option<Uuid>,
    pub options_ranked: Option<i32>,
}

pub async fn latest_for_title(
    pool: &PgPool,
    fold_key: &str,
    source: &str,
) -> Result<Option<StreamPlay>> {
    let row = sqlx::query_as!(
        StreamPlay,
        "SELECT * FROM stream_plays WHERE fold_key = $1 AND source = $2
         ORDER BY updated_at DESC LIMIT 1",
        fold_key,
        source
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn insert(pool: &PgPool, new: &NewPlay<'_>) -> Result<Uuid> {
    let id = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO stream_plays
             (id, fold_key, title, kind, source, provider, quality, release_key, file_id, search_id,
              options_ranked, outcome, played_at, play_started_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'starting', ARRAY[NOW()], NOW())"#,
        id,
        new.fold_key,
        new.title,
        new.kind,
        new.source,
        new.provider,
        new.quality,
        new.release_key,
        new.file_id,
        new.search_id,
        new.options_ranked,
    )
    .execute(pool)
    .await?;
    Ok(id)
}

/// `again` starts a new play of the title; otherwise this is the next option of the same play.
pub async fn restart(pool: &PgPool, id: Uuid, new: &NewPlay<'_>, again: bool) -> Result<()> {
    sqlx::query!(
        r#"UPDATE stream_plays SET
             title = $2, kind = $3, provider = $4, quality = $5, release_key = $6, file_id = $7,
             search_id = COALESCE($8, search_id),
             options_ranked = COALESCE($9, options_ranked),
             options_tried = CASE WHEN $10 THEN 1 ELSE options_tried + 1 END,
             plays = plays + CASE WHEN $10 THEN 1 ELSE 0 END,
             played_at = CASE WHEN $10 THEN played_at || NOW() ELSE played_at END,
             play_started_at = CASE WHEN $10 THEN NOW() ELSE play_started_at END,
             started_in_ms = CASE WHEN $10 THEN NULL ELSE started_in_ms END,
             outcome = 'starting', reason = NULL, updated_at = NOW()
           WHERE id = $1"#,
        id,
        new.title,
        new.kind,
        new.provider,
        new.quality,
        new.release_key,
        new.file_id,
        new.search_id,
        new.options_ranked,
        again,
    )
    .execute(pool)
    .await?;
    super::stream_play_speeds::clear(pool, id).await?;
    Ok(())
}

/// `release_key` fills in a usenet release's key, which only an import gives it.
pub async fn started(pool: &PgPool, id: Uuid, release_key: Option<&str>) -> Result<Option<i64>> {
    let ms = sqlx::query_scalar!(
        r#"UPDATE stream_plays SET
             outcome = 'playing', reason = NULL, updated_at = NOW(),
             release_key = COALESCE($2, release_key),
             started_in_ms = COALESCE(
               started_in_ms,
               (EXTRACT(EPOCH FROM (clock_timestamp() - play_started_at)) * 1000)::BIGINT)
           WHERE id = $1 RETURNING started_in_ms"#,
        id,
        release_key
    )
    .fetch_optional(pool)
    .await?;
    Ok(ms.flatten())
}

pub async fn failed(pool: &PgPool, id: Uuid, reason: &str) -> Result<()> {
    sqlx::query!(
        "UPDATE stream_plays SET outcome = 'failed', reason = $2, updated_at = NOW() WHERE id = $1",
        id,
        reason
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn latest_for_release(pool: &PgPool, release_key: &str) -> Result<Option<Uuid>> {
    let id = sqlx::query_scalar!(
        "SELECT id FROM stream_plays WHERE release_key = $1 AND updated_at > NOW() - INTERVAL '1 day'
         ORDER BY updated_at DESC LIMIT 1",
        release_key
    )
    .fetch_optional(pool)
    .await?;
    Ok(id)
}

pub async fn get(pool: &PgPool, id: Uuid) -> Result<Option<StreamPlay>> {
    let row = sqlx::query_as!(StreamPlay, "SELECT * FROM stream_plays WHERE id = $1", id)
        .fetch_optional(pool)
        .await?;
    Ok(row)
}

pub struct ListFilter<'a> {
    pub before: Option<(OffsetDateTime, Uuid)>,
    pub outcome: Option<&'a str>,
    pub source: Option<&'a str>,
    pub limit: i64,
}

/// `outcome` filters on what the list shows: a play quiet for longer than a film is "played".
pub async fn list(pool: &PgPool, filter: &ListFilter<'_>) -> Result<Vec<StreamPlay>> {
    let (before_at, before_id) = filter.before.unzip();
    let rows = sqlx::query_as!(
        StreamPlay,
        r#"SELECT * FROM stream_plays
           WHERE ($1::timestamptz IS NULL OR (updated_at, id) < ($1, $2))
             AND ($3::text IS NULL OR source = $3)
             AND ($4::text IS NULL OR CASE
                   WHEN outcome = 'failed' THEN 'failed'
                   WHEN outcome IN ('starting', 'playing')
                        AND updated_at > NOW() - make_interval(mins => $6) THEN 'playing'
                   ELSE 'played' END = $4)
           ORDER BY updated_at DESC, id DESC
           LIMIT $5"#,
        before_at,
        before_id,
        filter.source,
        filter.outcome,
        filter.limit,
        PLAYING_MINUTES,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PlayStep {
    pub id: Uuid,
    pub kind: String,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub tone: String,
    pub title: String,
    pub body: String,
}

pub async fn add_step(
    pool: &PgPool,
    play_id: Uuid,
    kind: &str,
    tone: &str,
    title: &str,
    body: &str,
) -> Result<()> {
    sqlx::query!(
        "INSERT INTO stream_play_steps (id, play_id, kind, tone, title, body)
         VALUES ($1, $2, $3, $4, $5, $6)",
        Uuid::now_v7(),
        play_id,
        kind,
        tone,
        title,
        body
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn steps(pool: &PgPool, play_id: Uuid) -> Result<Vec<PlayStep>> {
    let rows = sqlx::query_as!(
        PlayStep,
        "SELECT id, kind, at, tone, title, body FROM stream_play_steps
         WHERE play_id = $1 ORDER BY at, id",
        play_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn prune(pool: &PgPool, days: i32) -> Result<u64> {
    let result = sqlx::query!(
        "DELETE FROM stream_plays WHERE updated_at < NOW() - make_interval(days => $1)",
        days
    )
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}
