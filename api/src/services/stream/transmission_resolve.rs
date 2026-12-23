//! Plays a torrent on Transmission: an ordinary download, with its indexer's seeding rules, that
//! is watched while it runs.

use std::time::Duration;

use rand::RngExt as _;
use sqlx::PgPool;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tokio::sync::Mutex;
use torrent_proto::{Purpose, StreamClaims};
use usenet_proto::OutputInfo;
use uuid::Uuid;

use super::resolve::{StreamResolveContext, lane, target};
use crate::engine_settings::STREAM_TTL;
use crate::helpers::download_url_context_for_indexer_source;
use crate::repositories::torrent_listings::{self, Listing};
use crate::repositories::{app_settings, clients, downloads};
use crate::services::downloads::{DownloadServiceContext, DownloadSubmission, submit_download};
use crate::torrents::playback::Playback;
use crate::torrents::transmission::{Torrent, Transmission};
use crate::torrents::{StreamWith, TorrentSettings};
use crate::types::DownloadClientConfig;
use crate::usenet::outputs;
use nats_jobs::types::{StreamResolveRequest, StreamResolveResponse};

pub const STREAM_PATH: &str = "/api/v1/stream/transmission";
/// A magnet has to find its file list first.
const FILES_WAIT: Duration = Duration::from_secs(20);
/// Past this the next option is quicker; the download carries on either way.
const START_WAIT: Duration = Duration::from_secs(25);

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

async fn with_files(started: &Started) -> Result<Torrent, String> {
    let listed = async {
        loop {
            match started.transmission.torrent(&started.hash).await {
                Ok(Some(torrent)) if !torrent.files.is_empty() => return Ok(torrent),
                Ok(Some(_)) => tokio::time::sleep(Duration::from_millis(500)).await,
                Ok(None) => return Err("Transmission lost the torrent".to_string()),
                Err(error) => return Err(error.to_string()),
            }
        }
    };
    tokio::time::timeout(FILES_WAIT, listed)
        .await
        .map_err(|_| "No peer sent the torrent's file list in time".to_string())?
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
    let torrent = with_files(&started).await?;
    let files: Vec<OutputInfo> = torrent
        .files
        .iter()
        .enumerate()
        .map(|(index, file)| OutputInfo {
            index,
            path: file.name.clone(),
            size: file.len,
        })
        .collect();
    let chosen =
        outputs::choose(&files, request.file_id, &target(request)).map_err(|e| e.to_string())?;
    let file = torrent.files[chosen.index].clone();
    if !torrent.complete {
        started
            .transmission
            .start_now(&started.hash)
            .await
            .map_err(|e| e.to_string())?;
    }
    Playback::new(
        started.transmission,
        started.hash,
        torrent,
        file,
        (0, chosen.size),
        START_WAIT,
    )
    .ready()
    .await
    .map_err(|e| format!("Transmission has not started on it: {e}"))?;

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
        filename: outputs::filename(chosen),
        filesize: i64::try_from(chosen.size).unwrap_or(i64::MAX),
        mime_type: None,
        expires_at: expires_at.format(&Rfc3339).ok(),
        cached: true,
        torrent_id: None,
        release_key: Some(key.to_string()),
        file_id: i32::try_from(chosen.index).ok(),
    })
}
