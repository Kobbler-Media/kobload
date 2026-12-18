use std::collections::HashMap;

use kob_usenet::vendor::nntp::Workload;
use kob_usenet::{JobStatus, ProviderStats};
use usenet_proto::ProviderTraffic;

#[must_use]
pub fn by_purpose(p: &ProviderStats, host: String, quota_used: u64) -> ProviderTraffic {
    let (mut download, mut stream, mut background) = (0, 0, 0);
    for workload in Workload::ALL {
        let bytes = p.workloads[workload as usize].bytes;
        match workload {
            Workload::Queue => download += bytes,
            Workload::Stream | Workload::Cache | Workload::Import => stream += bytes,
            Workload::Health | Workload::Warm => background += bytes,
        }
    }
    ProviderTraffic {
        server_id: p.key.clone(),
        host,
        download_bytes: download,
        stream_bytes: stream,
        background_bytes: background,
        quota_used_bytes: quota_used,
    }
}

// The engine counts decoded bytes per account, not per job. Between two samples each
// account's download bytes are split over the jobs by how much each job grew, which is
// exact while one job downloads and a fair estimate while several share the accounts.
#[derive(Default)]
pub struct JobTraffic {
    providers: HashMap<String, u64>,
    jobs: HashMap<String, u64>,
    // An account counts a body when it is decoded and a job when it is written, so bytes
    // can arrive a sample before the job that grew by them.
    pending: HashMap<String, u64>,
    shares: HashMap<String, HashMap<String, u64>>,
}

impl JobTraffic {
    pub fn record(&mut self, providers: &[ProviderStats], jobs: &[JobStatus]) {
        for p in providers {
            let now = p.workloads[Workload::Queue as usize].bytes;
            let before = self.providers.insert(p.key.clone(), now);
            let delta = before.map_or(0, |b| now.saturating_sub(b));
            if delta > 0 {
                *self.pending.entry(p.key.clone()).or_default() += delta;
            }
        }
        let job_deltas: Vec<(String, u64)> = jobs
            .iter()
            .map(|j| {
                let before = self.jobs.insert(j.id.clone(), j.bytes_done);
                (
                    j.id.clone(),
                    before.map_or(j.bytes_done, |b| j.bytes_done.saturating_sub(b)),
                )
            })
            .filter(|(_, delta)| *delta > 0)
            .collect();
        let grown: u128 = job_deltas.iter().map(|(_, d)| u128::from(*d)).sum();
        if grown > 0 {
            for (provider, delivered) in self.pending.drain() {
                for (job, delta) in &job_deltas {
                    let part = (u128::from(delivered) * u128::from(*delta))
                        .checked_div(grown)
                        .unwrap_or(0);
                    *self
                        .shares
                        .entry(job.clone())
                        .or_default()
                        .entry(provider.clone())
                        .or_default() += u64::try_from(part).unwrap_or(u64::MAX);
                }
            }
        }
        if jobs.iter().all(|j| j.state.is_finished()) {
            self.pending.clear();
        }
        self.jobs.retain(|id, _| jobs.iter().any(|j| &j.id == id));
        self.shares.retain(|id, _| jobs.iter().any(|j| &j.id == id));
    }

    #[must_use]
    pub fn of(&self, job: &str) -> Vec<(String, u64)> {
        let mut shares: Vec<(String, u64)> = self
            .shares
            .get(job)
            .map(|m| m.iter().map(|(k, v)| (k.clone(), *v)).collect())
            .unwrap_or_default();
        shares.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        shares
    }
}
