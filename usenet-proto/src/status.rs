use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EngineActivity {
    Idle,
    Downloading,
    Streaming,
    DownloadsWaitingForStream,
    PausedLowDisk,
    ProviderFailing { host: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobPhase {
    Queued,
    Paused,
    Downloading,
    Verifying,
    Repairing,
    Unpacking,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitReason {
    Stream,
    LowDisk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamKind {
    Playing,
    CachingAhead,
    Preloading,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderActivity {
    pub host: String,
    pub in_use: usize,
    pub open: usize,
    pub max: usize,
    pub failing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobActivity {
    pub id: String,
    pub phase: JobPhase,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: Option<u64>,
    pub eta_seconds: Option<u64>,
    pub waiting: Option<WaitReason>,
    #[serde(default)]
    pub providers: Vec<crate::JobProvider>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamActivity {
    pub id: u64,
    pub name: String,
    pub kind: StreamKind,
    pub position_percent: Option<u8>,
    pub speed_bps: Option<u64>,
    pub release_key: String,
    pub output: usize,
    pub sent_bytes: u64,
}

/// An account's bytes since the engine started, by what they were for: background is
/// health checks and warming. `quota_used_bytes` is what counts against its allowance,
/// kept across restarts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderTraffic {
    pub server_id: String,
    pub host: String,
    pub download_bytes: u64,
    pub stream_bytes: u64,
    pub background_bytes: u64,
    pub quota_used_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineStatus {
    /// Unix seconds; the traffic counters start at zero then.
    pub started_at: i64,
    pub activity: EngineActivity,
    pub speed_bps: Option<u64>,
    pub providers: Vec<ProviderActivity>,
    pub jobs: Vec<JobActivity>,
    pub streams: Vec<StreamActivity>,
    pub traffic: Vec<ProviderTraffic>,
}
