//! What public sites list ends up in the hash index, whether or not anyone searched for it.

use std::time::{Duration, Instant};

use serde_json::json;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::common::local_only_http_client;
use crate::common::stream_fixtures::hash;
use crate::common::tv_watch::{TvWatch, episode_want, torrent_release};
use kobload_api::jobs::handlers::IndexSitesHandler;
use kobload_api::jobs::worker::JobHandler;
use kobload_api::repositories::{app_settings, watch as watch_repo};
use kobload_api::services::site_index::PageReads;
use kobload_api::watch::{Release, service::process_releases};

async fn site(tv: &TvWatch, definition: &str, handler_type: &str, debrid_mode: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO indexer_sources (name, handler_type, handler_config, debrid_mode)
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(definition)
    .bind(handler_type)
    .bind(json!({ "definition": definition }))
    .bind(debrid_mode)
    .fetch_one(&tv.server.pool)
    .await
    .unwrap()
}

/// As a site lists it that gives the hash only on the release's own page.
fn linked(tv: &TvWatch, title: &str, hash_char: char) -> Release {
    let mut release = torrent_release(title, title, hash_char);
    let page = format!("https://site.invalid/{hash_char}");
    tv.indexer
        .set_page(&page, &release.magnet_url.take().unwrap());
    release.info_hash = None;
    release.download_url = Some(page);
    release
}

async fn indexed(tv: &TvWatch) -> Vec<(String, String)> {
    sqlx::query_as("SELECT info_hash, source FROM torrent_hash_index ORDER BY original_title")
        .fetch_all(&tv.server.pool)
        .await
        .unwrap()
}

async fn index_sites(tv: &TvWatch) {
    let state = &tv.server.app_state;
    let pages = PageReads {
        most: 10,
        pause: Duration::ZERO,
    };
    IndexSitesHandler::reading(
        state.pool.clone(),
        local_only_http_client(),
        state.indexers.clone(),
        pages,
    )
    .execute(Uuid::now_v7(), json!({}), CancellationToken::new())
    .await
    .unwrap();
}

#[tokio::test]
async fn new_releases_of_public_sites_are_indexed_and_their_pages_read_once() {
    let tv = TvWatch::start().await;
    let mut book = linked(&tv, "C Book", 'c');
    book.category_ids = vec![7000];
    tv.indexer.set_rss_results(vec![
        torrent_release("a", "A Show S01E01 1080p WEB x264-GRP", 'a'),
        linked(&tv, "B Show S01E01 1080p WEB x264-GRP", 'b'),
        book,
    ]);

    site(&tv, "private", "torrentday", "both").await;
    site(&tv, "unused", "cardigann", "never").await;
    tv.debrid_provider().await;
    index_sites(&tv).await;
    assert_eq!(indexed(&tv).await, []);

    site(&tv, "tunnel", "cardigann", "always").await;
    for _ in 0..2 {
        index_sites(&tv).await;
        let label = "site:tunnel".to_string();
        let expected = [(hash('a'), label.clone()), (hash('b'), label)];
        assert_eq!(indexed(&tv).await, expected);
        assert_eq!(tv.indexer.page_reads(), 1);
    }
    tv.server.cleanup().await;
}

#[tokio::test]
async fn nothing_is_read_when_nothing_plays_torrents() {
    let tv = TvWatch::start().await;
    site(&tv, "tunnel", "cardigann", "always").await;
    tv.indexer
        .set_rss_results(vec![torrent_release("a", "A Show S01E01 1080p", 'a')]);
    index_sites(&tv).await;
    assert_eq!(indexed(&tv).await, []);
    tv.server.cleanup().await;
}

#[tokio::test]
async fn a_private_feed_stays_out_of_the_index() {
    let tv = TvWatch::start().await;
    for (definition, handler_type, hash_char) in
        [("private", "torrentday", 'a'), ("tunnel", "cardigann", 'b')]
    {
        let id = site(&tv, definition, handler_type, "both").await;
        let source = watch_repo::get_indexer_source_by_id(&tv.server.pool, id)
            .await
            .unwrap()
            .unwrap();
        let release = torrent_release(definition, "A Show S01E01 1080p", hash_char);
        process_releases(&tv.server.app_state, &source, &[release], &[]).await;
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while indexed(&tv).await.is_empty() {
        assert!(Instant::now() < deadline, "the public one never came");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(indexed(&tv).await, [(hash('b'), "rss".to_string())]);
    tv.server.cleanup().await;
}

#[tokio::test]
async fn a_site_the_index_has_all_of_is_not_asked_live() {
    let tv = TvWatch::start().await;
    site(&tv, "yts", "cardigann", "always").await;
    let hours_ago = |hours| {
        let at = time::OffsetDateTime::now_utc() - time::Duration::hours(hours);
        at.format(&time::format_description::well_known::Rfc3339)
            .unwrap()
    };
    // The rig's own source is asked every time.
    for (name, progress, searches) in [
        ("never read", None, 2),
        ("still reading", Some((false, hours_ago(0))), 2),
        ("whole", Some((true, hours_ago(1))), 1),
        ("fallen behind", Some((true, hours_ago(5))), 2),
    ] {
        if let Some((done, read_at)) = progress {
            let progress = json!({ "next": 9, "done": done, "read_at": read_at });
            app_settings::set(&tv.server.pool, "index_catalog:yts", &progress)
                .await
                .unwrap();
        }
        let before = tv.indexer.searches();
        tv.stream_titles(&episode_want(&format!("Covered {name}"), "1", "5", None))
            .await;
        assert_eq!(tv.indexer.searches() - before, searches, "{name}");
    }
    tv.server.cleanup().await;
}

#[tokio::test]
async fn a_slow_site_holds_nobody_up_and_is_still_indexed() {
    let tv = TvWatch::start().await;
    let fast = site(&tv, "fast", "cardigann", "always").await;
    let slow = site(&tv, "slow", "cardigann", "always").await;
    let quick = "Slow Site Show S01E05 1080p WEB-DL x264-FAST";
    let late = [
        torrent_release("late", "Slow Site Show S01E05 1080p WEB-DL x264-LATE", 'c'),
        linked(&tv, "Slow Site Show S01E05 1080p WEB-DL x264-PAGE", 'd'),
    ];
    tv.indexer
        .set_source_results(fast, vec![torrent_release("fast", quick, 'b')]);
    tv.indexer.set_source_results(slow, late.to_vec());
    tv.indexer.set_source_delay(slow, Duration::from_secs(8));

    let started = Instant::now();
    let offered = tv
        .stream_titles(&episode_want("Slow Site Show", "1", "5", None))
        .await;
    let took = started.elapsed();
    assert_eq!(offered, [quick]);
    assert!(took < Duration::from_secs(7), "waited {took:?}");

    let deadline = Instant::now() + Duration::from_secs(20);
    while indexed(&tv).await.len() < 3 {
        assert!(Instant::now() < deadline, "{:?}", indexed(&tv).await);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let expected = [
        (hash('b'), "site:fast".to_string()),
        (hash('c'), "site:slow".to_string()),
        (hash('d'), "site:slow".to_string()),
    ];
    assert_eq!(indexed(&tv).await, expected);
    tv.server.cleanup().await;
}
