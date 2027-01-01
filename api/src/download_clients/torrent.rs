use std::sync::Arc;

use async_trait::async_trait;
use axum::http::StatusCode;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use torrent_proto::{AddRequest, SeedGoals, TorrentState, TorrentStatus};

use super::registry::{DownloadClientCapabilities, DownloadClientHandler, NewDownload};
use super::storage::scan_storage_path;
use super::{DownloadClientError, PollResult};
use crate::torrents::{TorrentEngine, TorrentEngineError};
use crate::types::{DownloadClientConfig, TestConnectionResult};

/// Without a new piece for this long, another release is a better bet.
const GIVE_UP_AFTER_SECONDS: u64 = 6 * 60 * 60;
/// A tracker that is only down for a moment is back by then.
const TURNED_AWAY_AFTER_SECONDS: u64 = 10 * 60;

pub struct TorrentHandler {
    engine: Option<Arc<TorrentEngine>>,
}

impl TorrentHandler {
    pub fn new(engine: Option<Arc<TorrentEngine>>) -> Self {
        Self { engine }
    }

    fn engine(&self) -> Result<&TorrentEngine, DownloadClientError> {
        self.engine.as_deref().ok_or_else(|| {
            DownloadClientError::Transient(
                "the torrent engine is not configured (TORRENT_ENGINE_URL)".to_string(),
            )
        })
    }

    async fn add(
        &self,
        client: &DownloadClientConfig,
        download: &NewDownload<'_>,
        torrent: AddRequest,
    ) -> Result<String, DownloadClientError> {
        let category = client.category.as_deref().map(str::trim);
        let category = category.filter(|c| !c.is_empty()).unwrap_or("kobload");
        let goals = SeedGoals {
            ratio: client.seed_ratio,
            minutes: client.seed_time_minutes.and_then(|m| u32::try_from(m).ok()),
        };
        let request = AddRequest {
            category: Some(category.to_string()),
            private: download.private,
            direct: download.skip_vpn,
            seed: (goals != SeedGoals::default()).then_some(goals),
            ..torrent
        };
        Ok(self.engine()?.add(&request).await?.info_hash)
    }
}

impl From<TorrentEngineError> for DownloadClientError {
    fn from(err: TorrentEngineError) -> Self {
        match err {
            TorrentEngineError::Request(e) => Self::Request(e),
            TorrentEngineError::Private => Self::PrivateTorrent,
            TorrentEngineError::VpnDown(_) | TorrentEngineError::NoPeers => {
                Self::Transient(err.to_string())
            }
            TorrentEngineError::Status(code, _) if code >= 500 => {
                Self::Status(StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_GATEWAY))
            }
            TorrentEngineError::Status(401 | 403, _) => Self::Transient(format!(
                "{err}: TORRENT_CONTROL_KEY differs between kobload and the engine"
            )),
            e => Self::Message(e.to_string()),
        }
    }
}

fn client_data(torrent: &TorrentStatus) -> serde_json::Value {
    let left = torrent.total_bytes.saturating_sub(torrent.downloaded_bytes);
    let eta_time = (torrent.download_bps > 0 && left > 0)
        .then(|| {
            let seconds = i64::try_from(left.div_ceil(torrent.download_bps)).ok()?;
            (time::OffsetDateTime::now_utc() + time::Duration::seconds(seconds))
                .format(&time::format_description::well_known::Rfc3339)
                .ok()
        })
        .flatten();
    serde_json::json!({
        "eta_time": eta_time,
        "download_rate": torrent.download_bps,
        "upload_rate": torrent.upload_bps,
        "peers": torrent.peers,
        "total_size": torrent.total_bytes,
        "downloaded_bytes": torrent.downloaded_bytes,
        "uploaded_bytes": torrent.uploaded_bytes,
        "state": torrent.state,
        "progress": torrent.progress(),
        "storage": torrent.storage,
        "tracker_error": torrent.tracker_error,
    })
}

#[async_trait]
impl DownloadClientHandler for TorrentHandler {
    fn client_type(&self) -> &'static str {
        "torrent"
    }

    fn capabilities(&self) -> DownloadClientCapabilities {
        DownloadClientCapabilities {
            supports_add_url: true,
            supports_add_bytes: true,
        }
    }

    async fn add_url(
        &self,
        _http_client: &reqwest::Client,
        client: &DownloadClientConfig,
        url: &str,
        download: &NewDownload<'_>,
    ) -> Result<String, DownloadClientError> {
        let torrent = AddRequest {
            magnet: Some(url.to_string()),
            ..AddRequest::default()
        };
        self.add(client, download, torrent).await
    }

    async fn add_bytes(
        &self,
        _http_client: &reqwest::Client,
        client: &DownloadClientConfig,
        bytes: &[u8],
        download: &NewDownload<'_>,
    ) -> Result<String, DownloadClientError> {
        let torrent = AddRequest {
            torrent_base64: Some(STANDARD.encode(bytes)),
            ..AddRequest::default()
        };
        self.add(client, download, torrent).await
    }

    async fn poll(
        &self,
        _http_client: &reqwest::Client,
        _client: &DownloadClientConfig,
        external_id: &str,
    ) -> Result<PollResult, DownloadClientError> {
        let torrent = self.engine()?.torrent(external_id).await?;
        let data = client_data(&torrent);
        if torrent.state.is_complete() {
            let scan = scan_storage_path(&torrent.storage).await;
            return Ok(match scan.error {
                Some(error) => PollResult::completed_scan_error(error, data),
                None => PollResult::completed_with_data(scan.files, data),
            });
        }
        let progress = Some(torrent.progress());
        let stalled = match torrent.state {
            TorrentState::Downloading => torrent.stalled_seconds,
            _ => 0,
        };
        let mut result = match &torrent.tracker_error {
            Some(error) if stalled >= TURNED_AWAY_AFTER_SECONDS => PollResult::failed(
                format!("the torrent engine cannot join this torrent: {error}"),
                progress,
            ),
            _ if stalled >= GIVE_UP_AFTER_SECONDS => PollResult::failed(
                format!("nobody has shared any of it for {} hours", stalled / 3600),
                progress,
            ),
            _ => PollResult::downloading(progress),
        };
        result.client_data = Some(data);
        Ok(result)
    }

    async fn remove(
        &self,
        _http_client: &reqwest::Client,
        _client: &DownloadClientConfig,
        external_id: &str,
        delete_data: bool,
    ) -> Result<(), DownloadClientError> {
        Ok(self.engine()?.remove(external_id, delete_data).await?)
    }

    async fn release_imported(
        &self,
        _http_client: &reqwest::Client,
        _client: &DownloadClientConfig,
        external_id: &str,
        _delete_data: bool,
    ) -> Result<(), DownloadClientError> {
        Ok(self.engine()?.release(external_id, false).await?)
    }

    async fn set_paused(
        &self,
        _http_client: &reqwest::Client,
        _client: &DownloadClientConfig,
        external_id: &str,
        paused: bool,
    ) -> Result<(), DownloadClientError> {
        Ok(self.engine()?.set_paused(external_id, paused).await?)
    }

    async fn test_connection(
        &self,
        _http_client: &reqwest::Client,
        _client: &DownloadClientConfig,
    ) -> TestConnectionResult {
        let vpn = match self.engine() {
            Ok(engine) => engine
                .status()
                .await
                .map(|s| s.vpn)
                .map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        let (success, message) = match vpn {
            Ok(vpn) if vpn.connected => (true, "Connected, and the VPN is up".to_string()),
            Ok(vpn) => {
                let reason = vpn.reason.unwrap_or_else(|| "not connected".to_string());
                (
                    false,
                    format!("The torrent engine is waiting for the VPN: {reason}"),
                )
            }
            Err(message) => (false, message),
        };
        TestConnectionResult { success, message }
    }
}
