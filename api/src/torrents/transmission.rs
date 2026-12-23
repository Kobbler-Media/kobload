//! What streaming needs of Transmission: which pieces it has, and which it should fetch next.

use std::path::{Component, Path, PathBuf};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use time::OffsetDateTime;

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

/// A player reads this much before the first picture.
const HEAD: u64 = 1024 * 1024;
/// Enough to reach the index of an MP4 that keeps it at the end.
const TAIL: u64 = 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Torrent {
    pub files: Vec<File>,
    /// Everything wanted has arrived, though its last pieces may not be checked yet.
    pub arrived: bool,
    pub progress: f64,
    /// Bytes per second.
    pub speed: i64,
    pub peers: u64,
    /// Received so far, checked or not.
    pub received: u64,
    /// Its own trouble: a full disk, files gone.
    pub error: Option<String>,
    pub tracker_error: Option<String>,
    active_at: i64,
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
        let number = |field: &str| torrent[field].as_i64().unwrap_or_default();
        let bytes = |field: &str| torrent[field].as_u64().unwrap_or_default();
        let message = torrent["errorString"].as_str().unwrap_or("error");
        let error = |of: &[i64]| of.contains(&number("error")).then(|| message.to_string());
        let progress = torrent["percentDone"].as_f64().unwrap_or_default();
        Some(Self {
            files,
            arrived: progress >= 1.0,
            progress,
            speed: number("rateDownload"),
            peers: bytes("peersSendingToUs"),
            received: bytes("haveValid") + bytes("haveUnchecked"),
            error: error(&[3]),
            tracker_error: error(&[1, 2]),
            active_at: number("activityDate").max(number("startDate")),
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
        byte.is_some_and(|b| b >> (7 - piece % 8) & 1 == 1)
    }

    /// Where in `file` the first byte is that a player needs to start and is not here yet.
    pub fn missing_to_start(&self, file: &File) -> Option<u64> {
        let index_at_end = Path::new(&file.name)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| ["mp4", "m4v", "mov"].contains(&e.to_lowercase().as_str()));
        let head = (0, HEAD.min(file.len));
        let tail = (file.len.saturating_sub(TAIL), file.len);
        [Some(head), index_at_end.then_some(tail)]
            .into_iter()
            .flatten()
            .find_map(|(from, to)| {
                let here = self.ready(file.offset + from, to - from);
                (from + here < to).then_some(from + here)
            })
    }

    pub fn idle_seconds(&self) -> i64 {
        OffsetDateTime::now_utc().unix_timestamp() - self.active_at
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
            "haveValid",
            "haveUnchecked",
            "rateDownload",
            "peersSendingToUs",
            "activityDate",
            "startDate",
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
        let mut dirs = Vec::new();
        // First, as a finished file is only partly in the other while it is being moved there.
        if session["incomplete-dir-enabled"].as_bool() == Some(true)
            && let Some(dir) = session["incomplete-dir"].as_str()
        {
            dirs.push(dir.into());
        }
        dirs.push(torrent.download_dir.clone());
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
