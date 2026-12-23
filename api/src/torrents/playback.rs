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
/// Once headers are sent there is no status left to answer with, only a cut.
const MID_STREAM_GAP: Duration = Duration::from_secs(45);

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
            self.refresh().await?;
        }
    }

    async fn refresh(&mut self) -> io::Result<()> {
        self.torrent = self
            .transmission
            .torrent(&self.hash)
            .await
            .map_err(io::Error::other)?
            .ok_or_else(|| io::Error::other("the torrent was removed"))?;
        // A network mount only looks for what changed since when a file is opened, and
        // finishing may have moved it.
        self.disk = None;
        match &self.torrent.error {
            Some(error) => Err(io::Error::other(error.clone())),
            None => Ok(()),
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
        let mut unread = None;
        let read = timeout(self.gap, async {
            loop {
                let ready = self.wait().await?;
                match self.read(ready).await {
                    // The mount can lag behind what Transmission says it wrote.
                    Err(error) => unread = Some(error),
                    read => return read,
                }
                sleep(POLL).await;
                self.refresh().await?;
            }
        })
        .await;
        read.unwrap_or_else(|_| {
            Err(unread.unwrap_or_else(|| {
                io::Error::new(io::ErrorKind::TimedOut, "no data arrived in time")
            }))
        })
    }

    async fn read(&mut self, ready: u64) -> io::Result<Bytes> {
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
    pub fn into_stream(mut self, first: Bytes) -> impl Stream<Item = io::Result<Bytes>> {
        self.gap = MID_STREAM_GAP;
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
