use std::time::Duration;

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use torrent_proto::{AddRequest, Purpose, TorrentStatus};
use tracing::debug;
use usenet_proto::OutputInfo;

use super::attempt_log::{AttemptLog, Origin, Started, Step, raw_torrent_id};
use super::length_check::{self, Served};
use super::listed_download;
use super::resolve::{StreamResolveContext, expected, lane, target};
use super::service::StreamSearchError;
use super::warm_cache::{UnavailableReason, record_availability};
use crate::engine_settings::STREAM_TTL;
use crate::repositories::stream_attempts::Change;
use crate::repositories::torrent_listings::KEY_PREFIX;
use crate::torrents::{TorrentEngine, TorrentEngineError};
use crate::usenet::outputs;
use nats_jobs::types::{StreamResolveRequest, StreamResolveResponse};

/// Peers that have the torrent answer within seconds; past this the next option is quicker.
const OPEN_TIMEOUT: Duration = Duration::from_secs(20);

pub fn outputs_of(torrent: &TorrentStatus) -> Vec<OutputInfo> {
    torrent
        .files
        .iter()
        .map(|file| OutputInfo {
            index: file.index,
            path: file.path.clone(),
            size: file.size,
        })
        .collect()
}

/// Finds the torrent's peers and files, and starts on the ends of the wanted file, so that
/// the player's first reads are already on their way.
pub async fn open(
    engine: &TorrentEngine,
    info_hash: &str,
    magnet: Option<String>,
    choose: impl FnOnce(&[OutputInfo]) -> Result<OutputInfo, String>,
) -> Result<OutputInfo, OpenError> {
    let request = AddRequest {
        info_hash: info_hash.to_string(),
        magnet,
        ..AddRequest::default()
    };
    let torrent = tokio::time::timeout(OPEN_TIMEOUT, engine.add(&request))
        .await
        .map_err(|_| TorrentEngineError::NoPeers)??;
    let file = choose(&outputs_of(&torrent)).map_err(OpenError::File)?;
    engine.warm(info_hash, file.index).await?;
    Ok(file)
}

#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error(transparent)]
    Engine(#[from] TorrentEngineError),
    #[error("{0}")]
    File(String),
}

impl OpenError {
    /// What a later search should know of this torrent; the VPN being down says nothing of it.
    pub fn verdict(&self) -> Option<UnavailableReason> {
        match self {
            Self::Engine(TorrentEngineError::NoPeers) => Some(UnavailableReason::Dead),
            Self::Engine(TorrentEngineError::Private | TorrentEngineError::Rejected(_)) => {
                Some(UnavailableReason::Blocked)
            }
            _ => None,
        }
    }
}

pub async fn resolve(
    ctx: &StreamResolveContext<'_>,
    request: &StreamResolveRequest,
) -> Result<StreamResolveResponse, StreamSearchError> {
    let failed = |message: &str| StreamSearchError::DebridError(message.to_string());
    let info_hash = request
        .release_key
        .as_deref()
        .map(str::to_lowercase)
        .ok_or_else(|| failed("A torrent release_key must be provided"))?;
    let log = AttemptLog::start(
        ctx.pool,
        Started {
            provider_id: request.debrid_provider_id,
            origin: if lane(request).is_user() {
                Origin::Play
            } else {
                Origin::Warm
            },
            release_key: &info_hash,
            file_id: request.file_id,
            release_title: request.release_title.as_deref(),
            file_name: request.file_name.as_deref(),
        },
    )
    .await;
    let served = if info_hash.starts_with(KEY_PREFIX) {
        listed_download::serve(ctx, &info_hash, request).await
    } else if let Some(engine) = ctx.debrid_providers.torrent_engine() {
        serve(ctx, &engine, &info_hash, request).await
    } else {
        Err("The torrent engine is not configured".to_string())
    };
    match served {
        Ok(response) if !response.cached => {
            let change = Change {
                status: Some("caching"),
                cached: Some(false),
                torrent_id: response.torrent_id.as_deref().map(raw_torrent_id),
                ..Default::default()
            };
            let message = "Waiting for Transmission to download the start";
            log.record(Step::Caching, message, change).await;
            Ok(response)
        }
        Ok(response) => {
            log.record(
                Step::Ready,
                format!("Stream ready: {}", response.filename),
                Change {
                    status: Some("ready"),
                    progress: Some(1.0),
                    ..Default::default()
                },
            )
            .await;
            Ok(response)
        }
        Err(message) => {
            log.record(Step::Failed, &message, Change::failed(&message))
                .await;
            Err(StreamSearchError::DebridError(message))
        }
    }
}

async fn serve(
    ctx: &StreamResolveContext<'_>,
    engine: &TorrentEngine,
    info_hash: &str,
    request: &StreamResolveRequest,
) -> Result<StreamResolveResponse, String> {
    let wanted = target(request);
    let opened = open(engine, info_hash, request.magnet_url.clone(), |files| {
        outputs::choose(files, request.file_id, &wanted)
            .cloned()
            .map_err(|e| e.to_string())
    })
    .await;
    let file = match opened {
        Ok(file) => file,
        Err(error) => {
            if let Some(verdict) = error.verdict() {
                record_availability(
                    ctx.pool,
                    info_hash,
                    request.debrid_provider_id,
                    Some(verdict),
                )
                .await;
            }
            debug!(%error, info_hash, "Could not open a torrent");
            return Err(error.to_string());
        }
    };
    let playable = playable(engine, info_hash, info_hash, &file);
    let expiry = (OffsetDateTime::now_utc() + STREAM_TTL).unix_timestamp();
    // Read as warming: only a play makes the engine keep the whole torrent.
    let served = Served {
        release_key: info_hash,
        release_title: request.release_title.as_deref(),
        url: &engine.stream_url(info_hash, file.index, Purpose::Warm, expiry),
        filename: &playable.filename,
        filesize: playable.filesize,
    };
    if let Some(fake) =
        length_check::refusal(ctx.pool, ctx.http_client, expected(request), &served).await
    {
        return Err(fake);
    }
    Ok(playable)
}

/// How a player gets `file` of a torrent the engine has.
pub fn playable(
    engine: &TorrentEngine,
    info_hash: &str,
    release_key: &str,
    file: &OutputInfo,
) -> StreamResolveResponse {
    let expires_at = OffsetDateTime::now_utc() + STREAM_TTL;
    let expiry = expires_at.unix_timestamp();
    StreamResolveResponse {
        stream_url: engine.stream_url(info_hash, file.index, Purpose::Play, expiry),
        cache_url: None,
        filename: outputs::filename(file),
        filesize: i64::try_from(file.size).unwrap_or(i64::MAX),
        mime_type: None,
        expires_at: expires_at.format(&Rfc3339).ok(),
        cached: true,
        torrent_id: None,
        release_key: Some(release_key.to_string()),
        file_id: i32::try_from(file.index).ok(),
    }
}
