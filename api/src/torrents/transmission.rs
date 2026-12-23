//! What streaming needs of Transmission: which pieces it has, and which it should fetch next.

use std::path::{Component, Path, PathBuf};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use crate::download_clients::DownloadClientError;
use crate::download_clients::transmission::transmission_rpc;
use crate::types::DownloadClientConfig;

#[derive(Clone)]
pub struct Transmission {
    http: reqwest::Client,
    client: DownloadClientConfig,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub name: String,
    pub len: u64,
    /// Where the file starts in the torrent.
    pub offset: u64,
}

#[derive(Debug, Clone)]
pub struct Torrent {
    pub files: Vec<File>,
    pub complete: bool,
    pub error: Option<String>,
    download_dir: PathBuf,
    piece_size: u64,
    pieces: Vec<u8>,
}

impl Torrent {
    fn parse(torrent: &Value) -> Option<Self> {
        let mut offset = 0;
        let files = torrent["files"]
            .as_array()?
            .iter()
            .map(|file| {
                let len = file["length"].as_u64()?;
                let start = offset;
                offset += len;
                Some(File {
                    name: file["name"].as_str()?.to_string(),
                    len,
                    offset: start,
                })
            })
            .collect::<Option<_>>()?;
        Some(Self {
            files,
            complete: torrent["percentDone"].as_f64() == Some(1.0),
            // 3 is a local error (disk full, files gone); 1 and 2 are a tracker's complaints.
            error: (torrent["error"].as_i64() == Some(3)).then(|| {
                torrent["errorString"]
                    .as_str()
                    .unwrap_or("error")
                    .to_string()
            }),
            download_dir: torrent["downloadDir"].as_str()?.into(),
            piece_size: torrent["pieceSize"].as_u64()?,
            pieces: STANDARD.decode(torrent["pieces"].as_str()?).ok()?,
        })
    }

    pub fn piece_at(&self, offset: u64) -> u64 {
        offset / self.piece_size.max(1)
    }

    fn has(&self, piece: u64) -> bool {
        let byte = usize::try_from(piece / 8)
            .ok()
            .and_then(|i| self.pieces.get(i));
        self.complete || byte.is_some_and(|b| b >> (7 - piece % 8) & 1 == 1)
    }

    /// How many bytes from `offset` are on disk without a gap, looking no further than `most`.
    pub fn ready(&self, offset: u64, most: u64) -> u64 {
        let end = offset + most;
        let mut at = offset;
        while at < end && self.has(self.piece_at(at)) {
            at = (self.piece_at(at) + 1) * self.piece_size.max(1);
        }
        at.min(end) - offset
    }
}

impl Transmission {
    pub fn new(http: reqwest::Client, client: DownloadClientConfig) -> Self {
        Self { http, client }
    }

    async fn call(&self, method: &str, arguments: Value) -> Result<Value, DownloadClientError> {
        let reply = transmission_rpc(
            &self.http,
            &self.client.base_url,
            self.client.username.as_deref(),
            self.client.password.as_deref(),
            None,
            json!({ "method": method, "arguments": arguments }),
        )
        .await?;
        match reply["result"].as_str() {
            Some("success") => Ok(reply["arguments"].clone()),
            other => Err(DownloadClientError::Message(format!(
                "Transmission refused {method}: {}",
                other.unwrap_or("no result")
            ))),
        }
    }

    /// `None` when Transmission does not have it.
    pub async fn torrent(&self, hash: &str) -> Result<Option<Torrent>, DownloadClientError> {
        let fields = [
            "files",
            "percentDone",
            "error",
            "errorString",
            "downloadDir",
            "pieceSize",
            "pieces",
        ];
        let reply = self
            .call("torrent-get", json!({ "ids": [hash], "fields": fields }))
            .await?;
        Ok(reply["torrents"].get(0).and_then(Torrent::parse))
    }

    /// Fetches the pieces in order from `piece`, and the rest after them.
    pub async fn fetch_from(&self, hash: &str, piece: u64) -> Result<(), DownloadClientError> {
        let arguments = json!({
            "ids": [hash],
            "sequential_download": true,
            "sequential_download_from_piece": piece,
        });
        self.call("torrent-set", arguments).await.map(drop)
    }

    /// Starts it ahead of Transmission's download queue.
    pub async fn start_now(&self, hash: &str) -> Result<(), DownloadClientError> {
        self.call("torrent-start-now", json!({ "ids": [hash] }))
            .await
            .map(drop)
    }

    /// Where the file is: an unfinished one can have its own directory and suffix.
    pub async fn locate(
        &self,
        torrent: &Torrent,
        file: &File,
    ) -> Result<Option<PathBuf>, DownloadClientError> {
        let name = Path::new(&file.name);
        if !name.components().all(|c| matches!(c, Component::Normal(_))) {
            return Ok(None);
        }
        let session = self.call("session-get", json!({})).await?;
        let mut dirs = vec![torrent.download_dir.clone()];
        if session["incomplete-dir-enabled"].as_bool() == Some(true)
            && let Some(dir) = session["incomplete-dir"].as_str()
        {
            dirs.push(dir.into());
        }
        for dir in dirs {
            for suffix in ["", ".part"] {
                let mut path = dir.join(name).into_os_string();
                path.push(suffix);
                if tokio::fs::metadata(&path).await.is_ok_and(|m| m.is_file()) {
                    return Ok(Some(path.into()));
                }
            }
        }
        Ok(None)
    }
}
