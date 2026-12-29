//! Keeps what torrent sites list in the hash index.

use std::time::Duration;

use sqlx::PgPool;
use tracing::{info, warn};

use crate::indexers::{Access, IndexerContext, IndexerResolver};
use crate::info_hash;
use crate::repositories::hash_index::{self, HashIndexEntry};
use crate::repositories::indexed_pages;
use crate::repositories::watch::IndexerSourceRow;
use crate::torrents::access::{self, PUBLIC_SITE};
use crate::watch::Release;

const FILMS: std::ops::Range<i32> = 2000..3000;
const SHOWS: std::ops::Range<i32> = 5000..6000;
/// In a row, after which the site is left alone.
const FAILURES: usize = 3;

/// How many release pages to read for their hash, and how long to wait between them.
#[derive(Debug, Clone, Copy)]
pub struct PageReads {
    pub most: usize,
    pub pause: Duration,
}

/// How the index names what a source lists. `None` keeps it out: a private torrent plays only
/// through the tracker that listed it, which the index knows nothing about.
fn label(indexers: &dyn IndexerResolver, source: &IndexerSourceRow) -> Option<String> {
    match access::access(indexers, "", Some(source)) {
        Some(Access::Private) => None,
        Some(Access::Public) => {
            let site = source.handler_config["definition"]
                .as_str()
                .unwrap_or(&source.handler_type);
            Some(format!("{PUBLIC_SITE}{site}"))
        }
        None => Some("live_search".to_string()),
    }
}

/// Adds the releases that say which torrent they are.
pub async fn add(
    pool: &PgPool,
    indexers: &dyn IndexerResolver,
    source: &IndexerSourceRow,
    releases: &[Release],
) -> usize {
    let Some(label) = label(indexers, source) else {
        return 0;
    };
    let entries: Vec<HashIndexEntry> = releases
        .iter()
        .filter_map(|release| HashIndexEntry::of_release(release, &label))
        .collect();
    if let Err(error) = hash_index::upsert_batch(pool, &entries).await {
        warn!(%error, source = %source.name, "Couldn't index a site's releases");
        return 0;
    }
    entries.len()
}

/// Some sites give the hash only on each release's own page. Reads those of films and shows,
/// each once.
pub async fn read_pages(
    ctx: &IndexerContext<'_>,
    indexers: &dyn IndexerResolver,
    source: &IndexerSourceRow,
    releases: &[Release],
    reads: &PageReads,
) -> usize {
    let Some(handler) = indexers.get(&source.handler_type) else {
        return 0;
    };
    let Some(label) = label(indexers, source).filter(|l| l.starts_with(PUBLIC_SITE)) else {
        return 0;
    };
    let linked: Vec<(&Release, &str)> = releases
        .iter()
        .filter(|release| is_video(release) && HashIndexEntry::of_release(release, "").is_none())
        .filter_map(|release| Some((release, release.download_url.as_deref()?)))
        .collect();
    let urls: Vec<&str> = linked.iter().map(|(_, url)| *url).collect();
    let seen = match indexed_pages::seen(ctx.pool, &urls).await {
        Ok(seen) => seen,
        Err(error) => {
            warn!(%error, "Couldn't look up the release pages already read");
            return 0;
        }
    };
    let unread = linked.iter().filter(|(_, url)| !seen.contains(*url));

    let mut added = 0;
    let mut failures = 0;
    for (nth, (release, url)) in unread.take(reads.most).enumerate() {
        if nth > 0 {
            tokio::time::sleep(reads.pause).await;
        }
        let download = match handler.prepare_download(ctx, source, url).await {
            Ok(download) => download,
            Err(error) => {
                failures += 1;
                let limited = error.status == axum::http::StatusCode::TOO_MANY_REQUESTS;
                if limited || failures == FAILURES {
                    warn!(%error, source = %source.name, "Stopped reading a site's release pages");
                    break;
                }
                continue;
            }
        };
        failures = 0;
        if let Some(hash) = info_hash::from_magnet(&download) {
            let named = Release {
                info_hash: Some(hash),
                magnet_url: Some(download),
                ..(*release).clone()
            };
            let entry = HashIndexEntry::of_release(&named, &label);
            if let Err(error) = hash_index::upsert_batch(ctx.pool, entry.as_slice()).await {
                warn!(%error, "Couldn't index a release");
                break;
            }
            added += 1;
        }
        if let Err(error) = indexed_pages::mark_seen(ctx.pool, url).await {
            warn!(%error, "Couldn't note a release page as read");
            break;
        }
    }
    if added > 0 {
        info!(added, source = %source.name, "Indexed releases from their pages");
    }
    added
}

fn is_video(release: &Release) -> bool {
    release.category_ids.is_empty()
        || release
            .category_ids
            .iter()
            .any(|id| FILMS.contains(id) || SHOWS.contains(id))
}
