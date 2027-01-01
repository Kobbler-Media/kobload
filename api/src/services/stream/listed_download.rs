//! Plays a listing as an ordinary download, with its site's seeding rules, that is watched while it
//! runs.

use std::time::{Duration, Instant};

use sqlx::PgPool;
use tokio::sync::Mutex;
use torrent_proto::TorrentStatus;
use uuid::Uuid;

use super::resolve::{StreamResolveContext, lane, target};
use super::{swarm_resolve, transmission_resolve};
use crate::helpers::download_url_context_for_indexer_source;
use crate::repositories::torrent_listings::{self, Listing};
use crate::repositories::{clients, downloads, watch};
use crate::services::client_route::{TORRENT_ENGINE, picked_client};
use crate::services::downloads::{DownloadServiceContext, DownloadSubmission, submit_download};
use crate::torrents::{StreamWith, TorrentEngine, TorrentEngineError, TorrentSettings};
use crate::types::DownloadClientConfig;
use crate::usenet::outputs::{self, Target};
use nats_jobs::types::{StreamResolveRequest, StreamResolveResponse};

/// A tracker that lets us in names peers within this.
const PEERS_WAIT: Duration = Duration::from_secs(8);
const POLL: Duration = Duration::from_millis(250);

/// Two plays of one listing must not download it twice.
static SUBMITTING: Mutex<()> = Mutex::const_new(());

/// What a listing was downloaded with.
pub struct Given {
    pub client: DownloadClientConfig,
    pub hash: String,
}

/// The download app a listing was given to, if that still has a record of it.
pub async fn given(pool: &PgPool, listing: &Listing) -> Result<Option<Given>, String> {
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
    let client = clients::get_enabled_client_by_id(pool, client_id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(client.map(|client| Given { client, hash }))
}

async fn on_engine(
    engine: &TorrentEngine,
    hash: &str,
) -> Result<Option<TorrentStatus>, TorrentEngineError> {
    match engine.torrent(hash).await {
        Ok(torrent) => Ok(Some(torrent)),
        Err(TorrentEngineError::Unknown) => Ok(None),
        Err(error) => Err(error),
    }
}

async fn transmission_client(pool: &PgPool) -> Result<DownloadClientConfig, String> {
    let settings = TorrentSettings::load(pool)
        .await
        .map_err(|e| e.to_string())?;
    if settings.stream_with == StreamWith::Engine {
        return Err("Streaming through Transmission is switched off".to_string());
    }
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

/// The app the listing's site names, if it names one that works.
async fn picked(
    ctx: &StreamResolveContext<'_>,
    listing: &Listing,
) -> Result<Option<DownloadClientConfig>, String> {
    let Some(id) = listing.indexer_source_id else {
        return Ok(None);
    };
    let site = watch::get_indexer_source_by_id(ctx.pool, id)
        .await
        .map_err(|e| e.to_string())?;
    match site {
        Some(site) => picked_client(ctx.pool, ctx.indexers, &site)
            .await
            .map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

async fn submit(
    ctx: &StreamResolveContext<'_>,
    listing: &Listing,
    client_id: Option<Uuid>,
) -> Result<Uuid, String> {
    let submission = DownloadSubmission {
        source: listing.indexer.clone(),
        protocol: "torrent".to_string(),
        name: listing.title.clone(),
        download_url: listing.download_url.clone(),
        download_client_id: client_id,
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
            .unwrap_or_else(|| "The download app did not take the torrent yet".to_string())),
    }
}

async fn still_there(ctx: &StreamResolveContext<'_>, given: &Given) -> Result<bool, String> {
    if given.client.client_type != TORRENT_ENGINE {
        return transmission_resolve::has(ctx.http_client, given).await;
    }
    let engine = engine(ctx)?;
    let torrent = on_engine(&engine, &given.hash).await;
    Ok(torrent.map_err(|e| e.to_string())?.is_some())
}

fn engine(ctx: &StreamResolveContext<'_>) -> Result<std::sync::Arc<TorrentEngine>, String> {
    ctx.debrid_providers
        .torrent_engine()
        .ok_or_else(|| "The torrent engine is not configured".to_string())
}

async fn start(
    ctx: &StreamResolveContext<'_>,
    key: &str,
    speculative: bool,
) -> Result<Given, String> {
    let _one_at_a_time = SUBMITTING.lock().await;
    let mut listing = torrent_listings::get(ctx.pool, key)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("That torrent is no longer listed; search again")?;
    let picked = picked(ctx, &listing).await?;
    // The site's choice is left to the submission, which knows what to do when it cannot be used.
    let client_id = match picked {
        Some(_) => None,
        None => Some(transmission_client(ctx.pool).await?.id),
    };
    if let Some(given) = given(ctx.pool, &listing).await?
        && still_there(ctx, &given).await?
    {
        return Ok(given);
    }
    // Taking a private torrent is a promise to seed it.
    if speculative {
        return Err("This torrent only starts once someone plays it".to_string());
    }
    let id = submit(ctx, &listing, client_id).await?;
    torrent_listings::set_download(ctx.pool, key, id)
        .await
        .map_err(|e| e.to_string())?;
    listing.download_id = Some(id);
    let given = given(ctx.pool, &listing)
        .await?
        .ok_or("The download app lost the torrent")?;
    if given.client.client_type == TORRENT_ENGINE {
        // Nothing will import it, so how long it stays is up to whoever watches it.
        engine(ctx)?
            .release(&given.hash, true)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(given)
}

fn turned_away(torrent: &TorrentStatus) -> Option<&str> {
    let joined = torrent.peers > 0 || torrent.state.is_complete();
    torrent.tracker_error.as_deref().filter(|_| !joined)
}

/// The torrent once it has someone to fetch from.
async fn joined(engine: &TorrentEngine, hash: &str) -> Result<TorrentStatus, String> {
    let deadline = Instant::now() + PEERS_WAIT;
    loop {
        let torrent = engine.torrent(hash).await.map_err(|e| e.to_string())?;
        if let Some(error) = turned_away(&torrent) {
            return Err(format!(
                "The torrent engine cannot join this torrent: {error}"
            ));
        }
        if torrent.peers > 0 || torrent.state.is_complete() {
            return Ok(torrent);
        }
        if Instant::now() >= deadline {
            return Err(
                "Nobody has shared any of this torrent yet. The torrent engine keeps trying, so \
                 you can try it again in a moment."
                    .to_string(),
            );
        }
        tokio::time::sleep(POLL).await;
    }
}

pub async fn serve(
    ctx: &StreamResolveContext<'_>,
    key: &str,
    request: &StreamResolveRequest,
) -> Result<StreamResolveResponse, String> {
    let given = start(ctx, key, !lane(request).is_user()).await?;
    if given.client.client_type != TORRENT_ENGINE {
        return transmission_resolve::serve(ctx, given, key, request).await;
    }
    let engine = engine(ctx)?;
    let torrent = joined(&engine, &given.hash).await?;
    let files = swarm_resolve::outputs_of(&torrent);
    let file =
        outputs::choose(&files, request.file_id, &target(request)).map_err(|e| e.to_string())?;
    Ok(swarm_resolve::playable(&engine, &given.hash, key, file))
}

/// Whether what a listing was started as could play `target` this moment.
pub async fn plays_now(
    pool: &PgPool,
    http: &reqwest::Client,
    engine: Option<&TorrentEngine>,
    key: &str,
    target: &Target,
) -> Result<bool, String> {
    let Some(listing) = torrent_listings::get(pool, key)
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(false);
    };
    let Some(given) = given(pool, &listing).await? else {
        return Ok(false);
    };
    if given.client.client_type != TORRENT_ENGINE {
        return transmission_resolve::plays_now(http, given, target).await;
    }
    let Some(engine) = engine else {
        return Ok(false);
    };
    // The engine fetches what a player asks for first, so having someone to ask is enough.
    let torrent = on_engine(engine, &given.hash)
        .await
        .map_err(|e| e.to_string())?;
    Ok(torrent.is_some_and(|t| t.peers > 0 || t.state.is_complete()))
}
