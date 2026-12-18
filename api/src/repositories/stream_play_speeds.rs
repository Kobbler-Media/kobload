//! How fast the usenet engine served each play, accumulated from its per-stream byte counts.

use std::collections::HashMap;

use serde_json::Value;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::Result;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PlaySpeed {
    pub play_id: Uuid,
    pub bytes: i64,
    pub active_seconds: i32,
    pub peak_rate_bps: i64,
    pub marks: Value,
    pub sampled_at: OffsetDateTime,
}

pub async fn get_many(pool: &PgPool, ids: &[Uuid]) -> Result<HashMap<Uuid, PlaySpeed>> {
    let rows =
        sqlx::query_as::<_, PlaySpeed>("SELECT * FROM stream_play_speeds WHERE play_id = ANY($1)")
            .bind(ids)
            .fetch_all(pool)
            .await?;
    Ok(rows.into_iter().map(|r| (r.play_id, r)).collect())
}

pub async fn save(pool: &PgPool, speed: &PlaySpeed) -> Result<()> {
    sqlx::query(
        "INSERT INTO stream_play_speeds (play_id, bytes, active_seconds, peak_rate_bps, marks, sampled_at)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (play_id) DO UPDATE SET
           bytes = EXCLUDED.bytes, active_seconds = EXCLUDED.active_seconds,
           peak_rate_bps = EXCLUDED.peak_rate_bps, marks = EXCLUDED.marks,
           sampled_at = EXCLUDED.sampled_at",
    )
    .bind(speed.play_id)
    .bind(speed.bytes)
    .bind(speed.active_seconds)
    .bind(speed.peak_rate_bps)
    .bind(&speed.marks)
    .bind(speed.sampled_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn clear(pool: &PgPool, play_id: Uuid) -> Result<()> {
    sqlx::query("DELETE FROM stream_play_speeds WHERE play_id = $1")
        .bind(play_id)
        .execute(pool)
        .await?;
    Ok(())
}
