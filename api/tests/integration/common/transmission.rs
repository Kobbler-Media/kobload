//! A Transmission that downloads two pieces each time it is looked at, from where it was told to.

use std::os::unix::fs::FileExt as _;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use tempfile::TempDir;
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

    fn download_piece(&self, state: &mut Progress) {
        let count = state.have.len();
        let Some(piece) = (0..count)
            .map(|i| (state.next + i) % count)
            .find(|p| !state.have[*p])
        else {
            return;
        };
        let (from, to) = (piece * PIECE, (piece + 1) * PIECE);
        let mut offset = 0;
        for (name, bytes) in &self.files {
            let (start, end) = (from.max(offset), to.min(offset + bytes.len()));
            if start < end {
                let path = self.dir.path().join(format!("{name}.part"));
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                let file = std::fs::OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(false)
                    .open(path)
                    .unwrap();
                file.write_all_at(
                    &bytes[start - offset..end - offset],
                    (start - offset) as u64,
                )
                .unwrap();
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
        json!({
            "hashString": HASH,
            "files": self.files.iter()
                .map(|(name, bytes)| json!({ "name": name, "length": bytes.len() }))
                .collect::<Vec<_>>(),
            "percentDone": held as f64 / state.have.len() as f64,
            "error": 0,
            "errorString": "",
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
