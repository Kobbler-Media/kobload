//! Per-download speed samples and timing.

use super::super::Result;
use sqlx::{Executor, Postgres};
use time::OffsetDateTime;
use uuid::Uuid;

pub const MAX_KEPT_SAMPLES: i64 = 120;

#[derive(Debug, Clone, Copy)]
pub struct Sample {
    pub at: OffsetDateTime,
    pub bytes_done: i64,
    pub rate_bps: i64,
}

#[derive(Debug, Clone)]
pub struct Timing {
    pub created_at: OffsetDateTime,
    pub started_at: Option<OffsetDateTime>,
    pub finished_at: Option<OffsetDateTime>,
    pub avg_rate_bps: Option<i64>,
    pub peak_rate_bps: Option<i64>,
    pub bytes_total: Option<i64>,
}

pub async fn last_sample<'e, E>(exec: E, download_id: Uuid) -> Result<Option<Sample>>
where
    E: Executor<'e, Database = Postgres>,
{
    let row = sqlx::query_as!(
        Sample,
        "SELECT at, bytes_done, rate_bps FROM download_samples WHERE download_id = $1 ORDER BY at DESC LIMIT 1",
        download_id,
    )
    .fetch_optional(exec)
    .await?;
    Ok(row)
}

pub async fn insert_sample<'e, E>(exec: E, download_id: Uuid, sample: Sample) -> Result<()>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query!(
        r#"INSERT INTO download_samples (download_id, at, bytes_done, rate_bps)
           VALUES ($1, $2, $3, $4)
           ON CONFLICT (download_id, at) DO NOTHING"#,
        download_id,
        sample.at,
        sample.bytes_done,
        sample.rate_bps,
    )
    .execute(exec)
    .await?;
    Ok(())
}

pub async fn samples<'e, E>(exec: E, download_id: Uuid) -> Result<Vec<Sample>>
where
    E: Executor<'e, Database = Postgres>,
{
    let rows = sqlx::query_as!(
        Sample,
        "SELECT at, bytes_done, rate_bps FROM download_samples WHERE download_id = $1 ORDER BY at",
        download_id,
    )
    .fetch_all(exec)
    .await?;
    Ok(rows)
}

/// Each download's samples, oldest first, for list sparklines.
pub async fn samples_for<'e, E>(exec: E, ids: &[Uuid]) -> Result<Vec<(Uuid, Sample)>>
where
    E: Executor<'e, Database = Postgres>,
{
    let rows = sqlx::query!(
        "SELECT download_id, at, bytes_done, rate_bps FROM download_samples WHERE download_id = ANY($1) ORDER BY download_id, at",
        ids,
    )
    .fetch_all(exec)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.download_id,
                Sample {
                    at: r.at,
                    bytes_done: r.bytes_done,
                    rate_bps: r.rate_bps,
                },
            )
        })
        .collect())
}

/// Keeps at most `MAX_KEPT_SAMPLES` evenly spaced samples, always the first and last.
pub async fn thin_samples<'e, E>(exec: E, download_id: Uuid) -> Result<u64>
where
    E: Executor<'e, Database = Postgres>,
{
    let result = sqlx::query!(
        r#"
        WITH ranked AS (
            SELECT at,
                   row_number() OVER (ORDER BY at) - 1 AS i,
                   count(*) OVER () AS n
            FROM download_samples WHERE download_id = $1
        )
        DELETE FROM download_samples s
        USING ranked r
        WHERE s.download_id = $1 AND s.at = r.at
          AND r.n > $2
          AND r.i <> r.n - 1
          AND (r.i * ($2 - 2)) / (r.n - 1) = ((r.i - 1) * ($2 - 2)) / (r.n - 1)
          AND r.i > 0
        "#,
        download_id,
        MAX_KEPT_SAMPLES,
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected())
}

/// Active downloads on the built-in usenet engine, with the engine's job id.
pub async fn active_engine_jobs<'e, E>(exec: E) -> Result<Vec<(Uuid, String)>>
where
    E: Executor<'e, Database = Postgres>,
{
    let rows = sqlx::query!(
        r#"SELECT d.id, d.external_id AS "external_id!"
           FROM downloads d
           JOIN download_clients dc ON dc.id = d.download_client_id
           WHERE d.status IN ('queued', 'downloading')
             AND dc.client_type = 'usenet'
             AND d.external_id IS NOT NULL"#,
    )
    .fetch_all(exec)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.external_id)).collect())
}

pub async fn timing<'e, E>(exec: E, download_id: Uuid) -> Result<Option<Timing>>
where
    E: Executor<'e, Database = Postgres>,
{
    let row = sqlx::query_as!(
        Timing,
        r#"SELECT created_at, started_at, finished_at, avg_rate_bps, peak_rate_bps, bytes_total
           FROM downloads WHERE id = $1"#,
        download_id,
    )
    .fetch_optional(exec)
    .await?;
    Ok(row)
}

/// Records progress seen while active: the start (never before the download was created),
/// the fastest rate and the size once the client knows it.
pub async fn note_progress<'e, E>(
    exec: E,
    download_id: Uuid,
    started_at: OffsetDateTime,
    rate_bps: i64,
    bytes_total: Option<i64>,
) -> Result<()>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query!(
        r#"UPDATE downloads
           SET started_at = COALESCE(started_at, GREATEST($2, created_at)),
               peak_rate_bps = GREATEST(COALESCE(peak_rate_bps, 0), $3),
               bytes_total = COALESCE($4, bytes_total)
           WHERE id = $1"#,
        download_id,
        started_at,
        rate_bps,
        bytes_total,
    )
    .execute(exec)
    .await?;
    Ok(())
}

pub struct Finish {
    pub finished_at: OffsetDateTime,
    pub started_at: OffsetDateTime,
    pub avg_rate_bps: Option<i64>,
    pub bytes_total: Option<i64>,
    pub provider_shares: Option<serde_json::Value>,
}

/// `false` when the download had already finished, so a finish is counted once.
pub async fn finish<'e, E>(exec: E, download_id: Uuid, finish: &Finish) -> Result<bool>
where
    E: Executor<'e, Database = Postgres>,
{
    let result = sqlx::query!(
        r#"UPDATE downloads
           SET finished_at = $2,
               started_at = COALESCE(started_at, GREATEST($3, created_at)),
               avg_rate_bps = $4::bigint,
               peak_rate_bps = GREATEST(COALESCE(peak_rate_bps, 0), COALESCE($4::bigint, 0)),
               bytes_total = COALESCE($5, bytes_total),
               provider_shares = COALESCE($6, provider_shares)
           WHERE id = $1 AND finished_at IS NULL"#,
        download_id,
        finish.finished_at,
        finish.started_at,
        finish.avg_rate_bps,
        finish.bytes_total,
        finish.provider_shares,
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected() > 0)
}
