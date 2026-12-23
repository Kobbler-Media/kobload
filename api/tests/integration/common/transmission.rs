//! A Transmission that downloads two pieces each time it is looked at, from where it was told to.

use std::ops::RangeInclusive;
use std::os::unix::fs::FileExt as _;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use tempfile::TempDir;
use time::OffsetDateTime;
use tokio::net::TcpListener;

pub const HASH: &str = "aaf840d62ec159122abc0804c18324768b807b80";
const PIECE: usize = 64 * 1024;

pub struct MockTransmission {
    pub url: String,
    files: Vec<(String, Vec<u8>)>,
    dir: TempDir,
    state: Mutex<Progress>,
}

#[derive(Default)]
struct Progress {
    calls: Vec<(String, Value)>,
    added: bool,
    next: usize,
    have: Vec<bool>,
    /// Pieces no peer sends for now.
    held: Option<RangeInclusive<usize>>,
    idle_minutes: i64,
    error: (u8, String),
    /// How long a finished piece takes to show on kobload's side of a network mount.
    mount_lag: Duration,
}

impl MockTransmission {
    pub async fn start(files: &[(&str, usize)]) -> Arc<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut seed = 0_u32;
        let files: Vec<(String, Vec<u8>)> = files
            .iter()
            .map(|(name, len)| {
                let bytes = (0..*len)
                    .map(|_| {
                        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                        (seed >> 16) as u8
                    })
                    .collect();
                (name.to_string(), bytes)
            })
            .collect();
        let total: usize = files.iter().map(|(_, b)| b.len()).sum();
        let mock = Arc::new(Self {
            url: format!("http://{}", listener.local_addr().unwrap()),
            files,
            dir: tempfile::tempdir().unwrap(),
            state: Mutex::new(Progress {
                have: vec![false; total.div_ceil(PIECE)],
                ..Default::default()
            }),
        });
        let app = Router::new()
            .route("/transmission/rpc", post(rpc))
            .with_state(mock.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.ok() });
        mock
    }

    pub fn bytes(&self, file: usize) -> &[u8] {
        &self.files[file].1
    }

    pub fn calls_to(&self, method: &str) -> Vec<Value> {
        let state = self.state.lock().unwrap();
        let calls = state.calls.iter().filter(|(m, _)| m == method);
        calls.map(|(_, args)| args.clone()).collect()
    }

    pub fn pieces_held(&self) -> usize {
        let state = self.state.lock().unwrap();
        state.have.iter().filter(|h| **h).count()
    }

    /// The pieces that hold these bytes of a file.
    pub fn pieces_of(&self, file: usize, bytes: RangeInclusive<usize>) -> RangeInclusive<usize> {
        let offset: usize = self.files[..file].iter().map(|(_, b)| b.len()).sum();
        (offset + bytes.start()) / PIECE..=(offset + bytes.end()) / PIECE
    }

    pub fn hold(&self, pieces: RangeInclusive<usize>) {
        self.state.lock().unwrap().held = Some(pieces);
    }

    pub fn release(&self) {
        self.state.lock().unwrap().held = None;
    }

    pub fn go_idle(&self, minutes: i64) {
        self.state.lock().unwrap().idle_minutes = minutes;
    }

    /// 2 is a tracker's error, 3 a local one.
    pub fn fail(&self, code: u8, message: &str) {
        self.state.lock().unwrap().error = (code, message.to_string());
    }

    pub fn lag_mount(&self, by: Duration) {
        self.state.lock().unwrap().mount_lag = by;
    }

    fn download_piece(&self, state: &mut Progress) {
        let count = state.have.len();
        let Some(piece) = (0..count)
            .map(|i| (state.next + i) % count)
            .find(|p| !state.have[*p] && !state.held.as_ref().is_some_and(|h| h.contains(p)))
        else {
            return;
        };
        let (from, to) = (piece * PIECE, (piece + 1) * PIECE);
        let mut offset = 0;
        for (name, bytes) in &self.files {
            let (start, end) = (from.max(offset), to.min(offset + bytes.len()));
            if start < end {
                let path = self.dir.path().join(format!("{name}.part"));
                let data = bytes[start - offset..end - offset].to_vec();
                let at = (start - offset) as u64;
                let write = move || {
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    std::fs::OpenOptions::new()
                        .create(true)
                        .write(true)
                        .truncate(false)
                        .open(path)
                        .unwrap()
                        .write_all_at(&data, at)
                        .unwrap();
                };
                let lag = state.mount_lag;
                if lag.is_zero() {
                    write();
                } else {
                    std::thread::spawn(move || {
                        std::thread::sleep(lag);
                        write();
                    });
                }
            }
            offset += bytes.len();
        }
        state.have[piece] = true;
        state.next = piece + 1;
    }

    fn torrent(&self, state: &mut Progress) -> Value {
        self.download_piece(state);
        self.download_piece(state);
        let mut pieces = vec![0_u8; state.have.len().div_ceil(8)];
        for (i, _) in state.have.iter().enumerate().filter(|(_, h)| **h) {
            pieces[i / 8] |= 128 >> (i % 8);
        }
        let held = state.have.iter().filter(|h| **h).count();
        let active = OffsetDateTime::now_utc().unix_timestamp() - state.idle_minutes * 60;
        json!({
            "hashString": HASH,
            "files": self.files.iter()
                .map(|(name, bytes)| json!({ "name": name, "length": bytes.len() }))
                .collect::<Vec<_>>(),
            "percentDone": held as f64 / state.have.len() as f64,
            "error": state.error.0,
            "errorString": state.error.1,
            "haveValid": held * PIECE,
            "haveUnchecked": 0,
            "rateDownload": if state.idle_minutes == 0 { 1_500_000 } else { 0 },
            "peersSendingToUs": if state.idle_minutes == 0 { 3 } else { 0 },
            "activityDate": active,
            "startDate": active,
            "downloadDir": self.dir.path(),
            "pieceSize": PIECE,
            "pieces": STANDARD.encode(pieces),
        })
    }
}

async fn rpc(State(mock): State<Arc<MockTransmission>>, Json(body): Json<Value>) -> Json<Value> {
    let method = body["method"].as_str().unwrap().to_string();
    let args = body["arguments"].clone();
    let mut state = mock.state.lock().unwrap();
    let reply = match method.as_str() {
        "torrent-add" => {
            state.added = true;
            json!({ "torrent-added": { "hashString": HASH } })
        }
        "torrent-set" => {
            if let Some(piece) = args["sequential_download_from_piece"].as_u64() {
                state.next = piece as usize;
            }
            json!({})
        }
        "torrent-get" if state.added => json!({ "torrents": [mock.torrent(&mut state)] }),
        "torrent-get" => json!({ "torrents": [] }),
        "session-get" => json!({ "incomplete-dir-enabled": false }),
        _ => json!({}),
    };
    state.calls.push((method, args));
    Json(json!({ "result": "success", "arguments": reply }))
}
