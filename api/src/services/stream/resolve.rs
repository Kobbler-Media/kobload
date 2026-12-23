//! Stream resolve service — converts a stream option into a direct playable URL.

use sqlx::PgPool;
use tokio::sync::broadcast;
use tracing::{debug, info};
use uuid::Uuid;

use crate::debrid::throttle;
use crate::debrid::{
    DebridProvider, DebridProviderResolver, DebridProviderType, DebridTorrentStatus, Lane,
    Throttled,
};
use nats_jobs::types::{StreamPriority, StreamResolveRequest, StreamResolveResponse};

use super::attempt_log::{AttemptLog, Origin, Started, Step};
use super::flight::{self, Acquired, FlightContext, Job, REFUSED_MESSAGE};
use super::length_check::{self, Served};
use super::service::StreamSearchError;
use super::warm_cache::{self, WarmCacheEntry, WarmCacheKey};
use crate::download_clients::DownloadClientResolver;
use crate::indexers::IndexerResolver;
use crate::repositories::stream_attempts::Change;
use crate::repositories::usenet_releases::{self, UsenetRelease};
use crate::types::DownloadStreamEvent;
use crate::usenet::outputs::Target;
use crate::video_length::Expected;

const USENET_KEY_PREFIX: &str = "nzb-";

/// Maximum time to wait for a torrent to become ready (120 seconds).
/// Uncached content may take time to download on the debrid provider.
const RESOLVE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// Poll interval when waiting for torrent readiness.
const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(500);

/// Context dependencies for stream resolve.
pub struct StreamResolveContext<'a> {
    pub pool: &'a PgPool,
    pub http_client: &'a reqwest::Client,
    pub debrid_providers: &'a dyn DebridProviderResolver,
    pub download_clients: &'a dyn DownloadClientResolver,
    pub indexers: &'a dyn IndexerResolver,
    pub download_events: &'a broadcast::Sender<DownloadStreamEvent>,
    pub public_base_url: &'a str,
}

/// Debrid provider config from DB.
pub struct ProviderConfig {
    pub provider_type: String,
    pub api_key: String,
}

/// Resolve a stream option into a direct playable URL.
///
/// For torrents: add magnet -> select files -> unrestrict link.
/// For usenet (TorBox): add NZB -> poll until ready -> get download link.
pub async fn stream_resolve(
    ctx: &StreamResolveContext<'_>,
    request: &StreamResolveRequest,
) -> Result<StreamResolveResponse, StreamSearchError> {
    let play = super::plays::begin(ctx.pool, request).await;
    let result = resolve_any(ctx, request).await;
    super::plays::finish(ctx.pool, play, &result).await;
    result
}

async fn resolve_any(
    ctx: &StreamResolveContext<'_>,
    request: &StreamResolveRequest,
) -> Result<StreamResolveResponse, StreamSearchError> {
    let provider_config = load_provider_config(ctx.pool, request.debrid_provider_id).await?;

    let provider_type =
        DebridProviderType::parse(&provider_config.provider_type).ok_or_else(|| {
            StreamSearchError::DebridError(format!(
                "Unknown provider type: {}",
                provider_config.provider_type
            ))
        })?;

    let provider = ctx.debrid_providers.get(&provider_type);

    if provider_type == DebridProviderType::Torrent {
        super::swarm_resolve::resolve(ctx, request).await
    } else if provider_type == DebridProviderType::Usenet {
        super::usenet_resolve::resolve(ctx, provider, &provider_config.api_key, request).await
    } else if let Some(nzb_ref) = &request.nzb_ref {
        let release = usenet_releases::get(ctx.pool, nzb_ref)
            .await
            .map_err(|e| StreamSearchError::Database(e.to_string()))?
            .ok_or_else(|| {
                StreamSearchError::DebridError(format!(
                    "No NZB listed as {}/{}; search again",
                    nzb_ref.indexer_id, nzb_ref.guid
                ))
            })?;
        let handler = Throttled::new(provider, &provider_config.api_key, lane(request));
        let _session = handler
            .lane()
            .is_user()
            .then(|| handler.gate().user_session());
        resolve_usenet(
            ctx,
            &handler,
            &provider_config.api_key,
            release,
            expected(request),
        )
        .await
    } else if let Some(release_key) = request
        .release_key
        .as_deref()
        .filter(|k| !k.starts_with(USENET_KEY_PREFIX))
    {
        let flight = FlightContext {
            pool: ctx.pool.clone(),
            http_client: ctx.http_client.clone(),
            provider,
            provider_type,
            api_key: provider_config.api_key,
        };
        resolve_torrent(&flight, &release_key.to_lowercase(), request).await
    } else {
        Err(StreamSearchError::DebridError(
            "A torrent release_key or an nzb_ref must be provided".to_string(),
        ))
    }
}

pub(super) fn lane(request: &StreamResolveRequest) -> Lane {
    match request.priority.unwrap_or_default() {
        StreamPriority::User => Lane::user(),
        StreamPriority::Warm => Lane::background(),
    }
}

pub(super) fn expected(request: &StreamResolveRequest) -> Expected {
    Expected::for_stream(request.episode, request.runtime_minutes)
}

/// Which file of a release the request is for, when it does not name one.
pub(super) fn target(request: &StreamResolveRequest) -> Target {
    if let Some(episode) = request.episode {
        return Target::for_episode(episode);
    }
    [&request.file_name, &request.release_title]
        .into_iter()
        .flatten()
        .map(|t| Target::from_title(t))
        .find(|t| *t != Target::Largest)
        .unwrap_or(Target::Largest)
}

async fn resolve_torrent(
    ctx: &FlightContext,
    info_hash: &str,
    request: &StreamResolveRequest,
) -> Result<StreamResolveResponse, StreamSearchError> {
    let log = AttemptLog::start(
        &ctx.pool,
        Started {
            provider_id: request.debrid_provider_id,
            origin: if lane(request).is_user() {
                Origin::Play
            } else {
                Origin::Warm
            },
            release_key: info_hash,
            file_id: request.file_id,
            release_title: request.release_title.as_deref(),
            file_name: request.file_name.as_deref(),
        },
    )
    .await;
    let warm_key = WarmCacheKey {
        debrid_provider_id: request.debrid_provider_id,
        release_key: info_hash.to_string(),
        file_id: request.file_id,
    };
    if let Some(WarmCacheEntry::Ready {
        stream_url,
        filename,
        filesize,
        mime_type,
        expires_at,
        torrent_id,
        ..
    }) = warm_cache::lookup(&warm_key)
    {
        info!(info_hash = %info_hash, "Warm cache hit (Ready) — returning pre-resolved stream URL");
        log.record(
            Step::WarmHit,
            format!("Already resolved by cache warming: {filename}"),
            Change {
                status: Some("ready"),
                cached: Some(true),
                progress: Some(1.0),
                torrent_id: Some(super::attempt_log::raw_torrent_id(&torrent_id)),
                ..Default::default()
            },
        )
        .await;
        return Ok(StreamResolveResponse {
            stream_url,
            filename,
            filesize,
            mime_type,
            expires_at,
            cached: true,
            torrent_id: Some(torrent_id),
            release_key: Some(info_hash.to_string()),
            cache_url: None,
            file_id: request.file_id,
        });
    }

    let lane = lane(request);
    let _session = lane
        .is_user()
        .then(|| throttle::gate(ctx.provider_type, &ctx.api_key).user_session());

    flight::claim(request.debrid_provider_id, info_hash);
    let job = Job {
        provider_id: request.debrid_provider_id,
        info_hash: info_hash.to_string(),
        file_id: request.file_id,
        file_name: request.file_name.clone(),
        magnet: request
            .magnet_url
            .clone()
            .unwrap_or_else(|| format!("magnet:?xt=urn:btih:{info_hash}")),
        release_title: request.release_title.clone(),
        want_link: true,
        expected: expected(request),
        log,
    };
    match flight::acquire(ctx, job, lane).await {
        Acquired::Ready { link, torrent_id } => {
            warm_cache::store_ready(warm_key, &link, &torrent_id, ctx.provider_type);
            Ok(StreamResolveResponse {
                stream_url: link.stream_url,
                filename: link.filename,
                filesize: link.filesize,
                mime_type: link.mime_type,
                expires_at: link.expires_at,
                cached: true,
                torrent_id: Some(torrent_id),
                release_key: Some(info_hash.to_string()),
                cache_url: None,
                file_id: request.file_id,
            })
        }
        Acquired::Pending { torrent_id, .. } => {
            info!(torrent_id = %torrent_id, "Torrent not cached, returning for client-side polling");
            length_check::awaiting(
                request.debrid_provider_id,
                &torrent_id,
                info_hash,
                request.release_title.as_deref(),
                expected(request),
            );
            Ok(StreamResolveResponse {
                stream_url: String::new(),
                filename: info_hash.to_string(),
                filesize: 0,
                mime_type: None,
                expires_at: None,
                cached: false,
                torrent_id: Some(ctx.provider_type.prefixed_id(&torrent_id)),
                release_key: Some(info_hash.to_string()),
                cache_url: None,
                file_id: request.file_id,
            })
        }
        Acquired::Refused => Err(StreamSearchError::DebridError(REFUSED_MESSAGE.to_string())),
        Acquired::Deferred => Err(StreamSearchError::DebridError(
            crate::debrid::DebridError::AddsDeferred.to_string(),
        )),
        Acquired::Failed { message } => Err(StreamSearchError::DebridError(message)),
    }
}

/// Resolve usenet content via TorBox: add NZB -> poll -> get link.
async fn resolve_usenet(
    ctx: &StreamResolveContext<'_>,
    handler: &dyn DebridProvider,
    api_key: &str,
    release: UsenetRelease,
    expected: Expected,
) -> Result<StreamResolveResponse, StreamSearchError> {
    info!("Adding NZB to debrid provider");

    let download_id = handler
        .add_nzb(ctx.http_client, api_key, &release.download_url)
        .await
        .map_err(|e| StreamSearchError::DebridError(format!("Failed to add NZB: {e}")))?;

    debug!(download_id = %download_id, "NZB added, polling for readiness");

    // Poll until ready
    let deadline = tokio::time::Instant::now() + RESOLVE_TIMEOUT;
    loop {
        let status = handler
            .get_usenet_download(ctx.http_client, api_key, &download_id)
            .await
            .map_err(|e| {
                StreamSearchError::DebridError(format!("Failed to get usenet status: {e}"))
            })?;

        match status.status {
            DebridTorrentStatus::Ready | DebridTorrentStatus::Cached => {
                let link = status.links.first().ok_or_else(|| {
                    StreamSearchError::DebridError(
                        "Usenet download ready but no links available".to_string(),
                    )
                })?;

                // Unrestrict the link
                let unrestricted = handler
                    .unrestrict_link(ctx.http_client, api_key, link)
                    .await
                    .map_err(|e| {
                        StreamSearchError::DebridError(format!(
                            "Failed to unrestrict usenet link: {e}"
                        ))
                    })?;

                let served = Served {
                    release_key: release.release_key.as_deref().unwrap_or(&download_id),
                    release_title: release.release_title.as_deref(),
                    url: &unrestricted.url,
                    filename: &unrestricted.filename,
                    filesize: unrestricted.filesize,
                };
                if let Some(message) =
                    length_check::refusal(ctx.pool, ctx.http_client, expected, &served).await
                {
                    return Err(StreamSearchError::DebridError(message));
                }

                let expires_at = unrestricted.expires_at.map(|t| {
                    t.format(&time::format_description::well_known::Rfc3339)
                        .unwrap_or_default()
                });

                return Ok(StreamResolveResponse {
                    stream_url: unrestricted.url,
                    filename: unrestricted.filename,
                    filesize: unrestricted.filesize,
                    mime_type: unrestricted.mime_type,
                    expires_at,
                    cached: false,
                    torrent_id: Some(download_id.clone()),
                    release_key: release.release_key,
                    cache_url: None,
                    file_id: None,
                });
            }
            DebridTorrentStatus::Error { ref message } => {
                return Err(StreamSearchError::DebridError(format!(
                    "Usenet download failed: {message}"
                )));
            }
            DebridTorrentStatus::Downloading { progress } => {
                debug!(progress = %progress, "Usenet download in progress");
            }
            DebridTorrentStatus::WaitingFileSelection => {
                // Should not occur for usenet — treat as in-progress
                debug!("Usenet resolve: unexpected WaitingFileSelection, continuing poll");
            }
            // Refusal is permanent, so polling on would only burn the deadline.
            DebridTorrentStatus::Blocked => {
                return Err(StreamSearchError::DebridError(REFUSED_MESSAGE.to_string()));
            }
        }

        if tokio::time::Instant::now() > deadline {
            return Err(StreamSearchError::DebridError(
                "Timed out waiting for usenet download".to_string(),
            ));
        }

        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

/// Load a debrid provider's config by ID.
pub async fn load_provider_config(
    pool: &PgPool,
    provider_id: Uuid,
) -> Result<ProviderConfig, StreamSearchError> {
    sqlx::query_as!(
        ProviderConfig,
        r#"SELECT provider_type, api_key
           FROM debrid_providers
           WHERE id = $1 AND enabled = true"#,
        provider_id,
    )
    .fetch_optional(pool)
    .await
    .map_err(|e| StreamSearchError::Database(e.to_string()))?
    .ok_or_else(|| {
        StreamSearchError::DebridError(format!(
            "Debrid provider {provider_id} not found or disabled"
        ))
    })
}
