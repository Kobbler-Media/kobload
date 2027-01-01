//! Plays a download from Transmission while it runs.

use std::time::{Duration, Instant};

use rand::RngExt as _;
use sqlx::PgPool;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use torrent_proto::{Purpose, StreamClaims};
use usenet_proto::OutputInfo;

use super::listed_download::{Given, given};
use super::resolve::{StreamResolveContext, target};
use crate::debrid::DebridProviderType;
use crate::engine_settings::STREAM_TTL;
use crate::repositories::app_settings;
use crate::repositories::torrent_listings::{self, Listing};
use crate::services::client_route::TORRENT_ENGINE;
use crate::torrents::playback::Playback;
use crate::torrents::transmission::{File, Torrent, Transmission};
use crate::usenet::outputs::{self, Target};
use nats_jobs::types::{StreamResolveRequest, StreamResolveResponse};

pub const STREAM_PATH: &str = "/api/v1/stream/transmission";
/// A healthy swarm starts within this; past it the viewer is shown how the download goes.
const START_WAIT: Duration = Duration::from_secs(8);
const POLL: Duration = Duration::from_millis(250);
/// Another reader of the same torrent may have moved the download elsewhere.
const ASK_AGAIN: Duration = Duration::from_secs(2);
const STALLED_AFTER_SECONDS: i64 = 3 * 60;

struct Started {
    transmission: Transmission,
    hash: String,
}

/// The key that signs stream URLs, made on first use.
pub async fn stream_secret(pool: &PgPool) -> Result<String, String> {
    let key = app_settings::keys::TRANSMISSION_STREAM_SECRET;
    let read = || async {
        app_settings::get_as::<_, Option<String>>(pool, key)
            .await
            .map_err(|e| e.to_string())
    };
    if let Some(secret) = read().await? {
        return Ok(secret);
    }
    let fresh = const_hex::encode(rand::rng().random::<[u8; 32]>());
    app_settings::set_if_absent(pool, key, &serde_json::json!(fresh))
        .await
        .map_err(|e| e.to_string())?;
    read().await?.ok_or_else(|| "no stream secret".to_string())
}

impl Started {
    fn new(http: &reqwest::Client, given: Given) -> Self {
        Self {
            transmission: Transmission::new(http.clone(), given.client),
            hash: given.hash,
        }
    }
}

/// Whether Transmission still has what it was given.
pub async fn has(http: &reqwest::Client, given: &Given) -> Result<bool, String> {
    let torrent = Transmission::new(http.clone(), given.client.clone())
        .torrent(&given.hash)
        .await
        .map_err(|e| e.to_string())?;
    Ok(torrent.is_some())
}

/// The download a listing was given to Transmission as, if it is still there.
pub async fn started(
    pool: &PgPool,
    http: &reqwest::Client,
    listing: &Listing,
) -> Result<Option<(Transmission, String, Torrent)>, String> {
    let Some(given) = given(pool, listing).await? else {
        return Ok(None);
    };
    if given.client.client_type == TORRENT_ENGINE {
        return Ok(None);
    }
    let Started { transmission, hash } = Started::new(http, given);
    let torrent = transmission
        .torrent(&hash)
        .await
        .map_err(|e| e.to_string())?;
    Ok(torrent.map(|torrent| (transmission, hash, torrent)))
}

fn outputs_of(torrent: &Torrent) -> Vec<OutputInfo> {
    torrent
        .files
        .iter()
        .enumerate()
        .map(|(index, file)| OutputInfo {
            index,
            path: file.name.clone(),
            size: file.len,
        })
        .collect()
}

async fn torrent_of(started: &Started) -> Result<Torrent, String> {
    let torrent = started
        .transmission
        .torrent(&started.hash)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Transmission lost the torrent")?;
    match torrent.error {
        Some(error) => Err(format!("Transmission stopped: {error}")),
        None => Ok(torrent),
    }
}

/// Fetches what `file` still needs to start. `true` when that is all here.
async fn fetch_start(started: &Started, torrent: &Torrent, file: &File) -> Result<bool, String> {
    let Some(missing) = torrent.missing_to_start(file) else {
        return Ok(true);
    };
    started
        .transmission
        .fetch_from(&started.hash, torrent.piece_at(file.offset + missing))
        .await
        .map_err(|e| e.to_string())?;
    Ok(false)
}

/// Whether `target` could play from Transmission this moment.
pub async fn plays_now(
    http: &reqwest::Client,
    given: Given,
    target: &Target,
) -> Result<bool, String> {
    let Started { transmission, hash } = Started::new(http, given);
    let Some(torrent) = transmission
        .torrent(&hash)
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(false);
    };
    let files = outputs_of(&torrent);
    let chosen = outputs::choose(&files, None, target).map_err(|e| e.to_string())?;
    Ok(torrent.error.is_none()
        && torrent
            .missing_to_start(&torrent.files[chosen.index])
            .is_none())
}

pub struct Waiting {
    pub progress: f32,
    pub speed: i64,
    pub message: String,
}

pub enum StartStatus {
    Ready,
    Waiting(Waiting),
    Failed(String),
}

fn megabytes(bytes: i64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let megabytes = bytes as f64 / 1_000_000.0;
    format!("{megabytes:.1} MB/s")
}

fn waiting(torrent: &Torrent) -> StartStatus {
    if torrent.idle_seconds() > STALLED_AFTER_SECONDS {
        let why = torrent
            .tracker_error
            .as_ref()
            .map_or_else(String::new, |e| format!(" The tracker says: {e}."));
        return StartStatus::Failed(format!(
            "Nobody has sent any of this torrent for {} minutes.{why} It stays in Transmission, \
             so you can try it again later.",
            torrent.idle_seconds() / 60
        ));
    }
    let message = if torrent.files.is_empty() {
        "Transmission is asking peers what is in this torrent".to_string()
    } else if torrent.peers == 0 {
        "Transmission is looking for peers".to_string()
    } else {
        format!(
            "Transmission is downloading at {} and waiting for the start of the video",
            megabytes(torrent.speed)
        )
    };
    #[allow(clippy::cast_possible_truncation)]
    StartStatus::Waiting(Waiting {
        progress: torrent.progress as f32,
        speed: torrent.speed,
        message,
    })
}

/// What a wait is known by: the listing, and the file once the torrent has named its files.
fn wait_id(key: &str, file: Option<usize>) -> String {
    let file = file.map_or_else(String::new, |index| format!(".{index}"));
    DebridProviderType::Torrent.prefixed_id(&format!("{key}{file}"))
}

/// How a wait is going, by the id its resolve answered with.
pub async fn start_status(
    pool: &PgPool,
    http: &reqwest::Client,
    id: &str,
) -> Result<StartStatus, String> {
    let (key, file) = id
        .split_once('.')
        .map_or((id, None), |(key, file)| (key, file.parse().ok()));
    let listing = torrent_listings::get(pool, key)
        .await
        .map_err(|e| e.to_string())?;
    let found = match &listing {
        Some(listing) => started(pool, http, listing).await?,
        None => None,
    };
    let Some((transmission, hash, torrent)) = found else {
        return Ok(StartStatus::Failed(
            "The torrent was removed from Transmission".to_string(),
        ));
    };
    if let Some(error) = &torrent.error {
        return Ok(StartStatus::Failed(format!(
            "Transmission stopped: {error}"
        )));
    }
    let started = Started { transmission, hash };
    let ready = match file.and_then(|index: usize| torrent.files.get(index)) {
        Some(file) => fetch_start(&started, &torrent, file).await?,
        // Which file it is takes the whole request, so that is made again.
        None => !torrent.files.is_empty(),
    };
    Ok(if ready {
        StartStatus::Ready
    } else {
        waiting(&torrent)
    })
}

fn not_yet(key: &str, file: Option<&OutputInfo>) -> StreamResolveResponse {
    let index = file.map(|f| f.index);
    StreamResolveResponse {
        stream_url: String::new(),
        cache_url: None,
        filename: file.map_or_else(|| key.to_string(), outputs::filename),
        filesize: file.map_or(0, |f| i64::try_from(f.size).unwrap_or(i64::MAX)),
        mime_type: None,
        expires_at: None,
        cached: false,
        torrent_id: Some(wait_id(key, index)),
        release_key: Some(key.to_string()),
        file_id: index.and_then(|i| i32::try_from(i).ok()),
    }
}

pub async fn serve(
    ctx: &StreamResolveContext<'_>,
    given: Given,
    key: &str,
    request: &StreamResolveRequest,
) -> Result<StreamResolveResponse, String> {
    let started = Started::new(ctx.http_client, given);
    let deadline = Instant::now() + START_WAIT;
    let mut asked_at: Option<Instant> = None;
    let mut hurried = false;
    let (torrent, chosen) = loop {
        let torrent = torrent_of(&started).await?;
        let files = outputs_of(&torrent);
        let chosen = if files.is_empty() {
            None
        } else {
            let chosen = outputs::choose(&files, request.file_id, &target(request));
            Some(chosen.map_err(|e| e.to_string())?.clone())
        };
        if !hurried && !torrent.arrived {
            started
                .transmission
                .start_now(&started.hash)
                .await
                .map_err(|e| e.to_string())?;
            hurried = true;
        }
        if let Some(chosen) = &chosen {
            let file = &torrent.files[chosen.index];
            let playable = if asked_at.is_none_or(|at| at.elapsed() > ASK_AGAIN) {
                asked_at = Some(Instant::now());
                fetch_start(&started, &torrent, file).await?
            } else {
                torrent.missing_to_start(file).is_none()
            };
            if playable {
                break (torrent, chosen.clone());
            }
        }
        if Instant::now() >= deadline {
            return match waiting(&torrent) {
                StartStatus::Failed(message) => Err(message),
                _ => Ok(not_yet(key, chosen.as_ref())),
            };
        }
        tokio::time::sleep(POLL).await;
    };
    // Says so if the file cannot be read, before a player is sent to it.
    Playback::new(
        started.transmission,
        started.hash,
        torrent.clone(),
        torrent.files[chosen.index].clone(),
        (0, chosen.size.min(1)),
        START_WAIT,
    )
    .next()
    .await
    .map_err(|e| format!("Kobload cannot read what Transmission downloaded: {e}"))?;

    let expires_at = OffsetDateTime::now_utc() + STREAM_TTL;
    let claims = StreamClaims {
        release_key: key.to_string(),
        output: chosen.index,
        purpose: Purpose::Play,
        expires_at: expires_at.unix_timestamp(),
    };
    let token = torrent_proto::sign(stream_secret(ctx.pool).await?.as_bytes(), &claims);
    Ok(StreamResolveResponse {
        stream_url: format!(
            "{}{STREAM_PATH}/{token}",
            ctx.public_base_url.trim_end_matches('/')
        ),
        cache_url: None,
        filename: outputs::filename(&chosen),
        filesize: i64::try_from(chosen.size).unwrap_or(i64::MAX),
        mime_type: None,
        expires_at: expires_at.format(&Rfc3339).ok(),
        cached: true,
        torrent_id: None,
        release_key: Some(key.to_string()),
        file_id: i32::try_from(chosen.index).ok(),
    })
}
