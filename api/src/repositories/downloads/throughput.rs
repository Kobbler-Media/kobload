//! Whole-system throughput rollups: per minute for 30 days, per day forever.

use super::super::Result;
use sqlx::{Executor, Postgres};
use time::{Date, OffsetDateTime};

pub const MINUTES_KEPT_DAYS: i32 = 30;

#[derive(Debug, Clone)]
pub struct MinuteRow {
    pub minute: OffsetDateTime,
    pub bytes: i64,
    pub active_seconds: i32,
    pub peak_rate_bps: i64,
}

#[derive(Debug, Clone)]
pub struct DayRow {
    pub day: Date,
    pub bytes: i64,
}

pub async fn add<'e, E>(
    exec: E,
    at: OffsetDateTime,
    bytes: i64,
    active_seconds: i32,
    rate_bps: i64,
) -> Result<()>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query!(
        r#"
        WITH m AS (
            INSERT INTO throughput_minutes (minute, bytes, active_seconds, peak_rate_bps)
            VALUES (date_trunc('minute', $1::timestamptz), $2, $3, $4)
            ON CONFLICT (minute) DO UPDATE
                SET bytes = throughput_minutes.bytes + EXCLUDED.bytes,
                    active_seconds = LEAST(60, throughput_minutes.active_seconds + EXCLUDED.active_seconds),
                    peak_rate_bps = GREATEST(throughput_minutes.peak_rate_bps, EXCLUDED.peak_rate_bps)
        )
        INSERT INTO throughput_days (day, bytes, active_seconds)
        VALUES (($1::timestamptz AT TIME ZONE 'UTC')::date, $2, $3)
        ON CONFLICT (day) DO UPDATE
            SET bytes = throughput_days.bytes + EXCLUDED.bytes,
                active_seconds = throughput_days.active_seconds + EXCLUDED.active_seconds
        "#,
        at,
        bytes,
        active_seconds,
        rate_bps,
    )
    .execute(exec)
    .await?;
    Ok(())
}

pub async fn prune_minutes<'e, E>(exec: E) -> Result<u64>
where
    E: Executor<'e, Database = Postgres>,
{
    let result = sqlx::query!(
        "DELETE FROM throughput_minutes WHERE minute < NOW() - make_interval(days => $1)",
        MINUTES_KEPT_DAYS,
    )
    .execute(exec)
    .await?;
    Ok(result.rows_affected())
}

pub async fn minutes_since<'e, E>(exec: E, since: OffsetDateTime) -> Result<Vec<MinuteRow>>
where
    E: Executor<'e, Database = Postgres>,
{
    let rows = sqlx::query_as!(
        MinuteRow,
        "SELECT minute, bytes, active_seconds, peak_rate_bps FROM throughput_minutes WHERE minute >= $1 ORDER BY minute",
        since,
    )
    .fetch_all(exec)
    .await?;
    Ok(rows)
}

pub async fn days_since<'e, E>(exec: E, since: Date) -> Result<Vec<DayRow>>
where
    E: Executor<'e, Database = Postgres>,
{
    let rows = sqlx::query_as!(
        DayRow,
        "SELECT day, bytes FROM throughput_days WHERE day >= $1 ORDER BY day",
        since,
    )
    .fetch_all(exec)
    .await?;
    Ok(rows)
}
