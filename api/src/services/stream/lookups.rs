//! Lookups that answer with torrents at once: the hash index, Torrentio, Zilean and EZTV.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use std::time::Duration;

use futures::FutureExt;
use futures::future::BoxFuture;
use sqlx::PgPool;
use tokio::sync::oneshot::Receiver;
use tracing::{info, warn};

use super::index_want::index_want;
use super::service::{
    hash_index_rows_to_releases, hash_index_rows_with_files_to_releases, media_want_external_ids,
    media_want_title,
};
use super::shared_lookup::SharedLookups;
use super::source_list::Source;
use crate::hash_sources::torrentio::TorrentioResult;
use crate::hash_sources::{EztvClient, TorrentioClient, ZileanClient};
use crate::repositories::hash_index::{self, HashFileEntry, HashIndexEntry, HashIndexRow};
use crate::services::catalog_sync::Covered;
use crate::vpn::{Traffic, via};
use crate::watch::Release;
use nats_jobs::types::StreamSearchRequest;

// Long enough to cover one play's overlapping searches, short enough that Torrentio's
// debrid cache markers are not served stale.
const EXTERNAL_TTL: Duration = Duration::from_secs(180);

static TORRENTIO: LazyLock<SharedLookups<Vec<TorrentioResult>>> =
    LazyLock::new(|| SharedLookups::new(EXTERNAL_TTL));
static ZILEAN: LazyLock<SharedLookups<Vec<HashIndexEntry>>> =
    LazyLock::new(|| SharedLookups::new(EXTERNAL_TTL));
static EZTV: LazyLock<SharedLookups<Vec<HashIndexEntry>>> =
    LazyLock::new(|| SharedLookups::new(EXTERNAL_TTL));

/// What Torrentio says of its torrents besides listing them.
#[derive(Default)]
pub struct Hints {
    /// What is cached on the configured debrid account. Only known when an API key went with
    /// the request; a hash that is absent is unknown, never uncached.
    pub cached: HashMap<String, bool>,
    pub omitted: HashSet<String>,
    pub binge_groups: HashMap<String, String>,
}

impl Hints {
    pub fn extend(&mut self, other: Self) {
        self.cached.extend(other.cached);
        self.omitted.extend(other.omitted);
        self.binge_groups.extend(other.binge_groups);
    }
}

pub struct Found {
    pub source: Source,
    pub releases: Vec<Release>,
    pub hints: Hints,
}

impl Found {
    fn new(source: Source, releases: Vec<Release>) -> Self {
        Self {
            source,
            releases,
            hints: Hints::default(),
        }
    }
}

/// The outside lookups under way. Each runs to its end and adds what it finds to the index,
/// whether or not this search waits for it.
pub struct Lookups {
    torrentio: Option<Receiver<Vec<TorrentioResult>>>,
    zilean: Option<Receiver<Vec<HashIndexEntry>>>,
    eztv: Option<Receiver<Vec<HashIndexEntry>>>,
    torrentio_query: String,
    zilean_query: String,
    eztv_query: String,
}

async fn answer<T>(lookup: Receiver<Vec<T>>, wait: Duration) -> Vec<T> {
    tokio::time::timeout(wait, lookup)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default()
}

fn from_torrentio(results: Vec<TorrentioResult>) -> Found {
    let mut hints = Hints::default();
    let mut entries = Vec::with_capacity(results.len());
    let mut files = Vec::new();
    for result in results {
        let hash = result.entry.info_hash.to_lowercase();
        if let Some(cached) = result.debrid_cached {
            hints.cached.insert(hash.clone(), cached);
        }
        if result.debrid_omitted {
            hints.omitted.insert(hash.clone());
        }
        if let Some(group) = result.binge_group {
            hints.binge_groups.insert(hash, group);
        }
        entries.push(result.entry);
        files.extend(result.file);
    }
    Found {
        source: Source::Torrentio,
        releases: external_entries_to_releases(&entries, &files),
        hints,
    }
}

impl Lookups {
    /// Starts the ones in `asked` straight away, also those only waited for if nothing else is
    /// found: they are free, and get a head start. `indexed` says the index is searched too, so
    /// a site it has all of need not be.
    pub fn start(
        http_client: &reqwest::Client,
        pool: &PgPool,
        request: &StreamSearchRequest,
        real_debrid_key: Option<String>,
        asked: &HashSet<Source>,
        indexed: bool,
    ) -> Self {
        let http_client = &via(Traffic::Indexers, http_client);
        let external_ids = request
            .media_want
            .as_ref()
            .map(media_want_external_ids)
            .unwrap_or_default();

        let imdb_id = external_ids
            .iter()
            .find(|(source, _)| source == "imdb")
            .map(|(_, id)| id.clone());

        let query = request
            .media_want
            .as_ref()
            .map(media_want_title)
            .unwrap_or_else(|| request.query.clone());

        let is_tv = matches!(request.media_type.as_deref(), Some("tv"));

        let (season, episode) = if is_tv {
            let (s, e) = extract_season_episode(request);
            (
                s.and_then(|v| v.parse::<u32>().ok()),
                e.and_then(|v| v.parse::<u32>().ok()),
            )
        } else {
            (None, None)
        };

        let torrentio_query = if let Some(ref imdb) = imdb_id {
            if is_tv {
                if let (Some(s), Some(e)) = (season, episode) {
                    format!("stream/series/{imdb}:{s}:{e}.json")
                } else {
                    format!("stream/series/{imdb}.json")
                }
            } else {
                format!("stream/movie/{imdb}.json")
            }
        } else {
            String::new()
        };

        let zilean_query = if is_tv {
            if let (Some(s), Some(e)) = (season, episode) {
                format!("{query} S{s:02}E{e:02}")
            } else if let Some(s) = season {
                format!("{query} S{s:02}")
            } else {
                query.clone()
            }
        } else {
            query.clone()
        };

        let eztv_query = imdb_id.clone().unwrap_or_default();

        let (torrentio_tx, torrentio_rx) = tokio::sync::oneshot::channel();
        if asked.contains(&Source::Torrentio) {
            let client = http_client.clone();
            let pool = pool.clone();
            let imdb = imdb_id.clone();
            let key = format!(
                "{torrentio_query}|{}",
                real_debrid_key.as_deref().unwrap_or_default()
            );
            tokio::spawn(async move {
                let fetch = || async move {
                    let torrentio =
                        TorrentioClient::new(client).with_real_debrid_key(real_debrid_key);
                    let results = if let Some(imdb) = imdb.as_deref() {
                        if is_tv {
                            if let (Some(s), Some(e)) = (season, episode) {
                                torrentio.search_series(imdb, s, e).await
                            } else {
                                Vec::new()
                            }
                        } else {
                            torrentio.search_movie(imdb).await
                        }
                    } else {
                        Vec::new()
                    };
                    // Background index regardless of whether caller receives
                    if !results.is_empty() {
                        let entries: Vec<HashIndexEntry> =
                            results.iter().map(|r| r.entry.clone()).collect();
                        let files: Vec<HashFileEntry> =
                            results.iter().filter_map(|r| r.file.clone()).collect();
                        background_index_entries(pool.clone(), entries);
                        background_index_files(pool, files);
                    }
                    results
                };
                let results = TORRENTIO.get(&key, |r| !r.is_empty(), fetch).await;
                let _ = torrentio_tx.send(results);
            });
        }

        let (zilean_tx, zilean_rx) = tokio::sync::oneshot::channel();
        if asked.contains(&Source::Zilean) {
            let client = http_client.clone();
            let pool = pool.clone();
            let zq = zilean_query.clone();
            tokio::spawn(async move {
                let results = if zq.is_empty() {
                    Vec::new()
                } else {
                    let fetch = || async {
                        let results = ZileanClient::new(client).search(&zq).await;
                        if !results.is_empty() {
                            background_index_entries(pool, results.clone());
                        }
                        results
                    };
                    ZILEAN.get(&zq, |r| !r.is_empty(), fetch).await
                };
                let _ = zilean_tx.send(results);
            });
        }

        let (eztv_tx, eztv_rx) = tokio::sync::oneshot::channel();
        if asked.contains(&Source::Eztv) {
            let client = http_client.clone();
            let pool = pool.clone();
            let imdb = imdb_id.clone();
            tokio::spawn(async move {
                let results = match imdb.as_deref() {
                    Some(imdb) if is_tv && !(indexed && Covered::load(&pool).await.eztv) => {
                        let fetch = || async {
                            let results = EztvClient::new(client).search_show(imdb).await;
                            if !results.is_empty() {
                                background_index_entries(pool, results.clone());
                            }
                            results
                        };
                        EZTV.get(imdb, |r| !r.is_empty(), fetch).await
                    }
                    _ => Vec::new(),
                };
                let _ = eztv_tx.send(results);
            });
        }

        Self {
            torrentio: Some(torrentio_rx),
            zilean: Some(zilean_rx),
            eztv: Some(eztv_rx),
            torrentio_query,
            zilean_query,
            eztv_query,
        }
    }

    pub fn query(&self, source: Source) -> &str {
        match source {
            Source::Torrentio => &self.torrentio_query,
            Source::Zilean => &self.zilean_query,
            Source::Eztv => &self.eztv_query,
            _ => "",
        }
    }

    pub fn is_waiting(&self, source: Source) -> bool {
        match source {
            Source::Torrentio => self.torrentio.is_some(),
            Source::Zilean => self.zilean.is_some(),
            Source::Eztv => self.eztv.is_some(),
            _ => false,
        }
    }

    /// What `source` finds within `wait`; `None` if it isn't one of the lookups.
    pub fn collect<'a>(
        &mut self,
        source: Source,
        pool: &'a PgPool,
        request: &'a StreamSearchRequest,
        wait: Duration,
    ) -> Option<BoxFuture<'a, Found>> {
        let entries = match source {
            Source::Index => {
                let search =
                    async move { Found::new(source, search_hash_index(pool, request).await) };
                return Some(search.boxed());
            }
            Source::Torrentio => {
                let lookup = self.torrentio.take()?;
                return Some(async move { from_torrentio(answer(lookup, wait).await) }.boxed());
            }
            Source::Zilean => self.zilean.take()?,
            Source::Eztv => self.eztv.take()?,
            Source::Usenet | Source::Site(_) => return None,
        };
        let found = async move {
            let entries = answer(entries, wait).await;
            Found::new(source, external_entries_to_releases(&entries, &[]))
        };
        Some(found.boxed())
    }
}

/// Extract season and episode strings from a stream search request.
fn extract_season_episode(request: &StreamSearchRequest) -> (Option<String>, Option<String>) {
    if let Some(ref mw) = request.media_want {
        match mw {
            nats_jobs::MediaWant::TvEpisode {
                season, episode, ..
            } => (Some(season.clone()), Some(episode.clone())),
            _ => (None, None),
        }
    } else {
        (None, None)
    }
}

/// Search the local hash index for pre-indexed torrents.
/// Returns releases ready for the scoring pipeline.
/// When file data is available (from BitMagnet/Torrentio), creates one
/// release per file so season packs are scored as individual episodes.
async fn search_hash_index(pool: &PgPool, request: &StreamSearchRequest) -> Vec<Release> {
    // Extract IMDB ID from media_want identifiers
    let external_ids = request
        .media_want
        .as_ref()
        .map(media_want_external_ids)
        .unwrap_or_default();

    let imdb_id = external_ids
        .iter()
        .find(|(source, _)| source == "imdb")
        .map(|(_, id)| id.as_str());

    if let (Some(imdb), Some(media_want)) = (imdb_id, request.media_want.as_ref()) {
        let rows_with_files = hash_index::search_with_files(pool, &index_want(imdb, media_want))
            .await
            .inspect_err(|error| warn!(%error, "Hash index search failed"))
            .unwrap_or_default();

        if !rows_with_files.is_empty() {
            info!(
                count = rows_with_files.len(),
                "Hash index returned results (with files)"
            );
        }

        hash_index_rows_with_files_to_releases(rows_with_files)
    } else {
        // Fallback to title search (no file unrolling — title search has no JOIN)
        let title = request
            .media_want
            .as_ref()
            .map(media_want_title)
            .unwrap_or_else(|| request.query.clone());

        if title.is_empty() {
            return Vec::new();
        }

        let rows = hash_index::search_by_title(pool, &title, None)
            .await
            .unwrap_or_default();

        if !rows.is_empty() {
            info!(count = rows.len(), "Hash index returned results");
        }

        hash_index_rows_to_releases(rows)
    }
}

/// Dedup releases by info_hash (+ file_idx from guid), keeping the entry with
/// richer metadata. This avoids scoring the same torrent twice when it appears
/// in both the hash index and an external source.
pub fn dedup_releases(releases: &mut Vec<Release>) {
    let mut seen: HashMap<String, usize> = HashMap::with_capacity(releases.len());
    let mut keep = Vec::with_capacity(releases.len());

    for release in releases.drain(..) {
        let dedup_key = if let Some(ref hash) = release.info_hash {
            // Include file_idx if encoded in guid (e.g. "hashidx_abc123_f3")
            if let Some(suffix) = release.guid.strip_prefix("hashidx_") {
                suffix.to_string()
            } else {
                hash.to_lowercase()
            }
        } else {
            // No hash — can't dedup, always keep
            keep.push(release);
            continue;
        };

        if let Some(&idx) = seen.get(&dedup_key) {
            // Prefer the entry with more metadata (size, seeders)
            let existing = &keep[idx];
            let existing_richness =
                (existing.size > 0) as u8 + (existing.seeders.unwrap_or(0) > 0) as u8;
            let new_richness = (release.size > 0) as u8 + (release.seeders.unwrap_or(0) > 0) as u8;
            if new_richness > existing_richness {
                keep[idx] = release;
            }
        } else {
            seen.insert(dedup_key, keep.len());
            keep.push(release);
        }
    }

    *releases = keep;
}

/// Convert external API entries (HashIndexEntry + optional TorrentioResult file data)
/// into Release structs for the scoring pipeline.
fn external_entries_to_releases(
    entries: &[HashIndexEntry],
    torrentio_files: &[HashFileEntry],
) -> Vec<Release> {
    if entries.is_empty() {
        return Vec::new();
    }

    let rows: Vec<HashIndexRow> = entries
        .iter()
        .map(|e| HashIndexRow {
            info_hash: e.info_hash.clone(),
            imdb_id: e.imdb_id.clone(),
            tmdb_id: e.tmdb_id.clone(),
            original_title: e.original_title.clone(),
            parsed_title: e.parsed_title.clone(),
            year: e.year,
            quality: e.quality.clone(),
            size: e.size,
            magnet_url: e.magnet_url.clone(),
            source: e.source.clone(),
            seeders: e.seeders,
            season: e.season,
            episodes: e.episodes.clone(),
        })
        .collect();

    let mut releases = hash_index_rows_to_releases(rows);

    // Encode file_idx into guid for Torrentio releases that have file data,
    // so it can be threaded through to StreamOption for debrid file selection.
    for release in &mut releases {
        if let Some(ref hash) = release.info_hash
            && let Some(file) = torrentio_files.iter().find(|f| f.info_hash == *hash)
        {
            release.guid = format!("hashidx_{}_f{}", hash, file.file_idx);
        }
    }

    releases
}

/// Background-persist raw HashIndexEntry results from external APIs into
/// torrent_hash_index. This bypasses the Release conversion that previously
/// caused all entries to be filtered out by the hash_index: prefix check.
fn background_index_entries(pool: PgPool, entries: Vec<HashIndexEntry>) {
    if entries.is_empty() {
        return;
    }

    tokio::spawn(async move {
        let count = entries.len();
        if let Err(e) = hash_index::upsert_batch(&pool, &entries).await {
            warn!(error = %e, "Failed to auto-index external API entries");
        } else {
            info!(count, "Auto-indexed external API entries into hash index");
        }
    });
}

fn background_index_files(pool: PgPool, files: Vec<HashFileEntry>) {
    if files.is_empty() {
        return;
    }

    tokio::spawn(async move {
        let count = files.len();
        if let Err(e) = hash_index::upsert_files(&pool, &files).await {
            warn!(error = %e, "Failed to auto-index file entries");
        } else {
            info!(count, "Auto-indexed file entries into hash index");
        }
    });
}
