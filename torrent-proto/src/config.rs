use serde::{Deserialize, Serialize};

/// What the engine pulls from kobload.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EngineConfig {
    /// A `wg-quick` file. Without one the engine sends nothing.
    pub wireguard: Option<String>,
    /// The port the VPN provider forwards to us, if any.
    #[serde(default)]
    pub listen_port: Option<u16>,
    #[serde(default)]
    pub download_limit_bps: Option<u32>,
    #[serde(default)]
    pub upload_limit_bps: Option<u32>,
    /// Finished downloads seed until they reach either.
    #[serde(default)]
    pub seed_ratio: Option<f64>,
    #[serde(default)]
    pub seed_minutes: Option<u32>,
    /// Streamed torrents are deleted this long after they were last played.
    pub keep_days: u32,
    /// Added to every torrent, as many hashes come without any.
    #[serde(default)]
    pub trackers: Vec<String>,
}

impl std::fmt::Debug for EngineConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineConfig")
            .field("wireguard", &self.wireguard.is_some())
            .field("listen_port", &self.listen_port)
            .field("download_limit_bps", &self.download_limit_bps)
            .field("upload_limit_bps", &self.upload_limit_bps)
            .field("seed_ratio", &self.seed_ratio)
            .field("seed_minutes", &self.seed_minutes)
            .field("keep_days", &self.keep_days)
            .finish_non_exhaustive()
    }
}
