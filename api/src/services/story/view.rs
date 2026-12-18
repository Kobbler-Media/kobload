//! The extra fields every download row and the download page carry.

use std::collections::HashMap;

use serde::Serialize;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::describe::{self, Replaced};
use super::format;
use super::types::{Kind, Note, Pill};
use crate::repositories::Result;
use crate::repositories::downloads::history::{self, Sample};
use crate::repositories::downloads::story::{self as story_repo, Facts};

const SPARK_POINTS: usize = 24;
// A sample older than this means the download isn't moving right now.
const LIVE_SAMPLE_SECS: i64 = 60;

#[derive(Debug, Clone, Serialize)]
pub struct Speed {
    pub avg_bps: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak_bps: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live_bps: Option<i64>,
    pub spark: Vec<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub samples: Option<Vec<(i64, i64)>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Related {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgrade_of: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaced_by: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat_of: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeats: Option<i64>,
}

impl Related {
    fn is_empty(&self) -> bool {
        self.upgrade_of.is_none()
            && self.replaced_by.is_none()
            && self.repeat_of.is_none()
            && self.repeats.is_none()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Extras {
    pub title: String,
    pub kind: Kind,
    pub meta: String,
    pub pill: Pill,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<Note>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<Speed>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    pub started_at: Option<OffsetDateTime>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    pub finished_at: Option<OffsetDateTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eta_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub related: Option<Related>,
}

/// Averages `values` into at most `n` evenly spaced points.
pub fn downsample(values: &[i64], n: usize) -> Vec<i64> {
    if values.len() <= n {
        return values.to_vec();
    }
    (0..n)
        .map(|i| {
            let from = i * values.len() / n;
            let to = ((i + 1) * values.len() / n).max(from + 1);
            let chunk = &values[from..to];
            chunk.iter().sum::<i64>() / chunk.len() as i64
        })
        .collect()
}

fn live_rate(f: &Facts, samples: &[Sample], now: OffsetDateTime) -> Option<i64> {
    let last = samples.last()?;
    (f.status == "downloading" && (now - last.at).whole_seconds() <= LIVE_SAMPLE_SECS)
        .then_some(last.rate_bps)
}

fn speed(f: &Facts, samples: &[Sample], now: OffsetDateTime) -> Option<Speed> {
    let moving: Vec<i64> = samples.iter().map(|s| s.rate_bps).collect();
    let avg = f.avg_rate_bps.or_else(|| {
        let positive: Vec<i64> = moving.iter().copied().filter(|r| *r > 0).collect();
        (!positive.is_empty()).then(|| positive.iter().sum::<i64>() / positive.len() as i64)
    })?;
    Some(Speed {
        avg_bps: avg,
        peak_bps: f.peak_rate_bps.filter(|p| *p > 0),
        live_bps: live_rate(f, samples, now),
        spark: downsample(&moving, SPARK_POINTS),
        samples: None,
    })
}

fn eta_ms(f: &Facts, live: Option<i64>, now: OffsetDateTime) -> Option<i64> {
    if f.status != "downloading" {
        return None;
    }
    let from_client = f
        .client_data
        .as_ref()
        .and_then(|d| d.get("eta_time"))
        .and_then(|v| v.as_str())
        .and_then(|s| OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339).ok())
        .map(|at| format::ms(at - now));
    from_client.or_else(|| {
        let rate = live.filter(|r| *r > 0)?;
        let total = describe::size(f)?;
        let done = (f.progress.unwrap_or(0.0) * total as f64) as i64;
        Some((total - done).max(0) * 1000 / rate)
    })
}

pub fn extras(
    f: &Facts,
    samples: &[Sample],
    replaced: Option<&Replaced>,
    now: OffsetDateTime,
) -> Extras {
    let parsed = describe::parsed(f);
    let kind = describe::kind(f, &parsed);
    let speed = speed(f, samples, now);
    let live = speed.as_ref().and_then(|s| s.live_bps);
    let related = Related {
        upgrade_of: f.upgrade_of,
        replaced_by: f.replaced_by,
        repeat_of: describe::repeat_of(f),
        repeats: describe::repeats(f),
    };
    let duration_ms = match (f.started_at, f.finished_at) {
        (Some(s), Some(e)) => Some(format::ms(e - s)),
        (Some(s), None) if describe::is_active(&f.status) => Some(format::ms(now - s)),
        _ => None,
    };
    Extras {
        title: describe::title(&parsed),
        kind,
        meta: describe::meta(f, kind, &parsed),
        pill: describe::pill(f, live.is_some()),
        note: describe::note(f, replaced),
        speed,
        started_at: f.started_at,
        finished_at: f.finished_at,
        duration_ms,
        eta_ms: eta_ms(f, live, now),
        related: (!related.is_empty()).then_some(related),
    }
}

fn replaced_of(old: &Facts) -> Replaced {
    let parsed = describe::parsed(old);
    let quality = [
        parsed.quality.resolution.clone(),
        parsed.quality.source.as_deref().map(describe::source_name),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ");
    Replaced {
        quality: (!quality.is_empty()).then_some(quality),
        at: old.created_at,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Row {
    #[serde(flatten)]
    pub item: crate::types::DownloadListItem,
    #[serde(flatten)]
    pub extras: Extras,
}

pub async fn rows(
    pool: &PgPool,
    items: Vec<crate::types::DownloadListItem>,
    now: OffsetDateTime,
) -> Result<Vec<Row>> {
    let ids: Vec<Uuid> = items.iter().map(|i| i.id).collect();
    let loaded = load(pool, &ids).await?;
    Ok(items
        .into_iter()
        .filter_map(|item| {
            let extras = loaded.extras(item.id, now)?;
            Some(Row { item, extras })
        })
        .collect())
}

pub struct Loaded {
    pub facts: Vec<Facts>,
    pub samples: HashMap<Uuid, Vec<Sample>>,
    pub replaced: HashMap<Uuid, Replaced>,
}

impl Loaded {
    pub fn extras(&self, id: Uuid, now: OffsetDateTime) -> Option<Extras> {
        let f = self.facts.iter().find(|f| f.id == id)?;
        let samples = self.samples.get(&id).map(Vec::as_slice).unwrap_or(&[]);
        let replaced = f.upgrade_of.and_then(|old| self.replaced.get(&old));
        Some(extras(f, samples, replaced, now))
    }

    pub fn facts(&self, id: Uuid) -> Option<&Facts> {
        self.facts.iter().find(|f| f.id == id)
    }
}

pub async fn load(pool: &PgPool, ids: &[Uuid]) -> Result<Loaded> {
    let facts = story_repo::facts(pool, ids).await?;
    let mut samples: HashMap<Uuid, Vec<Sample>> = HashMap::new();
    for (id, sample) in history::samples_for(pool, ids).await? {
        samples.entry(id).or_default().push(sample);
    }
    let olds: Vec<Uuid> = facts.iter().filter_map(|f| f.upgrade_of).collect();
    let replaced = if olds.is_empty() {
        HashMap::new()
    } else {
        story_repo::facts(pool, &olds)
            .await?
            .iter()
            .map(|old| (old.id, replaced_of(old)))
            .collect()
    };
    Ok(Loaded {
        facts,
        samples,
        replaced,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderShare {
    pub name: String,
    pub share: f64,
}

/// Account shares by name; the engine names only hosts, kobload knows the account names.
pub async fn provider_shares(pool: &PgPool, f: &Facts) -> Result<Option<Vec<ProviderShare>>> {
    let Some(raw) = f.provider_shares.as_ref().and_then(|v| v.as_array()) else {
        return Ok(None);
    };
    let names = story_repo::usenet_server_names(pool).await?;
    let entries: Vec<(String, u64)> = raw
        .iter()
        .filter_map(|p| {
            let bytes = p.get("bytes")?.as_u64()?;
            let id = p.get("server_id").and_then(|v| v.as_str()).unwrap_or("");
            let name = names
                .iter()
                .find(|(sid, _)| sid.to_string() == id)
                .map(|(_, n)| n.clone())
                .or_else(|| p.get("host").and_then(|v| v.as_str()).map(str::to_string))
                .unwrap_or_else(|| "an account".to_string());
            Some((name, bytes))
        })
        .collect();
    let total: u64 = entries.iter().map(|(_, b)| b).sum();
    if total == 0 {
        return Ok(None);
    }
    let mut shares: Vec<ProviderShare> = entries
        .into_iter()
        .map(|(name, bytes)| ProviderShare {
            name,
            share: bytes as f64 / total as f64,
        })
        .collect();
    shares.sort_by(|a, b| b.share.total_cmp(&a.share));
    Ok(Some(shares))
}

pub fn sample_points(samples: &[Sample]) -> Vec<(i64, i64)> {
    samples
        .iter()
        .map(|s| {
            let ms = (s.at - OffsetDateTime::UNIX_EPOCH).whole_milliseconds();
            (i64::try_from(ms).unwrap_or(0), s.rate_bps)
        })
        .collect()
}

pub fn took(f: &Facts) -> Option<Duration> {
    Some(f.finished_at? - f.started_at?)
}

#[cfg(test)]
mod tests {
    use super::downsample;

    #[test]
    fn downsample_keeps_short_series_and_averages_long_ones() {
        assert_eq!(downsample(&[1, 2, 3], 24), vec![1, 2, 3]);
        let long: Vec<i64> = (0..48).collect();
        let out = downsample(&long, 24);
        assert_eq!(out.len(), 24);
        assert_eq!(out[0], 0);
        assert_eq!(out[23], 46);
    }
}
