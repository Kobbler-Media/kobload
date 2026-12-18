//! Speed and timing history: the poller observes every active download on each tick, and
//! finishing a download fixes its average, keeps a thinned speed curve and rolls the bytes
//! into the throughput totals.

use serde_json::Value;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use tracing::warn;
use uuid::Uuid;

use crate::download_clients::PollResult;
use crate::repositories::downloads::history::{self, Finish, Sample};
use crate::repositories::downloads::throughput;
use crate::state::AppState;

// A gap longer than this means the poller was away (restart, client down); counting it as
// active time would flatten the average.
pub(crate) const MAX_ACTIVE_GAP_SECS: i64 = 120;

#[derive(Debug, Default, Clone)]
pub struct Observation {
    pub bytes_done: Option<i64>,
    pub bytes_total: Option<i64>,
    pub rate_bps: Option<i64>,
    /// Seconds the client says the download took, when it keeps that (SABnzbd history).
    pub download_secs: Option<i64>,
    pub providers: Option<Value>,
}

impl Observation {
    pub fn from_client(progress: Option<f64>, client_data: Option<&Value>) -> Self {
        let int = |key: &str| {
            client_data
                .and_then(|d| d.get(key))
                .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
        };
        let bytes_total = int("total_size").filter(|t| *t > 0);
        let bytes_done = int("downloaded_bytes").or_else(|| {
            let total = bytes_total? as f64;
            progress.map(|p| (p.clamp(0.0, 1.0) * total) as i64)
        });
        let providers = client_data
            .and_then(|d| d.get("providers"))
            .filter(|p| p.as_array().is_some_and(|a| !a.is_empty()))
            .cloned();
        Self {
            bytes_done,
            bytes_total,
            rate_bps: int("download_rate").filter(|r| *r >= 0),
            download_secs: int("download_time").filter(|s| *s > 0),
            providers,
        }
    }

    pub fn from_poll(result: &PollResult) -> Self {
        Self::from_client(result.progress, result.client_data.as_ref())
    }
}

fn whole_secs(d: Duration) -> i64 {
    d.whole_seconds().max(0)
}

/// Records one tick of an active download. A download that has neither bytes nor speed
/// yet is still waiting its turn and leaves no sample.
pub async fn observe(pool: &PgPool, download_id: Uuid, obs: &Observation, now: OffsetDateTime) {
    if let Err(e) = try_observe(pool, download_id, obs, now).await {
        warn!(download_id = %download_id, error = %e, "Failed to record a speed sample");
    }
}

async fn try_observe(
    pool: &PgPool,
    download_id: Uuid,
    obs: &Observation,
    now: OffsetDateTime,
) -> crate::repositories::Result<()> {
    let last = history::last_sample(pool, download_id).await?;
    let done = obs
        .bytes_done
        .or(last.map(|s| s.bytes_done))
        .unwrap_or(0)
        .max(0);
    let derived = last.and_then(|s| {
        let secs = (now - s.at).as_seconds_f64();
        (secs >= 1.0).then(|| ((done - s.bytes_done).max(0) as f64 / secs) as i64)
    });
    let rate = obs.rate_bps.or(derived).unwrap_or(0).max(0);
    if last.is_none() && done == 0 && rate == 0 {
        return Ok(());
    }
    if last.is_some_and(|s| s.at >= now) {
        return Ok(());
    }

    history::insert_sample(
        pool,
        download_id,
        Sample {
            at: now,
            bytes_done: done,
            rate_bps: rate,
        },
    )
    .await?;
    let started = match (last, rate) {
        (None, r) if r > 0 => now - Duration::seconds(done / r),
        _ => now,
    };
    history::note_progress(pool, download_id, started, rate, obs.bytes_total).await?;

    let (bytes, secs) = match last {
        Some(s) => {
            let bytes = (done - s.bytes_done).max(0);
            let secs = if bytes > 0 {
                whole_secs(now - s.at).min(MAX_ACTIVE_GAP_SECS)
            } else {
                0
            };
            (bytes, secs)
        }
        None => (done, if rate > 0 { (done / rate).min(60) } else { 0 }),
    };
    if bytes > 0 || secs > 0 {
        throughput::add(pool, now, bytes, secs as i32, rate).await?;
    }
    Ok(())
}

/// Fixes a download's timing once it ends. Runs at most once per download, so every path
/// that ends a download may call it.
pub async fn finish(
    pool: &PgPool,
    download_id: Uuid,
    failed: bool,
    obs: Option<&Observation>,
    now: OffsetDateTime,
) {
    if let Err(e) = try_finish(pool, download_id, failed, obs, now).await {
        warn!(download_id = %download_id, error = %e, "Failed to record a download's timing");
    }
}

async fn try_finish(
    pool: &PgPool,
    download_id: Uuid,
    failed: bool,
    obs: Option<&Observation>,
    now: OffsetDateTime,
) -> crate::repositories::Result<()> {
    let Some(timing) = history::timing(pool, download_id).await? else {
        return Ok(());
    };
    if timing.finished_at.is_some() {
        return Ok(());
    }
    let empty = Observation::default();
    let obs = obs.unwrap_or(&empty);
    let last = history::last_sample(pool, download_id).await?;
    let first = history::samples(pool, download_id).await?.first().copied();

    let total = obs.bytes_total.or(timing.bytes_total);
    let moved = if failed {
        obs.bytes_done.or(last.map(|s| s.bytes_done))
    } else {
        total.or(obs.bytes_done).or(last.map(|s| s.bytes_done))
    }
    .unwrap_or(0)
    .max(0);

    let started = obs
        .download_secs
        .filter(|_| timing.started_at.is_none())
        .map(|s| now - Duration::seconds(s))
        .or(timing.started_at)
        .or(first.map(|s| s.at))
        .unwrap_or(now);
    let took = obs
        .download_secs
        .unwrap_or_else(|| whole_secs(now - started));

    let rest = moved - last.map_or(0, |s| s.bytes_done);
    if rest > 0 {
        let secs = match last {
            Some(s) => whole_secs(now - s.at).min(MAX_ACTIVE_GAP_SECS),
            None => took.min(MAX_ACTIVE_GAP_SECS),
        };
        throughput::add(pool, now, rest, secs as i32, 0).await?;
    }

    let avg = (moved > 0 && took > 0)
        .then(|| moved / took)
        .or_else(|| (moved > 0).then_some(moved));
    let finished = history::finish(
        pool,
        download_id,
        &Finish {
            finished_at: now,
            started_at: started,
            avg_rate_bps: avg,
            bytes_total: total.or((moved > 0).then_some(moved)),
            provider_shares: obs.providers.clone(),
        },
    )
    .await?;
    if finished {
        history::thin_samples(pool, download_id).await?;
        throughput::prune_minutes(pool).await?;
    }
    Ok(())
}

/// The poller's hook after a successful client poll.
pub async fn after_poll(pool: &PgPool, download_id: Uuid, old_status: &str, result: &PollResult) {
    let now = OffsetDateTime::now_utc();
    let obs = Observation::from_poll(result);
    match result.status.as_str() {
        "completed" | "failed" if old_status != result.status => {
            finish(
                pool,
                download_id,
                result.status == "failed",
                Some(&obs),
                now,
            )
            .await;
        }
        "queued" | "downloading" => observe(pool, download_id, &obs, now).await,
        _ => {}
    }
}

/// The usenet engine computes per-job speed every second, so its downloads are sampled more
/// often than the 15 s client poll; its traffic counters and live streams are read here too.
pub async fn sample_engine(state: &AppState) {
    let Some(engine) = state.debrid_providers.usenet_engine() else {
        return;
    };
    let Ok(status) = engine.status().await else {
        return;
    };
    let now = OffsetDateTime::now_utc();
    if let Err(e) = crate::services::engine_traffic::record(&state.pool, &status, now).await {
        warn!(error = %e, "Failed to record the usenet engine's traffic");
    }
    if let Err(e) =
        crate::services::stream::play_speed::record(&state.pool, &status.streams, now).await
    {
        warn!(error = %e, "Failed to record how fast plays were served");
    }
    let active =
        match crate::repositories::downloads::history::active_engine_jobs(&state.pool).await {
            Ok(active) => active,
            Err(e) => {
                warn!(error = %e, "Failed to list active engine downloads");
                return;
            }
        };
    for job in status.jobs {
        let Some((download_id, _)) = active.iter().find(|(_, ext)| *ext == job.id) else {
            continue;
        };
        let obs = Observation {
            bytes_done: i64::try_from(job.downloaded_bytes).ok(),
            bytes_total: i64::try_from(job.total_bytes).ok().filter(|t| *t > 0),
            rate_bps: job.speed_bps.and_then(|s| i64::try_from(s).ok()),
            download_secs: None,
            providers: None,
        };
        observe(&state.pool, *download_id, &obs, now).await;
    }
}
