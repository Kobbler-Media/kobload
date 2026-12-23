use std::sync::Arc;
use std::time::Duration;

use futures::future::join_all;
use reqwest::header::RANGE;
use sqlx::PgPool;
use time::OffsetDateTime;
use torrent_proto::Purpose;
use tracing::{debug, info};

use super::swarm_listing::is_on_engine;
use super::swarm_resolve::open;
use super::warm_cache::record_availability;
use crate::torrents::TorrentEngine;
use nats_jobs::types::{StreamGroup, StreamOption};
use usenet_proto::OutputInfo;

/// A player tries the first few options, so only torrents among those are opened ahead.
const AMONG_FIRST: usize = 4;
const AT_ONCE: usize = 2;
/// Enough to tell a swarm that streams from one that trickles.
const PROOF_BYTES: u64 = 4 << 20;
const DELIVERY_TIMEOUT: Duration = Duration::from_secs(15);

/// Opens the torrents a play is likely to try: finding peers and the first pieces is most of
/// what a play would wait for. Whether data came is kept for the next search.
pub async fn warm(
    pool: &PgPool,
    http: &reqwest::Client,
    engine: Arc<TorrentEngine>,
    options: &[StreamOption],
) {
    let picks = options
        .iter()
        .take(AMONG_FIRST)
        .filter(|o| is_on_engine(o) && o.group != Some(StreamGroup::Failed))
        .take(AT_ONCE);
    join_all(picks.map(|option| warm_one(pool, http, &engine, option))).await;
}

/// Whether the swarm delivers the start of the file, and soon enough to play it.
async fn delivers(
    http: &reqwest::Client,
    engine: &TorrentEngine,
    info_hash: &str,
    file: &OutputInfo,
) -> bool {
    let expiry = (OffsetDateTime::now_utc() + DELIVERY_TIMEOUT * 2).unix_timestamp();
    let last = file.size.min(PROOF_BYTES).saturating_sub(1);
    let read = async {
        http.get(engine.stream_url(info_hash, file.index, Purpose::Warm, expiry))
            .header(RANGE, format!("bytes=0-{last}"))
            .timeout(DELIVERY_TIMEOUT)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await
    };
    read.await
        .inspect_err(|e| {
            debug!(
                info_hash,
                timeout = e.is_timeout(),
                "A torrent delivered no start"
            )
        })
        .is_ok()
}

async fn warm_one(
    pool: &PgPool,
    http: &reqwest::Client,
    engine: &TorrentEngine,
    option: &StreamOption,
) {
    let Some(info_hash) = &option.release_key else {
        return;
    };
    let wanted = option.files.first().map(|f| f.id);
    let title = crate::usenet::outputs::Target::from_title(&option.release_title);
    let opened = open(
        engine,
        info_hash,
        option.magnet_url.clone(),
        |files: &[OutputInfo]| {
            crate::usenet::outputs::choose(files, wanted, &title)
                .cloned()
                .map_err(|e| e.to_string())
        },
    )
    .await;
    match opened {
        Ok(file) => {
            if !delivers(http, engine, info_hash, &file).await {
                return;
            }
            info!(
                info_hash,
                title = option.release_title,
                "Opened a torrent ahead of a play"
            );
            record_availability(pool, info_hash, option.debrid_provider_id, None).await;
        }
        Err(error) => {
            debug!(%error, info_hash, "Could not open a torrent ahead of a play");
            if let Some(verdict) = error.verdict() {
                record_availability(pool, info_hash, option.debrid_provider_id, Some(verdict))
                    .await;
            }
        }
    }
}
