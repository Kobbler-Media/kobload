//! Ordinary downloads found in the hash index, which bitmagnet and the public lists fill.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use nats_jobs::MediaWant;
use sqlx::PgPool;
use tracing::warn;

use crate::indexers::{Access, IndexerResolver};
use crate::repositories::{clients, hash_index};
use crate::services::client_route;
use crate::services::stream::{hash_index_rows_to_releases, looks_fake};
use crate::torrents::{TorrentEngine, TorrentSettings, access};
use crate::watch::Release;

/// A tracker's lone seeder has often left by the time a download starts.
const MIN_SEEDERS: u32 = 3;
/// Nobody is waiting, so slower trackers get their say too.
const SCRAPE_WAIT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taker {
    Debrid,
    Engine,
}

/// What downloads torrents known only from the index, if anything does. Our engine does when
/// asked to; Transmission never, as it would fetch them on the server's own connection.
pub async fn taker(pool: &PgPool) -> Option<Taker> {
    if let Ok(Some(_)) = clients::get_default_debrid_client(pool).await {
        return Some(Taker::Debrid);
    }
    let engine = async {
        if !TorrentSettings::load(pool).await?.index_downloads {
            return Ok(None);
        }
        client_route::engine(pool).await
    };
    engine
        .await
        .inspect_err(|error| warn!(%error, "Could not read the torrent engine's settings"))
        .ok()
        .flatten()
        .map(|_| Taker::Engine)
}

/// What the index has for a want, whole torrents only: the engine downloads all of one. Most of
/// what bitmagnet finds carries no IMDb id, so titles are searched as well.
pub async fn listed(
    pool: &PgPool,
    want: Option<&MediaWant>,
    search_terms: &[String],
) -> Vec<Release> {
    let number = |s: &str| s.parse::<i16>().ok();
    let (imdb_id, season, episode, year) = match want {
        Some(MediaWant::Movie {
            identifiers, year, ..
        }) => (
            identifiers.as_ref().and_then(|i| i.imdb_id.as_deref()),
            None,
            None,
            year.and_then(|y| i16::try_from(y).ok()),
        ),
        Some(MediaWant::TvEpisode {
            identifiers,
            season,
            episode,
            ..
        }) => (
            identifiers.as_ref().and_then(|i| i.imdb_id.as_deref()),
            number(season),
            number(episode),
            None,
        ),
        Some(MediaWant::TvSeason {
            identifiers,
            season,
            ..
        }) => (
            identifiers.as_ref().and_then(|i| i.imdb_id.as_deref()),
            number(season),
            None,
            None,
        ),
        _ => (None, None, None, None),
    };
    let mut rows = Vec::new();
    if let Some(imdb) = imdb_id {
        match hash_index::search_by_imdb(pool, imdb, season, episode).await {
            Ok(found) => rows.extend(found),
            Err(error) => warn!(%error, "Could not search the hash index by IMDb id"),
        }
    }
    if let Some(term) = search_terms.iter().find(|t| !t.trim().is_empty()) {
        match hash_index::search_by_title(pool, term, year).await {
            Ok(found) => rows.extend(found),
            Err(error) => warn!(%error, "Could not search the hash index by title"),
        }
    }
    let mut seen = HashSet::new();
    rows.retain(|r| seen.insert(r.info_hash.clone()));
    hash_index_rows_to_releases(rows)
}

/// The releases our engine can really get. Seeder counts in the index are from whenever the
/// torrent was last seen, so only what a tracker reports as shared now is kept, and the feed
/// carries fakes that only their size gives away.
pub async fn shared_now(
    engine: Option<Arc<TorrentEngine>>,
    indexers: &dyn IndexerResolver,
    mut releases: Vec<Release>,
) -> Vec<Release> {
    let Some(engine) = engine else {
        return Vec::new();
    };
    releases.retain(|r| {
        access(indexers, &r.indexer, None) == Some(Access::Public) && !looks_fake(&r.title, r.size)
    });
    let hashes: Vec<String> = releases
        .iter()
        .filter_map(|r| r.info_hash.clone())
        .collect();
    if hashes.is_empty() {
        return Vec::new();
    }
    let counts = engine
        .scrape(hashes, SCRAPE_WAIT)
        .await
        .inspect_err(|error| warn!(%error, "Could not count seeders"))
        .unwrap_or_default();
    releases.retain_mut(|release| {
        let seeders = release
            .info_hash
            .as_deref()
            .and_then(|hash| counts.get(hash))
            .map_or(0, |c| c.seeders);
        release.seeders = i32::try_from(seeders).ok();
        seeders >= MIN_SEEDERS
    });
    releases
}
