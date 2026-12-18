//! Turns the usenet engine's since-start byte counters into a lasting record: per purpose and
//! minute for the speed charts, per account and day for usage.

use std::collections::HashMap;

use sqlx::PgPool;
use time::OffsetDateTime;
use usenet_proto::{EngineStatus, ProviderTraffic};

use crate::repositories::Result;
use crate::repositories::engine_traffic::{self as repo, Mark, Purpose};

use super::speed::MAX_ACTIVE_GAP_SECS;

fn counters(t: &ProviderTraffic, purpose: Purpose) -> i64 {
    let bytes = match purpose {
        Purpose::Download => t.download_bytes,
        Purpose::Stream => t.stream_bytes,
        Purpose::Background => t.background_bytes,
    };
    i64::try_from(bytes).unwrap_or(i64::MAX)
}

pub async fn record(pool: &PgPool, status: &EngineStatus, now: OffsetDateTime) -> Result<()> {
    let marks: HashMap<String, Mark> = repo::marks(pool)
        .await?
        .into_iter()
        .map(|m| (m.server_id.clone(), m))
        .collect();
    let engine_start = OffsetDateTime::from_unix_timestamp(status.started_at).unwrap_or(now);
    let mut tx = pool.begin().await?;
    let mut moved: HashMap<&'static str, (i64, f64)> = HashMap::new();
    for t in &status.traffic {
        // With no mark, the counters hold traffic from before anything was recorded.
        if let Some(mark) = marks.get(&t.server_id) {
            let same_run = mark.engine_started_at == status.started_at;
            let since = if same_run { mark.at } else { engine_start };
            let secs = (now - since).as_seconds_f64().max(0.0);
            for purpose in Purpose::ALL {
                let now_bytes = counters(t, purpose);
                let before = mark.bytes(purpose);
                let delta = if same_run && now_bytes >= before {
                    now_bytes - before
                } else {
                    now_bytes
                };
                if delta > 0 {
                    repo::add_day(&mut *tx, now, &t.server_id, purpose, delta).await?;
                    let entry = moved.entry(purpose.as_str()).or_default();
                    entry.0 += delta;
                    entry.1 = entry.1.max(secs);
                }
            }
        }
        repo::save_mark(
            &mut *tx,
            &Mark {
                server_id: t.server_id.clone(),
                engine_started_at: status.started_at,
                download_bytes: counters(t, Purpose::Download),
                stream_bytes: counters(t, Purpose::Stream),
                background_bytes: counters(t, Purpose::Background),
                at: now,
            },
        )
        .await?;
    }
    for purpose in Purpose::ALL {
        let Some((bytes, secs)) = moved.get(purpose.as_str()).copied() else {
            continue;
        };
        let active = secs.clamp(1.0, MAX_ACTIVE_GAP_SECS as f64);
        // A long gap (kobload was away) says nothing about the top speed.
        let rate = if secs <= MAX_ACTIVE_GAP_SECS as f64 {
            (bytes as f64 / active) as i64
        } else {
            0
        };
        repo::add_minute(&mut *tx, now, purpose, bytes, active as i32, rate).await?;
    }
    tx.commit().await?;
    Ok(())
}
