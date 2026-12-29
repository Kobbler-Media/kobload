//! The live look at torrent sites when nothing faster has a stream. The viewer waits only a short
//! while; the search goes on behind them, and what it finds is in the hash index next time.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;
use tracing::{info, warn};

use super::indexer_search::{self, TvScope, is_usenet_source};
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
/// With usenet searched as well, which answers in about this long, public sites that hang must
/// not keep its results from the viewer.
const PATIENCE_BESIDE_USENET: Duration = Duration::from_secs(5);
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

pub async fn search(
    ctx: &StreamSearchContext<'_>,
    request: &StreamSearchRequest,
    beside_usenet: bool,
) -> IndexerSearch {
    let (to_viewer, mut answers) = mpsc::unbounded_channel();
    let (finished, complete) = oneshot::channel();
    // Detached rather than a job: it starts from a viewer's search, and must outlive it.
    tokio::spawn(run(
        ctx.pool.clone(),
        ctx.http_client.clone(),
        ctx.indexers.clone(),
        request.clone(),
        beside_usenet,
        to_viewer,
        finished,
    ));
    let patience = if beside_usenet {
        PATIENCE_BESIDE_USENET
    } else {
        PATIENCE
    };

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

async fn run(
    pool: PgPool,
    http_client: reqwest::Client,
    indexers: Arc<dyn IndexerResolver>,
    request: StreamSearchRequest,
    beside_usenet: bool,
    to_viewer: mpsc::UnboundedSender<(usize, Vec<Release>)>,
    finished: oneshot::Sender<bool>,
) {
    let (answered, mut answers) = mpsc::unbounded_channel();
    let covered = Covered::load(&pool).await;
    let is_asked = |source: &IndexerSourceRow| {
        !covered.has(source) && !(beside_usenet && is_usenet_source(source))
    };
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
