//! The live look at torrent sites. The viewer waits only a short while; the search goes on behind them, and what it finds is in the hash index next time.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tracing::{info, warn};
use uuid::Uuid;

use super::indexer_search::{self, TvScope};
use super::service::StreamSearchContext;
use crate::indexers::{IndexerContext, IndexerResolver};
use crate::repositories::watch::IndexerSourceRow;
use crate::services::catalog_sync::Covered;
use crate::services::search::IndexerSearch;
use crate::services::site_index::{self, PageReads};
use crate::watch::Release;
use nats_jobs::types::StreamSearchRequest;

/// Allows a solver time to get past a browser check (10-30 s).
const PATIENCE: Duration = Duration::from_secs(30);
/// With other sources searched as well, sites that hang must not keep their results from the
/// viewer. Usenet answers in about this long.
const PATIENCE_BESIDE_OTHERS: Duration = Duration::from_secs(5);
/// How much longer slower sites get once one has found something to play.
const STRAGGLERS: Duration = Duration::from_secs(4);
/// Nobody is waiting any more by then.
const SITE_TIMEOUT: Duration = Duration::from_secs(90);

const PAGES: PageReads = PageReads {
    most: 10,
    pause: Duration::from_secs(3),
};

struct Answer {
    position: usize,
    source: IndexerSourceRow,
    releases: Vec<Release>,
}

pub struct Asked {
    pub sites: HashSet<Uuid>,
    /// Other sources answer the same search, and must not be kept waiting.
    pub beside_others: bool,
    /// The index is searched too, so a site it has all of need not be.
    pub indexed: bool,
}

struct Search {
    pool: PgPool,
    http_client: reqwest::Client,
    indexers: Arc<dyn IndexerResolver>,
    request: StreamSearchRequest,
    asked: Asked,
}

/// Overlapping searches for one title at the same sites share the answer.
pub fn start(
    ctx: &StreamSearchContext<'_>,
    request: &StreamSearchRequest,
    asked: Asked,
) -> JoinHandle<Vec<Release>> {
    let mut sites: Vec<String> = asked.sites.iter().map(Uuid::to_string).collect();
    sites.sort_unstable();
    let key = indexer_search::cache_key(request, &format!("sites {}", sites.join(" ")));
    let search = Search {
        pool: ctx.pool.clone(),
        http_client: ctx.http_client.clone(),
        indexers: ctx.indexers.clone(),
        request: request.clone(),
        asked,
    };
    // Detached rather than a job: it starts from a viewer's search, and must outlive it.
    tokio::spawn(async move {
        let keep = |found: &IndexerSearch| found.complete && !found.releases.is_empty();
        indexer_search::SITES
            .get(&key, keep, || search.wait())
            .await
            .releases
    })
}

impl Search {
    async fn wait(self) -> IndexerSearch {
        let patience = if self.asked.beside_others {
            PATIENCE_BESIDE_OTHERS
        } else {
            PATIENCE
        };
        let (to_viewer, mut answers) = mpsc::unbounded_channel();
        let (finished, complete) = oneshot::channel();
        tokio::spawn(run(self, to_viewer, finished));

        // Kept in the sites' order of priority, whichever answers first.
        let mut found = BTreeMap::new();
        let mut give_up_at = Instant::now() + patience;
        let complete = loop {
            match tokio::time::timeout_at(give_up_at, answers.recv()).await {
                Ok(Some((position, releases))) => {
                    if !Vec::is_empty(&releases) {
                        give_up_at = give_up_at.min(Instant::now() + STRAGGLERS);
                    }
                    found.insert(position, releases);
                }
                Ok(None) => break complete.await.unwrap_or(false),
                Err(_) => {
                    info!("Not waiting for the slower sites");
                    break false;
                }
            }
        };
        IndexerSearch {
            releases: found.into_values().flatten().collect(),
            complete,
        }
    }
}

async fn run(
    search: Search,
    to_viewer: mpsc::UnboundedSender<(usize, Vec<Release>)>,
    finished: oneshot::Sender<bool>,
) {
    let Search {
        pool,
        http_client,
        indexers,
        request,
        asked,
    } = search;
    let (answered, mut answers) = mpsc::unbounded_channel();
    let covered = if asked.indexed {
        Covered::load(&pool).await
    } else {
        Covered::default()
    };
    let is_asked =
        |source: &IndexerSourceRow| asked.sites.contains(&source.id) && !covered.has(source);
    let searching = async {
        let on_source_answered = {
            let answered = answered;
            move |position: usize, source: &IndexerSourceRow, releases: &[Release]| {
                let _ = answered.send(Answer {
                    position,
                    source: source.clone(),
                    releases: releases.to_vec(),
                });
            }
        };
        let search = indexer_search::search(
            &pool,
            &http_client,
            indexers.as_ref(),
            &request,
            Some(&is_asked),
            TvScope::AsWanted,
            Some(&on_source_answered),
            SITE_TIMEOUT,
        );
        let complete = match search.await {
            Ok(search) => search.complete,
            Err(error) => {
                warn!(%error, "Live site search failed");
                false
            }
        };
        let _ = finished.send(complete);
    };
    let indexing = async {
        let mut answered = Vec::new();
        while let Some(answer) = answers.recv().await {
            let _ = to_viewer.send((answer.position, answer.releases.clone()));
            site_index::add(&pool, indexers.as_ref(), &answer.source, &answer.releases).await;
            answered.push(answer);
        }
        drop(to_viewer);
        answered
    };
    let ((), answered) = tokio::join!(searching, indexing);

    let ctx = IndexerContext::new(&pool, &http_client);
    let pages = answered.iter().map(|answer| {
        site_index::read_pages(
            &ctx,
            indexers.as_ref(),
            &answer.source,
            &answer.releases,
            &PAGES,
        )
    });
    futures::future::join_all(pages).await;
}
