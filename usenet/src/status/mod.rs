mod hosts;
mod rates;
mod traffic;
mod view;

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::State;
use kob_usenet::ProviderStats;
use usenet_proto::{EngineStatus, JobProvider, ProviderActivity, StreamActivity, StreamKind};

use crate::state::AppState;
pub use hosts::ProviderHosts;
pub use rates::RateWindow;
pub use traffic::JobTraffic;
pub use view::{Holds, engine_activity, job_activity, job_phase};

const WINDOW: Duration = Duration::from_secs(5);

pub struct Rates {
    started_at: i64,
    providers: RateWindow<String>,
    jobs: RateWindow<String>,
    streams: RateWindow<u64>,
    traffic: JobTraffic,
}

impl Default for Rates {
    fn default() -> Self {
        Self {
            started_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX)),
            providers: RateWindow::new(WINDOW),
            jobs: RateWindow::new(WINDOW),
            streams: RateWindow::new(WINDOW),
            traffic: JobTraffic::default(),
        }
    }
}

impl Rates {
    fn record_downloads(
        &mut self,
        now: Instant,
        stats: &[ProviderStats],
        jobs: &[kob_usenet::JobStatus],
    ) {
        self.providers
            .record(now, stats.iter().map(|p| (p.key.clone(), received(p))));
        self.jobs.record(
            now,
            jobs.iter()
                .filter(|j| !j.state.is_finished())
                .map(|j| (j.id.clone(), j.bytes_done)),
        );
        self.traffic.record(stats, jobs);
    }

    #[must_use]
    pub fn job_speed(&self, id: &String) -> Option<u64> {
        self.jobs.rate(id)
    }

    #[must_use]
    pub fn job_providers(&self, id: &str, hosts: &ProviderHosts) -> Vec<JobProvider> {
        self.traffic
            .of(id)
            .into_iter()
            .map(|(server_id, bytes)| JobProvider {
                host: hosts.host(&server_id),
                server_id,
                bytes,
            })
            .collect()
    }
}

pub type SharedRates = Mutex<Rates>;

fn received(provider: &ProviderStats) -> u64 {
    provider.workloads.iter().map(|w| w.bytes).sum()
}

/// Records job and account counters so job speeds and per-account shares keep counting
/// while nobody asks for the status.
pub fn sample(state: &AppState) {
    let stats = state.engine.stats();
    let jobs = state.engine.jobs();
    state
        .rates
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .record_downloads(Instant::now(), &stats, &jobs);
}

pub async fn sample_every(state: AppState, every: Duration) {
    let mut ticks = tokio::time::interval(every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        sample(&state);
    }
}

pub async fn status(State(state): State<AppState>) -> Json<EngineStatus> {
    let now = Instant::now();
    let stats = state.engine.stats();
    let jobs = state.engine.jobs();
    let live = state.live.snapshot();
    let low_disk = state.engine.paused_for_space();

    let mut rates = state.rates.lock().unwrap_or_else(PoisonError::into_inner);
    rates.record_downloads(now, &stats, &jobs);
    rates
        .streams
        .record(now, live.iter().map(|s| (s.id, s.sent)));

    let known: Vec<u64> = stats
        .iter()
        .filter_map(|p| rates.providers.rate(&p.key))
        .collect();
    let speed_bps = (!known.is_empty()).then(|| known.iter().sum());
    let providers: Vec<ProviderActivity> = stats
        .iter()
        .map(|p| ProviderActivity {
            host: state.hosts.host(&p.key),
            in_use: p.active,
            open: p.live,
            max: p.max_connections,
            failing: p.connect_error.is_some(),
        })
        .collect();
    let streams: Vec<StreamActivity> = live
        .iter()
        .map(|s| StreamActivity {
            id: s.id,
            name: s.name.clone(),
            kind: s.kind,
            position_percent: s.position_percent,
            speed_bps: rates.streams.rate(&s.id),
            release_key: s.release.clone(),
            output: s.output,
            sent_bytes: s.sent,
        })
        .collect();
    // Preloading shares with downloads; only playback and cache-ahead go before them.
    let holds = Holds {
        low_disk,
        stream: streams.iter().any(|s| s.kind != StreamKind::Preloading),
    };
    let jobs: Vec<_> = jobs
        .iter()
        .filter_map(|j| {
            let mut activity = job_activity(j, rates.jobs.rate(&j.id), holds)?;
            activity.providers = rates.job_providers(&j.id, &state.hosts);
            Some(activity)
        })
        .collect();
    let started_at = rates.started_at;
    drop(rates);
    let used = state.engine.provider_usage();
    let traffic = stats
        .iter()
        .map(|p| {
            let quota_used = used.get(&p.key).copied().unwrap_or(0);
            traffic::by_purpose(p, state.hosts.host(&p.key), quota_used)
        })
        .collect();

    Json(EngineStatus {
        started_at,
        activity: engine_activity(low_disk, &providers, &jobs, &streams),
        speed_bps,
        providers,
        jobs,
        streams,
        traffic,
    })
}
