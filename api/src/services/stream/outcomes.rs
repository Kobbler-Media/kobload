use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use tracing::warn;
use uuid::Uuid;

use super::binge;
use super::trait_risk::{BASELINE, HALF_LIFE_SECS, release_traits};
use super::warm_cache::{self, UnavailableReason, WarmCacheKey, record_availability};
use crate::repositories::stream_outcomes::{self as repo, TraitDecay};
use crate::repositories::{RepositoryError, app_settings};
use nats_jobs::types::{StreamOutcomeReport, StreamPlayback};

pub const FAILURE_MEMORY_HOURS: i32 = 72;
pub const SUCCESS_MEMORY_DAYS: i32 = 30;
pub use super::trait_risk::TRAIT_TTL_DAYS;
const DECAY: TraitDecay = TraitDecay {
    half_life_secs: HALF_LIFE_SECS,
    cap: 50.0,
};
const PRUNE_BELOW_WEIGHT: f64 = 0.05;
const INGESTED_KEY: &str = "stream_trait_ingested_providers";

const TRANSIENT_REASONS: &[&str] = &[
    "rate_limited",
    "rate limit",
    "auth_failed",
    "authentication",
    "unauthorized",
    "timeout",
    "timed out",
    "unavailable",
    "fair_usage",
    "fair usage",
    "too_many_active",
    "too many active",
    "no free slot",
];

/// Refusal risk is about whether the provider accepts a release, so only acceptance and
/// refusal count. A playback failure is usually the device, and a dead torrent says
/// nothing about its name.
#[derive(Debug, Clone, Copy)]
enum Evidence {
    Accepted,
    Refused,
}

impl Evidence {
    /// (success, failure)
    fn weights(self) -> (f64, f64) {
        match self {
            Self::Accepted => (1.0, 0.0),
            Self::Refused => (0.0, 1.0),
        }
    }
}

pub fn is_transient(reason: &str) -> bool {
    let lower = reason.to_lowercase();
    TRANSIENT_REASONS.iter().any(|t| lower.contains(t))
}

pub fn verdict(
    last_success: Option<OffsetDateTime>,
    last_failure: Option<OffsetDateTime>,
    now: OffsetDateTime,
) -> Option<StreamPlayback> {
    let success = last_success.filter(|s| now - *s < Duration::days(SUCCESS_MEMORY_DAYS.into()));
    let failure = last_failure.filter(|f| now - *f < Duration::hours(FAILURE_MEMORY_HOURS.into()));
    match (success, failure) {
        (Some(s), Some(f)) if f > s => Some(StreamPlayback::Failed),
        (Some(_), _) => Some(StreamPlayback::Worked),
        (None, Some(_)) => Some(StreamPlayback::Failed),
        (None, None) => None,
    }
}

async fn add_evidence(
    pool: &PgPool,
    provider_id: Uuid,
    title: &str,
    evidence: Evidence,
    weight: f64,
) {
    let mut traits = release_traits(title);
    traits.push(BASELINE.to_string());
    let (success, failure) = evidence.weights();
    let (success, failure) = (success * weight, failure * weight);
    if let Err(e) =
        repo::add_trait_evidence(pool, provider_id, &traits, success, failure, &DECAY).await
    {
        warn!(error = %e, "failed to record trait evidence");
    }
}

pub async fn record_report(
    pool: &PgPool,
    report: &StreamOutcomeReport,
) -> Result<(), RepositoryError> {
    let provider_id = match report.debrid_provider_id {
        Some(id) => id,
        None => match repo::default_provider(pool).await? {
            Some(id) => id,
            None => return Ok(()),
        },
    };
    let release_key = report.release_key.trim().to_lowercase();
    let title = report
        .release_title
        .as_deref()
        .or(report.filename.as_deref())
        .filter(|t| !t.trim().is_empty());

    if report.ok {
        let binge_group = binge::lookup(&release_key);
        repo::record_success(
            pool,
            provider_id,
            &release_key,
            report.file_id,
            binge_group.as_deref(),
        )
        .await?;
        if let Some(title) = title {
            add_evidence(pool, provider_id, title, Evidence::Accepted, 1.0).await;
        }
        return Ok(());
    }

    let reason = report
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .unwrap_or("client_reported");
    if is_transient(reason) {
        return Ok(());
    }
    // A warmed link is handed out without asking the provider again, so one that the
    // client could not play would otherwise be the answer to every resolve until it ages out.
    warm_cache::forget(&WarmCacheKey {
        debrid_provider_id: provider_id,
        release_key: release_key.clone(),
        file_id: report.file_id,
    });
    // Missing or corrupt articles are the copy's own fault, so the release is dead for
    // every later search, not only failed for this viewer. Damage reported for one file
    // of a pack says nothing about its other files, so it stays on that file's outcome.
    if super::usenet_failure::is_damage(reason) && report.file_id.is_none() {
        record_availability(
            pool,
            &release_key,
            provider_id,
            Some(UnavailableReason::Dead),
        )
        .await;
    }
    let reason: String = reason.chars().take(200).collect();
    repo::record_failure(pool, provider_id, &release_key, report.file_id, &reason).await?;
    Ok(())
}

/// A viewer's report that a copy is bad, or its withdrawal. It says nothing about the
/// release's name, so no trait learns from it.
pub async fn record_bad_report(
    pool: &PgPool,
    provider_id: Option<Uuid>,
    release_key: &str,
    file_id: Option<i32>,
    bad: bool,
) -> Result<(), RepositoryError> {
    let provider_id = match provider_id {
        Some(id) => id,
        None => match repo::default_provider(pool).await? {
            Some(id) => id,
            None => return Ok(()),
        },
    };
    let release_key = release_key.trim().to_lowercase();
    if bad {
        warm_cache::forget(&WarmCacheKey {
            debrid_provider_id: provider_id,
            release_key: release_key.clone(),
            file_id,
        });
    }
    repo::set_reported_bad(pool, provider_id, &release_key, file_id, bad).await
}

/// Persists the availability verdict and, when it is news, learns from the release name.
/// A dead torrent says nothing about its name, so only acceptance and refusal count.
pub async fn record_probe(
    pool: &PgPool,
    provider_id: Uuid,
    release_key: &str,
    release_title: Option<&str>,
    unavailable: Option<UnavailableReason>,
) {
    let fresh = record_availability(pool, release_key, provider_id, unavailable).await;
    let evidence = match unavailable {
        None => Evidence::Accepted,
        Some(UnavailableReason::Blocked) => Evidence::Refused,
        Some(UnavailableReason::Dead | UnavailableReason::Fake) => return,
    };
    if fresh && let Some(title) = release_title {
        add_evidence(pool, provider_id, title, evidence, 1.0).await;
    }
}

pub async fn record_import(
    pool: &PgPool,
    provider_id: Uuid,
    release_key: &str,
    release_title: Option<&str>,
) {
    let fresh =
        super::availability::record_available_unless_dead(pool, release_key, provider_id).await;
    if fresh && let Some(title) = release_title {
        add_evidence(pool, provider_id, title, Evidence::Accepted, 1.0).await;
    }
}

pub async fn prune(pool: &PgPool) -> Result<(u64, u64), RepositoryError> {
    let releases = repo::prune_releases(pool, FAILURE_MEMORY_HOURS, SUCCESS_MEMORY_DAYS).await?;
    let traits =
        repo::prune_traits(pool, HALF_LIFE_SECS, PRUNE_BELOW_WEIGHT, TRAIT_TTL_DAYS).await?;
    Ok((releases, traits))
}

/// Learns from availability probes recorded before trait learning existed (or before a
/// provider was added), once per provider. Each verdict is weighted down by its age as if it
/// had been learned live, and anything past the TTL is skipped.
pub async fn ingest_past_probes(pool: &PgPool) -> Result<usize, RepositoryError> {
    let done: Vec<Uuid> = app_settings::get(pool, INGESTED_KEY)
        .await?
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    let mut ingested = 0;
    let mut now_done = done.clone();
    for provider_id in repo::provider_ids(pool).await? {
        if done.contains(&provider_id) {
            continue;
        }
        for probe in repo::past_probes(pool, provider_id, TRAIT_TTL_DAYS).await? {
            let evidence = if probe.available {
                Evidence::Accepted
            } else {
                Evidence::Refused
            };
            let weight = 0.5_f64.powf(probe.age_secs / HALF_LIFE_SECS);
            add_evidence(pool, provider_id, &probe.title, evidence, weight).await;
            ingested += 1;
        }
        now_done.push(provider_id);
    }
    if now_done.len() != done.len() {
        app_settings::set(pool, INGESTED_KEY, &serde_json::json!(now_done)).await?;
    }
    Ok(ingested)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdict_follows_the_latest_unexpired_outcome() {
        let now = OffsetDateTime::now_utc();
        let ago = |h: i64| Some(now - Duration::hours(h));
        let cases = [
            (None, None, None),
            (ago(1), None, Some(StreamPlayback::Worked)),
            (ago(1), ago(2), Some(StreamPlayback::Worked)),
            (ago(2), ago(1), Some(StreamPlayback::Failed)),
            (None, ago(1), Some(StreamPlayback::Failed)),
            (None, ago(73), None),
            (ago(100), ago(73), Some(StreamPlayback::Worked)),
            (ago(24 * 31), None, None),
        ];
        for (s, f, want) in cases {
            assert_eq!(verdict(s, f, now), want, "success {s:?} failure {f:?}");
        }
    }

    #[test]
    fn transient_reasons_are_recognised() {
        for r in [
            "rate_limited",
            "Rate limited (retry after 5s)",
            "timeout",
            "fair_usage",
        ] {
            assert!(is_transient(r), "{r}");
        }
        for r in [
            "decoder_error",
            "not_video",
            "upstream_failed",
            "probe_failed",
        ] {
            assert!(!is_transient(r), "{r}");
        }
    }
}
