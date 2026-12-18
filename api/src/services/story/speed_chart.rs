//! A speed series over a range, from per-minute rollups: average while active, fastest, time
//! active and an evenly spread curve.

use serde::Serialize;
use time::{Duration, OffsetDateTime, Time};

use super::overview::Range;
use crate::repositories::downloads::throughput::MinuteRow;

const CURVE_POINTS: i64 = 48;

#[derive(Debug, Clone, Serialize)]
pub struct SpeedSeries {
    pub avg_bps: i64,
    pub peak_bps: i64,
    pub active_minutes: i64,
    pub curve: Vec<i64>,
}

pub fn range_start(range: Range, now: OffsetDateTime) -> OffsetDateTime {
    match range {
        Range::Today => now.replace_time(Time::MIDNIGHT),
        Range::Week => now - Duration::days(7),
        Range::Month => now - Duration::days(30),
    }
}

pub fn series(minutes: &[MinuteRow], since: OffsetDateTime, now: OffsetDateTime) -> SpeedSeries {
    let bytes: i64 = minutes.iter().map(|m| m.bytes).sum();
    let active: i64 = minutes.iter().map(|m| i64::from(m.active_seconds)).sum();
    let peak = minutes.iter().map(|m| m.peak_rate_bps).max().unwrap_or(0);
    let span = (now - since).whole_seconds().max(1);
    let mut buckets = vec![(0i64, 0i64); CURVE_POINTS as usize];
    for m in minutes {
        let offset = (m.minute - since).whole_seconds().clamp(0, span - 1);
        let i = (offset * CURVE_POINTS / span) as usize;
        buckets[i].0 += m.bytes;
        buckets[i].1 += i64::from(m.active_seconds);
    }
    let avg = if active > 0 { bytes / active } else { 0 };
    SpeedSeries {
        avg_bps: avg,
        peak_bps: peak.max(avg),
        active_minutes: active / 60,
        curve: buckets
            .into_iter()
            .map(|(b, s)| if s > 0 { b / s } else { 0 })
            .collect(),
    }
}
