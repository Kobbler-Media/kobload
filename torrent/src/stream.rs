use std::io::{self, SeekFrom};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method};
use axum::response::Response;
use bytes::{Bytes, BytesMut};
use engine_kit::Head;
use futures_util::stream;
use kob_torrent::swarm::FileReader;
use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _};
use tokio::time::timeout;
use torrent_proto::Purpose;

use crate::entry::Reading;
use crate::error::Error;
use crate::library::now;
use crate::state::AppState;

const CHUNK: usize = 256 * 1024;

pub async fn stream(
    State(state): State<AppState>,
    method: Method,
    Path(token): Path<String>,
    headers: HeaderMap,
) -> Result<Response, Error> {
    let claims = torrent_proto::verify(&state.stream_secret, &token, now()).map_err(|error| {
        if let Some(held_back) = state.refused_tokens.due(Instant::now()) {
            tracing::warn!(%error, held_back, "stream token refused");
        }
        Error::Token
    })?;
    let entry = state.engine.library.get(&claims.release_key)?;
    let file = claims.output;
    if !entry.has_file(file) {
        return Err(Error::UnknownFile);
    }
    let meta = &entry.torrent.meta().files[file];
    let path = meta.path.last().map_or("", String::as_str);
    let (reply, start, count) = match engine_kit::head(&headers, path, meta.len) {
        Head::Unsatisfiable(response) => return Ok(response?),
        Head::Serve {
            reply,
            start,
            count,
            ..
        } => (reply, start, count),
    };
    if method == Method::HEAD || count == 0 {
        return Ok(reply.body(Body::empty())?);
    }
    let reading = entry.read(file, claims.purpose == Purpose::Play, now());
    let mut reader = entry.torrent.reader(file)?;
    reader.seek(SeekFrom::Start(start)).await?;
    let mut pump = Pump {
        reader,
        remaining: count,
        gap: state.byte_gap,
        _reading: reading,
    };
    // Before the headers, so a swarm that has nothing still changes the status.
    let first = pump.next().await.map_err(|error| {
        tracing::warn!(%error, hash = claims.release_key, file, start, "stream refused");
        Error::Stalled
    })?;
    Ok(reply.body(pump.into_body(first))?)
}

struct Pump {
    reader: FileReader,
    remaining: u64,
    gap: Duration,
    _reading: Reading,
}

impl Pump {
    async fn next(&mut self) -> io::Result<Bytes> {
        let want = usize::try_from(self.remaining).map_or(CHUNK, |r| r.min(CHUNK));
        let mut buf = BytesMut::zeroed(want);
        let read = timeout(self.gap, self.reader.read(&mut buf))
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "no data arrived in time"))??;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        buf.truncate(read);
        self.remaining -= read as u64;
        Ok(buf.freeze())
    }

    fn into_body(self, first: Bytes) -> Body {
        Body::from_stream(stream::unfold(
            (Some(self), Some(first)),
            |(pump, first)| async move {
                if let Some(first) = first {
                    return Some((Ok(first), (pump, None)));
                }
                let mut pump = pump.filter(|p| p.remaining > 0)?;
                match pump.next().await {
                    Ok(bytes) => Some((Ok(bytes), (Some(pump), None))),
                    Err(error) => {
                        tracing::warn!(%error, left = pump.remaining, "stream aborted");
                        // An error in the same poll as the last bytes would drop them unsent.
                        tokio::task::yield_now().await;
                        Some((Err(error), (None, None)))
                    }
                }
            },
        ))
    }
}
