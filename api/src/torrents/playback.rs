//! Reads a file while Transmission is still downloading it.

use std::io::{self, SeekFrom};
use std::time::{Duration, Instant};

use bytes::{Bytes, BytesMut};
use futures::{Stream, stream};
use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _};
use tokio::time::{sleep, timeout};

use super::transmission::{File, Torrent, Transmission};

const CHUNK: u64 = 256 * 1024;
const POLL: Duration = Duration::from_millis(250);
/// Another reader of the same torrent may have moved the download elsewhere.
const ASK_AGAIN: Duration = Duration::from_secs(2);

pub struct Playback {
    transmission: Transmission,
    hash: String,
    torrent: Torrent,
    file: File,
    disk: Option<tokio::fs::File>,
    position: u64,
    end: u64,
    gap: Duration,
    asked: bool,
}

impl Playback {
    /// Reads `count` bytes of `file` from `start`, giving up once nothing comes for `gap`.
    pub fn new(
        transmission: Transmission,
        hash: String,
        torrent: Torrent,
        file: File,
        (start, count): (u64, u64),
        gap: Duration,
    ) -> Self {
        Self {
            transmission,
            hash,
            torrent,
            file,
            disk: None,
            position: start,
            end: start + count,
            gap,
            asked: false,
        }
    }

    /// Waits until the next bytes are on disk and says how many are.
    pub async fn ready(&mut self) -> io::Result<u64> {
        timeout(self.gap, self.wait())
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "no data arrived in time"))?
    }

    async fn wait(&mut self) -> io::Result<u64> {
        let offset = self.file.offset + self.position;
        let want = CHUNK.min(self.end - self.position);
        let mut stalled = Instant::now();
        loop {
            let ready = self.torrent.ready(offset, want);
            if ready > 0 {
                return Ok(ready);
            }
            if !self.asked || stalled.elapsed() > ASK_AGAIN {
                let piece = self.torrent.piece_at(offset);
                self.transmission
                    .fetch_from(&self.hash, piece)
                    .await
                    .map_err(io::Error::other)?;
                self.asked = true;
                stalled = Instant::now();
            }
            sleep(POLL).await;
            self.torrent = self
                .transmission
                .torrent(&self.hash)
                .await
                .map_err(io::Error::other)?
                .ok_or_else(|| io::Error::other("the torrent was removed"))?;
            if let Some(error) = &self.torrent.error {
                return Err(io::Error::other(error.clone()));
            }
        }
    }

    async fn open(&self) -> io::Result<tokio::fs::File> {
        let path = self
            .transmission
            .locate(&self.torrent, &self.file)
            .await
            .map_err(io::Error::other)?
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "kobload cannot see Transmission's file; is its download folder mounted?",
                )
            })?;
        tokio::fs::File::open(path).await
    }

    pub async fn next(&mut self) -> io::Result<Bytes> {
        let ready = self.ready().await?;
        let mut disk = match self.disk.take() {
            Some(disk) => disk,
            None => {
                let mut disk = self.open().await?;
                disk.seek(SeekFrom::Start(self.position)).await?;
                disk
            }
        };
        let mut buf = BytesMut::zeroed(usize::try_from(ready).map_err(io::Error::other)?);
        disk.read_exact(&mut buf).await?;
        self.disk = Some(disk);
        self.position += ready;
        Ok(buf.freeze())
    }

    /// `first` was read before the reply's headers, so that a failure could still change them.
    pub fn into_stream(self, first: Bytes) -> impl Stream<Item = io::Result<Bytes>> {
        stream::unfold((Some(self), Some(first)), |(playback, first)| async move {
            if let Some(first) = first {
                return Some((Ok(first), (playback, None)));
            }
            let mut playback = playback.filter(|p| p.position < p.end)?;
            match playback.next().await {
                Ok(bytes) => Some((Ok(bytes), (Some(playback), None))),
                Err(error) => {
                    tracing::warn!(%error, hash = playback.hash, "Transmission stream aborted");
                    // An error in the same poll as the last bytes would drop them unsent.
                    tokio::task::yield_now().await;
                    Some((Err(error), (None, None)))
                }
            }
        })
    }
}
