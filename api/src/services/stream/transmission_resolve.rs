//! Plays a torrent on Transmission: an ordinary download, with its indexer's seeding rules, that
//! is watched while it runs.

use std::time::{Duration, Instant};

use rand::RngExt as _;
use sqlx::PgPool;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tokio::sync::Mutex;
use torrent_proto::{Purpose, StreamClaims};
use usenet_proto::OutputInfo;
use uuid::Uuid;

use super::resolve::{StreamResolveContext, lane, target};
use crate::debrid::DebridProviderType;
use crate::engine_settings::STREAM_TTL;
use crate::helpers::download_url_context_for_indexer_source;
use crate::repositories::torrent_listings::{self, Listing};
use crate::repositories::{app_settings, clients, downloads};
use crate::services::downloads::{DownloadServiceContext, DownloadSubmission, submit_download};
use crate::torrents::playback::Playback;
use crate::torrents::transmission::{File, Torrent, Transmission};
use crate::torrents::{StreamWith, TorrentSettings};
use crate::types::DownloadClientConfig;
use crate::usenet::outputs::{self, Target};
use nats_jobs::types::{StreamResolveRequest, StreamResolveResponse};

pub const STREAM_PATH: &str = "/api/v1/stream/transmission";
/// A healthy swarm starts within this; past it the viewer is shown how the download goes.
const START_WAIT: Duration = Duration::from_secs(8);
const POLL: Duration = Duration::from_millis(250);
/// Another reader of the same torrent may have moved the download elsewhere.
const ASK_AGAIN: Duration = Duration::from_secs(2);
const STALLED_AFTER_SECONDS: i64 = 3 * 60;

/// Two plays of one listing must not download it twice.
static SUBMITTING: Mutex<()> = Mutex::const_new(());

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

/// The download a listing was given to Transmission as, if it is still there.
pub async fn started(
    pool: &PgPool,
    http: &reqwest::Client,
    listing: &Listing,
) -> Result<Option<(Transmission, String, Torrent)>, String> {
    let Some(id) = listing.download_id else {
        return Ok(None);
    };
    let Some(download) = downloads::get_download_detail(pool, id)
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(None);
    };
    let (Some(client_id), Some(hash)) = (download.download_client_id, download.external_id) else {
        return Ok(None);
    };
    let Some(client) = clients::get_enabled_client_by_id(pool, client_id)
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(None);
    };
    let transmission = Transmission::new(http.clone(), client);
    let torrent = transmission
        .torrent(&hash)
        .await
        .map_err(|e| e.to_string())?;
    Ok(torrent.map(|torrent| (transmission, hash, torrent)))
}

async fn transmission_client(pool: &PgPool) -> Result<DownloadClientConfig, String> {
    let mut found: Vec<DownloadClientConfig> = clients::list_clients(pool)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|c| c.enabled && c.client_type == "transmission")
        .collect();
    found.sort_by_key(|c| !c.is_default);
    found
        .into_iter()
        .next()
        .ok_or_else(|| "No Transmission download client is set up".to_string())
}

async fn submit(
    ctx: &StreamResolveContext<'_>,
    listing: &Listing,
    client_id: Uuid,
) -> Result<Uuid, String> {
    let submission = DownloadSubmission {
        source: listing.indexer.clone(),
        protocol: "torrent".to_string(),
        name: listing.title.clone(),
        download_url: listing.download_url.clone(),
        download_client_id: Some(client_id),
        callback_url: Some(String::new()),
        auth_token: None,
        metadata: serde_json::json!({}),
        release_payload: None,
        api_key_id: None,
        url_context: download_url_context_for_indexer_source(ctx.pool, listing.indexer_source_id)
            .await?,
        indexer_source_id: listing.indexer_source_id,
        quality_profile_id: None,
        media_kind: None,
        skip_duplicate_url: false,
    };
    let service = DownloadServiceContext {
        pool: ctx.pool,
        http_client: ctx.http_client,
        download_events: ctx.download_events,
        download_clients: ctx.download_clients,
        indexers: ctx.indexers,
    };
    let outcome = submit_download(&service, submission)
        .await
        .map_err(|e| e.to_string())?;
    match outcome.external_id {
        Some(_) => Ok(outcome.id),
        None => Err(outcome
            .error
            .unwrap_or_else(|| "Transmission did not take the torrent yet".to_string())),
    }
}

async fn start(
    ctx: &StreamResolveContext<'_>,
    key: &str,
    speculative: bool,
) -> Result<Started, String> {
    let _one_at_a_time = SUBMITTING.lock().await;
    let mut listing = torrent_listings::get(ctx.pool, key)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("That torrent is no longer listed; search again")?;
    if let Some((transmission, hash, _)) = started(ctx.pool, ctx.http_client, &listing).await? {
        return Ok(Started { transmission, hash });
    }
    // Taking a private torrent is a promise to seed it.
    if speculative {
        return Err("A Transmission torrent only starts once someone plays it".to_string());
    }
    let client = transmission_client(ctx.pool).await?;
    let id = submit(ctx, &listing, client.id).await?;
    torrent_listings::set_download(ctx.pool, key, id)
        .await
        .map_err(|e| e.to_string())?;
    listing.download_id = Some(id);
    let (transmission, hash, _) = started(ctx.pool, ctx.http_client, &listing)
        .await?
        .ok_or("Transmission lost the torrent")?;
    Ok(Started { transmission, hash })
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

/// Whether what a listing was started as could play `target` this moment.
pub async fn plays_now(
    pool: &PgPool,
    http: &reqwest::Client,
    key: &str,
    target: &Target,
) -> Result<bool, String> {
    let Some(listing) = torrent_listings::get(pool, key)
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(false);
    };
    let Some((_, _, torrent)) = started(pool, http, &listing).await? else {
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
    key: &str,
    request: &StreamResolveRequest,
) -> Result<StreamResolveResponse, String> {
    let settings = TorrentSettings::load(ctx.pool)
        .await
        .map_err(|e| e.to_string())?;
    if settings.stream_with == StreamWith::Engine {
        return Err("Streaming through Transmission is switched off".to_string());
    }
    let started = start(ctx, key, !lane(request).is_user()).await?;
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
