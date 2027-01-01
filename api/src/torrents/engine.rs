use std::net::IpAddr;
use std::time::Duration;

use reqwest::{Method, RequestBuilder, Response};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use torrent_proto::{
    AddRequest, EngineStatus, Purpose, ReleaseRequest, ScrapeRequest, ScrapeResponse, StreamClaims,
    TorrentStatus,
};

use crate::engine_settings::EngineSettings;
use crate::vpn::Tunnel;

/// A magnet's files are read from the swarm before it answers.
const ADD_TIMEOUT: Duration = Duration::from_secs(60);
const REFRESH_TIMEOUT: Duration = Duration::from_secs(2);
const STATUS_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, thiserror::Error)]
pub enum TorrentEngineError {
    #[error("the VPN is not connected: {0}")]
    VpnDown(String),
    #[error("nobody is sharing this torrent right now")]
    NoPeers,
    #[error("the torrent engine does not take this private torrent")]
    Private,
    #[error("the torrent engine has no such torrent")]
    Unknown,
    #[error("the torrent engine cannot use this torrent: {0}")]
    Rejected(String),
    #[error("the torrent engine answered {0}: {1}")]
    Status(u16, String),
    #[error("the torrent engine is unreachable: {0}")]
    Request(#[from] reqwest::Error),
}

pub struct TorrentEngine {
    settings: EngineSettings,
    http: reqwest::Client,
}

impl TorrentEngine {
    pub fn new(settings: EngineSettings, http: reqwest::Client) -> Self {
        Self { settings, http }
    }

    pub fn accepts_control_key(&self, token: &str) -> bool {
        torrent_proto::keys_match(token, &self.settings.control_key)
    }

    /// The way into its VPN for other traffic.
    pub fn tunnel(&self) -> Tunnel {
        Tunnel {
            proxy_url: self.settings.engine_url.clone(),
            key: self.settings.control_key.clone(),
        }
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}{path}", self.settings.engine_url))
            .bearer_auth(&self.settings.control_key)
    }

    pub async fn add(&self, torrent: &AddRequest) -> Result<TorrentStatus, TorrentEngineError> {
        let request = self
            .request(Method::POST, "/v1/torrents")
            .timeout(ADD_TIMEOUT)
            .json(torrent);
        json(request).await
    }

    pub async fn torrent(&self, hash: &str) -> Result<TorrentStatus, TorrentEngineError> {
        json(self.request(Method::GET, &format!("/v1/torrents/{hash}"))).await
    }

    pub async fn remove(&self, hash: &str, delete_files: bool) -> Result<(), TorrentEngineError> {
        let request = self
            .request(Method::DELETE, &format!("/v1/torrents/{hash}"))
            .query(&[("delete_files", delete_files)]);
        match send(request).await {
            Ok(_) | Err(TorrentEngineError::Unknown) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Nothing waits for its files any more: the engine seeds it to its goal, then deletes it,
    /// unless it is `watched` and was played lately.
    pub async fn release(&self, hash: &str, watched: bool) -> Result<(), TorrentEngineError> {
        let request = self
            .request(Method::POST, &format!("/v1/torrents/{hash}/release"))
            .json(&ReleaseRequest { watched });
        match send(request).await {
            Ok(_) | Err(TorrentEngineError::Unknown) => Ok(()),
            Err(e) => Err(e),
        }
    }

    pub async fn set_paused(&self, hash: &str, paused: bool) -> Result<(), TorrentEngineError> {
        let action = if paused { "pause" } else { "resume" };
        send(self.request(Method::POST, &format!("/v1/torrents/{hash}/{action}"))).await?;
        Ok(())
    }

    /// Live seeder counts, for what the trackers answered within `wait`.
    pub async fn scrape(
        &self,
        info_hashes: Vec<String>,
        wait: Duration,
    ) -> Result<ScrapeResponse, TorrentEngineError> {
        let request = ScrapeRequest {
            info_hashes,
            wait_ms: u64::try_from(wait.as_millis()).unwrap_or(u64::MAX),
        };
        let sent = self
            .request(Method::POST, "/v1/scrape")
            .timeout(wait + STATUS_TIMEOUT)
            .json(&request);
        json(sent).await
    }

    /// Fetches the ends of a file, so playing it starts at once.
    pub async fn warm(&self, hash: &str, file: usize) -> Result<(), TorrentEngineError> {
        let path = format!("/v1/torrents/{hash}/files/{file}/warm");
        send(self.request(Method::POST, &path)).await?;
        Ok(())
    }

    // Best effort: the engine pulls on its own within a minute anyway.
    pub async fn refresh_config(&self) {
        let request = self
            .request(Method::POST, "/v1/config/refresh")
            .timeout(REFRESH_TIMEOUT);
        if let Err(error) = send(request).await {
            tracing::warn!(%error, "Could not ask the torrent engine to pull its config");
        }
    }

    pub async fn status(&self) -> Result<EngineStatus, TorrentEngineError> {
        json(
            self.request(Method::GET, "/v1/status")
                .timeout(STATUS_TIMEOUT),
        )
        .await
    }

    /// The address the outside sees traffic from the VPN come from.
    pub async fn public_ip(&self) -> Result<IpAddr, TorrentEngineError> {
        #[derive(Deserialize)]
        struct Seen {
            ip: IpAddr,
        }
        Ok(json::<Seen>(self.request(Method::GET, "/v1/vpn/ip"))
            .await?
            .ip)
    }

    pub fn stream_url(&self, hash: &str, file: usize, purpose: Purpose, expires_at: i64) -> String {
        let claims = StreamClaims {
            release_key: hash.to_string(),
            output: file,
            purpose,
            expires_at,
        };
        let token = torrent_proto::sign(self.settings.stream_secret.as_bytes(), &claims);
        format!("{}/stream/{token}", self.settings.stream_base_url)
    }
}

async fn json<T: DeserializeOwned>(request: RequestBuilder) -> Result<T, TorrentEngineError> {
    Ok(send(request).await?.json().await?)
}

async fn send(request: RequestBuilder) -> Result<Response, TorrentEngineError> {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Refusal {
        error: String,
        message: String,
    }
    let response = request.send().await?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let refusal: Refusal = response.json().await.unwrap_or_default();
    Err(match refusal.error.as_str() {
        "vpn_down" => TorrentEngineError::VpnDown(refusal.message),
        "no_peers" => TorrentEngineError::NoPeers,
        "private" => TorrentEngineError::Private,
        "unknown_torrent" => TorrentEngineError::Unknown,
        _ if status.is_client_error() && !refusal.message.is_empty() => {
            TorrentEngineError::Rejected(refusal.message)
        }
        _ => TorrentEngineError::Status(status.as_u16(), refusal.message),
    })
}
