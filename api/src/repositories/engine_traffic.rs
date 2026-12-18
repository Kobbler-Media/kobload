//! The usenet engine's traffic: per minute and purpose for speed charts (30 days), per account
//! and day for usage (forever), and the counters last seen.

use sqlx::{Executor, PgPool, Postgres};
use time::{Date, OffsetDateTime};

use super::Result;
use super::downloads::throughput::MinuteRow;

pub const MINUTES_KEPT_DAYS: i32 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Download,
    Stream,
    Background,
}

impl Purpose {
    pub const ALL: [Self; 3] = [Self::Download, Self::Stream, Self::Background];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Download => "download",
            Self::Stream => "stream",
            Self::Background => "background",
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Mark {
    pub server_id: String,
    pub engine_started_at: i64,
    pub download_bytes: i64,
    pub stream_bytes: i64,
    pub background_bytes: i64,
    pub at: OffsetDateTime,
}

impl Mark {
    pub const fn bytes(&self, purpose: Purpose) -> i64 {
        match purpose {
            Purpose::Download => self.download_bytes,
            Purpose::Stream => self.stream_bytes,
            Purpose::Background => self.background_bytes,
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AccountBytes {
    pub server_id: String,
    pub kind: String,
    pub bytes: i64,
}

pub async fn marks(pool: &PgPool) -> Result<Vec<Mark>> {
    Ok(
        sqlx::query_as::<_, Mark>("SELECT * FROM engine_traffic_marks")
            .fetch_all(pool)
            .await?,
    )
}

pub async fn save_mark<'e, E>(exec: E, mark: &Mark) -> Result<()>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query(
        "INSERT INTO engine_traffic_marks
           (server_id, engine_started_at, download_bytes, stream_bytes, background_bytes, at)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (server_id) DO UPDATE SET
           engine_started_at = EXCLUDED.engine_started_at,
           download_bytes = EXCLUDED.download_bytes,
           stream_bytes = EXCLUDED.stream_bytes,
           background_bytes = EXCLUDED.background_bytes,
           at = EXCLUDED.at",
    )
    .bind(&mark.server_id)
    .bind(mark.engine_started_at)
    .bind(mark.download_bytes)
    .bind(mark.stream_bytes)
    .bind(mark.background_bytes)
    .bind(mark.at)
    .execute(exec)
    .await?;
    Ok(())
}

pub async fn add_minute<'e, E>(
    exec: E,
    at: OffsetDateTime,
    purpose: Purpose,
    bytes: i64,
    active_seconds: i32,
    rate_bps: i64,
) -> Result<()>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query(
        "INSERT INTO engine_traffic_minutes (minute, kind, bytes, active_seconds, peak_rate_bps)
         VALUES (date_trunc('minute', $1::timestamptz), $2, $3, $4, $5)
         ON CONFLICT (minute, kind) DO UPDATE SET
           bytes = engine_traffic_minutes.bytes + EXCLUDED.bytes,
           active_seconds = LEAST(60, engine_traffic_minutes.active_seconds + EXCLUDED.active_seconds),
           peak_rate_bps = GREATEST(engine_traffic_minutes.peak_rate_bps, EXCLUDED.peak_rate_bps)",
    )
    .bind(at)
    .bind(purpose.as_str())
    .bind(bytes)
    .bind(active_seconds)
    .bind(rate_bps)
    .execute(exec)
    .await?;
    Ok(())
}

pub async fn add_day<'e, E>(
    exec: E,
    at: OffsetDateTime,
    server_id: &str,
    purpose: Purpose,
    bytes: i64,
) -> Result<()>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query(
        "INSERT INTO engine_traffic_days (day, server_id, kind, bytes)
         VALUES (($1::timestamptz AT TIME ZONE 'UTC')::date, $2, $3, $4)
         ON CONFLICT (day, server_id, kind) DO UPDATE SET
           bytes = engine_traffic_days.bytes + EXCLUDED.bytes",
    )
    .bind(at)
    .bind(server_id)
    .bind(purpose.as_str())
    .bind(bytes)
    .execute(exec)
    .await?;
    Ok(())
}

pub async fn minutes_since(
    pool: &PgPool,
    purpose: Purpose,
    since: OffsetDateTime,
) -> Result<Vec<MinuteRow>> {
    let rows: Vec<(OffsetDateTime, i64, i32, i64)> = sqlx::query_as(
        "SELECT minute, bytes, active_seconds, peak_rate_bps FROM engine_traffic_minutes
         WHERE kind = $1 AND minute >= $2 ORDER BY minute",
    )
    .bind(purpose.as_str())
    .bind(since)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(minute, bytes, active_seconds, peak_rate_bps)| MinuteRow {
            minute,
            bytes,
            active_seconds,
            peak_rate_bps,
        })
        .collect())
}

pub async fn account_bytes_since(pool: &PgPool, since: Date) -> Result<Vec<AccountBytes>> {
    Ok(sqlx::query_as::<_, AccountBytes>(
        "SELECT server_id, kind, SUM(bytes)::BIGINT AS bytes FROM engine_traffic_days
         WHERE day >= $1 GROUP BY server_id, kind",
    )
    .bind(since)
    .fetch_all(pool)
    .await?)
}

/// Bytes streamed per day, every account together.
pub async fn streamed_days_since(pool: &PgPool, since: Date) -> Result<Vec<(Date, i64)>> {
    Ok(sqlx::query_as(
        "SELECT day, SUM(bytes)::BIGINT FROM engine_traffic_days
         WHERE kind = 'stream' AND day >= $1 GROUP BY day",
    )
    .bind(since)
    .fetch_all(pool)
    .await?)
}

pub async fn prune_minutes(pool: &PgPool) -> Result<u64> {
    let result = sqlx::query(
        "DELETE FROM engine_traffic_minutes WHERE minute < NOW() - make_interval(days => $1)",
    )
    .bind(MINUTES_KEPT_DAYS)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}
