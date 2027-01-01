use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use http_body_util::BodyExt as _;
use kob_torrent::net::{Network, NetworkConfig, NetworkOptions};
use kobload_torrent::{AppState, Engine, LibraryOptions, router};
use torrent_proto::{
    AddRequest, EngineConfig, Purpose, StreamClaims, TorrentState, TorrentStatus, sign,
};
use tower::ServiceExt as _;

use crate::seeder::Seeder;

pub const CONTROL: &str = "control-key";
pub const SECRET: &str = "stream-secret";

/// The service on loopback, without a VPN.
pub struct Service {
    pub engine: Arc<Engine>,
    pub app: Router,
    pub dir: Arc<tempfile::TempDir>,
}

pub fn options(dir: &tempfile::TempDir) -> LibraryOptions {
    LibraryOptions {
        data_dir: dir.path().join("data"),
        download_dir: dir.path().join("downloads"),
        free_space_floor: 0,
        direct_port: free_port(),
    }
}

async fn loopback(config: NetworkConfig) -> Network {
    let options = NetworkOptions {
        loopback_only: true,
        ..NetworkOptions::default()
    };
    Network::start(config, options).await.unwrap()
}

/// Free a moment ago.
pub fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

impl Service {
    pub async fn new() -> Self {
        Self::with(EngineConfig {
            keep_days: 7,
            ..EngineConfig::default()
        })
        .await
    }

    pub async fn with(config: EngineConfig) -> Self {
        Self::at(Arc::new(tempfile::tempdir().unwrap()), config).await
    }

    pub async fn at(dir: Arc<tempfile::TempDir>, config: EngineConfig) -> Self {
        Self::start(dir, config, false).await
    }

    /// Announces to the trackers of its torrents.
    pub async fn announcing(dir: Arc<tempfile::TempDir>, config: EngineConfig) -> Self {
        Self::start(dir, config, true).await
    }

    async fn start(dir: Arc<tempfile::TempDir>, config: EngineConfig, trackers: bool) -> Self {
        let vpn = loopback(NetworkConfig::default()).await;
        Self::behind(vpn, dir, config, trackers).await
    }

    /// The VPN carries nothing; the server's own connection works.
    pub async fn without_vpn(dir: Arc<tempfile::TempDir>, config: EngineConfig) -> Self {
        let vpn = loopback(NetworkConfig {
            hold: Some("no VPN".to_owned()),
            ..NetworkConfig::default()
        });
        Self::behind(vpn.await, dir, config, true).await
    }

    async fn behind(
        vpn: Network,
        dir: Arc<tempfile::TempDir>,
        config: EngineConfig,
        trackers: bool,
    ) -> Self {
        let direct = loopback(NetworkConfig::default()).await;
        let engine = Engine::start_on(vpn, direct, options(&dir), config, |swarm| {
            swarm.enable_dht = false;
            swarm.enable_trackers = trackers;
            swarm.allow_local_trackers = true;
        })
        .await
        .unwrap();
        Self::around(engine, dir)
    }

    pub fn around(engine: Engine, dir: Arc<tempfile::TempDir>) -> Self {
        let engine = Arc::new(engine);
        let state = AppState::new(Arc::clone(&engine), CONTROL, SECRET)
            .with_byte_gap(Duration::from_secs(2));
        Self {
            engine,
            app: router(state),
            dir,
        }
    }

    pub async fn call(&self, request: Request<Body>) -> (StatusCode, Vec<u8>) {
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, body.to_vec())
    }

    pub async fn control(&self, method: &str, path: &str, body: &str) -> (StatusCode, Vec<u8>) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::AUTHORIZATION, format!("Bearer {CONTROL}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_owned()))
            .unwrap();
        self.call(request).await
    }

    pub async fn add(&self, request: &AddRequest) -> (StatusCode, Vec<u8>) {
        let body = serde_json::to_string(request).unwrap();
        self.control("POST", "/v1/torrents", &body).await
    }

    pub async fn add_magnet(&self, seeder: &Seeder, category: Option<&str>) -> TorrentStatus {
        let (status, body) = self
            .add(&AddRequest {
                info_hash: seeder.info_hash.clone(),
                magnet: Some(seeder.magnet()),
                category: category.map(str::to_owned),
                ..AddRequest::default()
            })
            .await;
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        serde_json::from_slice(&body).unwrap()
    }

    pub async fn status(&self, hash: &str) -> TorrentStatus {
        let (status, body) = self
            .control("GET", &format!("/v1/torrents/{hash}"), "")
            .await;
        assert_eq!(status, StatusCode::OK);
        serde_json::from_slice(&body).unwrap()
    }

    pub async fn wait_for(&self, hash: &str, state: TorrentState) -> TorrentStatus {
        for _ in 0..200 {
            let status = self.status(hash).await;
            if status.state == state {
                return status;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("never {state:?}: {:?}", self.status(hash).await);
    }

    pub async fn stream(
        &self,
        hash: &str,
        file: usize,
        purpose: Purpose,
        range: Option<&str>,
    ) -> Response {
        let token = sign(
            SECRET.as_bytes(),
            &StreamClaims {
                release_key: hash.to_owned(),
                output: file,
                purpose,
                expires_at: i64::MAX,
            },
        );
        let mut request = Request::builder().uri(format!("/stream/{token}"));
        if let Some(range) = range {
            request = request.header(header::RANGE, range);
        }
        let request = request.body(Body::empty()).unwrap();
        self.app.clone().oneshot(request).await.unwrap()
    }

    pub async fn read(&self, hash: &str, file: usize, range: Option<&str>) -> Vec<u8> {
        let response = self.stream(hash, file, Purpose::Play, range).await;
        assert!(response.status().is_success(), "{}", response.status());
        let body = response.into_body().collect().await.unwrap();
        body.to_bytes().to_vec()
    }
}
