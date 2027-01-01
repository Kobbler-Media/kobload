use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct AddRequest {
    /// 40 hex digits, or empty to take the one the torrent or magnet has.
    #[serde(default)]
    pub info_hash: String,
    /// Where to find it, beyond the hash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub magnet: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub torrent_base64: Option<String>,
    /// Makes it a library download: fetched whole at once and kept until removed. Without one
    /// nothing is fetched until it is warmed or played.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// From a private site that lets this engine in. The torrent's own tracker is then the only
    /// place its peers come from, so it needs `torrent_base64`.
    #[serde(default)]
    pub private: bool,
    /// Uses the server's own connection instead of the VPN. Only with `private`.
    #[serde(default)]
    pub direct: bool,
    /// Overrides the engine's own seeding goals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<SeedGoals>,
}

/// Seeding ends at whichever is reached first; without either it goes on until the torrent is
/// removed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct SeedGoals {
    #[serde(default)]
    pub ratio: Option<f64>,
    #[serde(default)]
    pub minutes: Option<u32>,
}

impl std::fmt::Debug for AddRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AddRequest")
            .field("info_hash", &self.info_hash)
            .field("category", &self.category)
            .field("private", &self.private)
            .field("direct", &self.direct)
            .field("seed", &self.seed)
            .finish_non_exhaustive()
    }
}

/// kobload has what it wanted of a download.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct ReleaseRequest {
    /// Somebody is watching it from the engine, so it stays like any other streamed torrent
    /// instead of going once it has seeded enough.
    #[serde(default)]
    pub watched: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TorrentFile {
    pub index: usize,
    /// Within the torrent.
    pub path: String,
    pub size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TorrentState {
    /// Known, but nothing asked for its files yet.
    Idle,
    Downloading,
    /// Held back until there is free disk space.
    NoSpace,
    Paused,
    Seeding,
    /// Complete, and seeded as long as it should be.
    Finished,
}

impl TorrentState {
    #[must_use]
    pub const fn is_complete(self) -> bool {
        matches!(self, Self::Seeding | Self::Finished)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TorrentStatus {
    pub info_hash: String,
    pub name: String,
    pub category: Option<String>,
    pub state: TorrentState,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub uploaded_bytes: u64,
    pub download_bps: u64,
    pub upload_bps: u64,
    pub peers: usize,
    pub seeding_seconds: u64,
    /// How long a running download has gone without a new piece.
    #[serde(default)]
    pub stalled_seconds: u64,
    /// Why a private torrent's tracker does not let the engine in.
    #[serde(default)]
    pub tracker_error: Option<String>,
    /// The file or folder it is stored as.
    pub storage: String,
    pub files: Vec<TorrentFile>,
}

impl TorrentStatus {
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn progress(&self) -> f64 {
        if self.total_bytes == 0 {
            return 0.0;
        }
        self.downloaded_bytes as f64 / self.total_bytes as f64
    }
}

/// Asks the public trackers how well seeded torrents are right now.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeRequest {
    pub info_hashes: Vec<String>,
    pub wait_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmCounts {
    pub seeders: u32,
    pub leechers: u32,
}

/// By info hash. One no tracker answered for is left out.
pub type ScrapeResponse = std::collections::HashMap<String, SwarmCounts>;
