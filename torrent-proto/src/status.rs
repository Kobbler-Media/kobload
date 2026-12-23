use serde::{Deserialize, Serialize};

use crate::TorrentStatus;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VpnStatus {
    pub configured: bool,
    pub connected: bool,
    #[serde(default)]
    pub endpoint: Option<String>,
    /// Why it is not connected.
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineStatus {
    pub vpn: VpnStatus,
    pub torrents: Vec<TorrentStatus>,
}
