//! How fast the usenet engine served each play the user asked for, from the engine's live
//! streams (playback and read-ahead) matched to the play by release key.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::{Map, Value};
use sqlx::PgPool;
use time::OffsetDateTime;
use usenet_proto::{StreamActivity, StreamKind};

use crate::repositories::Result;
use crate::repositories::stream_play_speeds::{self as repo, PlaySpeed};
use crate::repositories::stream_plays;
use crate::services::speed::MAX_ACTIVE_GAP_SECS;

#[derive(Debug, Clone, Serialize)]
pub struct Served {
    pub bytes: i64,
    pub avg_bps: i64,
    pub peak_bps: i64,
}

impl From<&PlaySpeed> for Served {
    fn from(s: &PlaySpeed) -> Self {
        Self {
            bytes: s.bytes,
            avg_bps: s.bytes / i64::from(s.active_seconds.max(1)),
            peak_bps: s.peak_rate_bps,
        }
    }
}

pub async fn record(pool: &PgPool, streams: &[StreamActivity], now: OffsetDateTime) -> Result<()> {
    let mut by_release: HashMap<String, Vec<&StreamActivity>> = HashMap::new();
    for s in streams.iter().filter(|s| s.kind != StreamKind::Preloading) {
        by_release
            .entry(s.release_key.to_lowercase())
            .or_default()
            .push(s);
    }
    for (key, group) in by_release {
        let Some(play_id) = stream_plays::latest_for_release(pool, &key).await? else {
            continue;
        };
        let last = repo::get_many(pool, &[play_id]).await?.remove(&play_id);
        let marks = last
            .as_ref()
            .and_then(|l| l.marks.as_object().cloned())
            .unwrap_or_default();
        let sent = |s: &StreamActivity| i64::try_from(s.sent_bytes).unwrap_or(i64::MAX);
        let bytes: i64 = group
            .iter()
            .map(|s| {
                let before = marks.get(&s.id.to_string()).and_then(Value::as_i64);
                match before {
                    Some(b) if sent(s) >= b => sent(s) - b,
                    _ => sent(s),
                }
            })
            .sum();
        let rate: i64 = group
            .iter()
            .filter_map(|s| s.speed_bps)
            .map(|b| i64::try_from(b).unwrap_or(i64::MAX))
            .sum();
        let secs = match &last {
            _ if bytes == 0 => 0,
            Some(l) => (now - l.sampled_at)
                .whole_seconds()
                .clamp(1, MAX_ACTIVE_GAP_SECS),
            None if rate > 0 => (bytes / rate).clamp(1, MAX_ACTIVE_GAP_SECS),
            None => 1,
        };
        let marks: Map<String, Value> = group
            .iter()
            .map(|s| (s.id.to_string(), Value::from(sent(s))))
            .collect();
        repo::save(
            pool,
            &PlaySpeed {
                play_id,
                bytes: last.as_ref().map_or(0, |l| l.bytes) + bytes,
                active_seconds: last.as_ref().map_or(0, |l| l.active_seconds)
                    + i32::try_from(secs).unwrap_or(i32::MAX),
                peak_rate_bps: last.as_ref().map_or(0, |l| l.peak_rate_bps).max(rate),
                marks: Value::Object(marks),
                sampled_at: now,
            },
        )
        .await?;
    }
    Ok(())
}
