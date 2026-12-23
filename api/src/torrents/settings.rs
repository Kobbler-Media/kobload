use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use torrent_proto::EngineConfig;

use crate::repositories::{Result, app_settings};
use crate::vpn::VpnSettings;

const DEFAULT_TRACKERS: [&str; 6] = [
    "udp://tracker.opentrackr.org:1337/announce",
    "udp://open.stealth.si:80/announce",
    "udp://tracker.torrent.eu.org:451/announce",
    "udp://exodus.desync.com:6969/announce",
    "udp://open.demonii.com:1337/announce",
    "udp://explodie.org:6969/announce",
];

/// What plays a torrent. Private ones never go to our own engine: their trackers approve
/// clients by name, and Transmission is one they approve.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamWith {
    /// Public torrents on our engine, private ones not at all.
    Engine,
    /// Public torrents on our engine, private ones on Transmission.
    #[default]
    TransmissionForPrivate,
    /// Everything on Transmission.
    Transmission,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TorrentSettings {
    pub stream_with: StreamWith,
    /// Leaves ordinary downloads from public sites to Transmission too.
    pub streaming_only: bool,
    /// Lets ordinary downloads come from the hash index as well as from the sites.
    pub index_downloads: bool,
    pub download_limit_bps: Option<u32>,
    pub upload_limit_bps: Option<u32>,
    pub seed_ratio: Option<f64>,
    pub seed_minutes: Option<u32>,
    pub keep_days: u32,
    pub trackers: Vec<String>,
}

impl Default for TorrentSettings {
    fn default() -> Self {
        Self {
            stream_with: StreamWith::default(),
            streaming_only: false,
            index_downloads: false,
            download_limit_bps: None,
            upload_limit_bps: None,
            seed_ratio: Some(1.0),
            seed_minutes: Some(24 * 60),
            keep_days: 7,
            trackers: DEFAULT_TRACKERS.map(str::to_string).to_vec(),
        }
    }
}

impl TorrentSettings {
    pub async fn load(pool: &PgPool) -> Result<Self> {
        app_settings::get_as(pool, app_settings::keys::TORRENTS).await
    }

    pub async fn save(&self, pool: &PgPool) -> Result<()> {
        app_settings::set_as(pool, app_settings::keys::TORRENTS, self).await
    }

    /// Whether our own engine downloads public torrents, and not only plays them.
    pub fn engine_downloads(&self) -> bool {
        !self.streaming_only && self.stream_with != StreamWith::Transmission
    }

    pub fn refusal(&self) -> Option<String> {
        if self.keep_days == 0 {
            return Some("Streamed torrents must be kept for at least a day".to_string());
        }
        if self.seed_ratio.is_some_and(|r| !r.is_finite() || r < 0.0) {
            return Some("The seed ratio must be zero or more".to_string());
        }
        self.trackers
            .iter()
            .find(|t| {
                !reqwest::Url::parse(t).is_ok_and(|u| {
                    matches!(u.scheme(), "udp" | "http" | "https") && u.host_str().is_some()
                })
            })
            .map(|t| format!("Not a tracker address: {t}"))
    }
}

pub async fn engine_config(pool: &PgPool) -> Result<EngineConfig> {
    let vpn = VpnSettings::load(pool).await?;
    let torrents = TorrentSettings::load(pool).await?;
    Ok(EngineConfig {
        wireguard: vpn.wireguard,
        listen_port: vpn.listen_port,
        download_limit_bps: torrents.download_limit_bps,
        upload_limit_bps: torrents.upload_limit_bps,
        seed_ratio: torrents.seed_ratio,
        seed_minutes: torrents.seed_minutes,
        keep_days: torrents.keep_days,
        trackers: torrents.trackers,
    })
}
