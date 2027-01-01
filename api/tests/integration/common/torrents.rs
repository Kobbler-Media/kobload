//! A stand-in torrent engine that speaks torrent-proto.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kobload_api::engine_settings::EngineSettings;
use kobload_api::torrents::TorrentEngine;
use serde_json::json;
use torrent_proto::{
    AddRequest, ReleaseRequest, ScrapeRequest, ScrapeResponse, SwarmCounts, TorrentFile,
    TorrentState, TorrentStatus,
};

pub const CONTROL_KEY: &str = "torrent-control-key-torrent-control-key";
pub const STREAM_SECRET: &str = "torrent-stream-secret-torrent-stream-secret";

#[derive(Default)]
pub struct MockTorrents {
    pub url: String,
    pub seeders: Mutex<HashMap<String, u32>>,
    /// The files of each torrent somebody shares.
    pub shared: Mutex<HashMap<String, Vec<(String, u64)>>>,
    /// Torrents whose peers send nothing.
    pub stalled: Mutex<Vec<String>>,
    pub added: Mutex<Vec<AddRequest>>,
    pub warmed: Mutex<Vec<(String, usize)>>,
    pub scraped: Mutex<Vec<String>>,
    pub streamed: Mutex<Vec<torrent_proto::StreamClaims>>,
    /// Torrents flagged private inside, whatever their site says.
    pub private: Mutex<Vec<String>>,
    /// What the engine reports of each torrent it was given.
    pub jobs: Mutex<HashMap<String, TorrentStatus>>,
    pub removed: Mutex<Vec<(String, bool)>>,
    pub released: Mutex<Vec<String>>,
    /// Released, but for somebody watching.
    pub watched: Mutex<Vec<String>>,
}

type Engine = State<Arc<MockTorrents>>;

/// A site's download link, answering with the "torrent" `hash`.
pub async fn torrent_link(hash: &'static str) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/get.torrent", listener.local_addr().unwrap());
    let app = Router::new().route("/get.torrent", get(move || async move { hash }));
    tokio::spawn(async move { axum::serve(listener, app).await.ok() });
    url
}

async fn scrape(State(mock): Engine, Json(ask): Json<ScrapeRequest>) -> Json<ScrapeResponse> {
    mock.scraped.lock().unwrap().extend(ask.info_hashes.clone());
    let seeders = mock.seeders.lock().unwrap();
    let count = |hash: String| {
        let seeders = *seeders.get(&hash)?;
        Some((
            hash,
            SwarmCounts {
                seeders,
                leechers: 0,
            },
        ))
    };
    Json(ask.info_hashes.into_iter().filter_map(count).collect())
}

async fn add(State(mock): Engine, Json(mut request): Json<AddRequest>) -> Response {
    // A test's .torrent is just its hash.
    if let Some(torrent) = &request.torrent_base64 {
        request.info_hash = String::from_utf8(STANDARD.decode(torrent).unwrap()).unwrap();
    } else if request.info_hash.is_empty() {
        let magnet = request.magnet.clone().unwrap_or_default();
        request.info_hash = magnet
            .split("btih:")
            .nth(1)
            .map(|rest| rest.chars().take(40).collect())
            .unwrap_or_default();
    }
    mock.added.lock().unwrap().push(request.clone());
    let refused = if request.private {
        request.torrent_base64.is_none()
    } else {
        mock.private.lock().unwrap().contains(&request.info_hash)
    };
    if refused {
        let refusal = json!({ "error": "private", "message": "private torrent" });
        return (StatusCode::FORBIDDEN, Json(refusal)).into_response();
    }
    let Some(files) = mock.shared.lock().unwrap().get(&request.info_hash).cloned() else {
        let refusal = json!({ "error": "no_peers", "message": "no peer had it" });
        return (StatusCode::GATEWAY_TIMEOUT, Json(refusal)).into_response();
    };
    let status = TorrentStatus {
        info_hash: request.info_hash.clone(),
        name: "torrent".to_string(),
        category: request.category,
        state: TorrentState::Idle,
        total_bytes: files.iter().map(|f| f.1).sum(),
        downloaded_bytes: 0,
        uploaded_bytes: 0,
        download_bps: 0,
        upload_bps: 0,
        peers: 1,
        seeding_seconds: 0,
        stalled_seconds: 0,
        tracker_error: None,
        storage: "/downloads/torrents".to_string(),
        files: files
            .into_iter()
            .enumerate()
            .map(|(index, (path, size))| TorrentFile { index, path, size })
            .collect(),
    };
    let mut jobs = mock.jobs.lock().unwrap();
    jobs.insert(request.info_hash, status.clone());
    Json(status).into_response()
}

async fn job(State(mock): Engine, Path(hash): Path<String>) -> Response {
    match mock.jobs.lock().unwrap().get(&hash) {
        Some(status) => Json(status.clone()).into_response(),
        None => {
            let refusal = json!({ "error": "unknown_torrent", "message": "unknown" });
            (StatusCode::NOT_FOUND, Json(refusal)).into_response()
        }
    }
}

async fn remove(
    State(mock): Engine,
    Path(hash): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> StatusCode {
    let delete_data = query.values().any(|v| v == "true");
    mock.removed.lock().unwrap().push((hash, delete_data));
    StatusCode::NO_CONTENT
}

async fn release(
    State(mock): Engine,
    Path(hash): Path<String>,
    Json(release): Json<ReleaseRequest>,
) -> StatusCode {
    let released = if release.watched {
        &mock.watched
    } else {
        &mock.released
    };
    released.lock().unwrap().push(hash);
    StatusCode::NO_CONTENT
}

async fn warm(State(mock): Engine, Path(warmed): Path<(String, usize)>) -> StatusCode {
    mock.warmed.lock().unwrap().push(warmed);
    StatusCode::NO_CONTENT
}

async fn stream(State(mock): Engine, Path(token): Path<String>) -> Response {
    let claims = torrent_proto::verify(STREAM_SECRET.as_bytes(), &token, 0).unwrap();
    let stalled = mock.stalled.lock().unwrap().contains(&claims.release_key);
    mock.streamed.lock().unwrap().push(claims);
    if stalled {
        return StatusCode::GATEWAY_TIMEOUT.into_response();
    }
    vec![0u8; 1000].into_response()
}

impl MockTorrents {
    pub async fn start() -> Arc<Self> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock = Arc::new(Self {
            url: format!("http://{}", listener.local_addr().unwrap()),
            ..Self::default()
        });
        let app = Router::new()
            .route("/v1/scrape", post(scrape))
            .route("/v1/torrents", post(add))
            .route("/v1/torrents/{hash}", get(job).delete(remove))
            .route("/v1/torrents/{hash}/release", post(release))
            .route("/v1/torrents/{hash}/files/{file}/warm", post(warm))
            .route("/stream/{token}", get(stream))
            .with_state(mock.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.ok() });
        mock
    }

    pub fn engine(&self) -> Arc<TorrentEngine> {
        let settings = EngineSettings {
            engine_url: self.url.clone(),
            stream_base_url: self.url.clone(),
            control_key: CONTROL_KEY.to_string(),
            stream_secret: STREAM_SECRET.to_string(),
        };
        Arc::new(TorrentEngine::new(
            settings,
            super::local_only_http_client(),
        ))
    }

    /// A torrent `seeders` peers share, holding `files`.
    pub fn share(&self, hash: &str, seeders: u32, files: &[&str]) {
        self.seeders
            .lock()
            .unwrap()
            .insert(hash.to_string(), seeders);
        let files = files
            .iter()
            .map(|f| (f.to_string(), 2_000_000_000))
            .collect();
        self.shared.lock().unwrap().insert(hash.to_string(), files);
    }
}
