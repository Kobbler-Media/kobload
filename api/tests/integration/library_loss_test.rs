//! An upgrade is measured against the file the library holds. Once the client
//! says the film has no file, what Kobload imported for it earlier no longer
//! counts: no upgrade window, no tier gate against a file that is gone.

use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::common::local_only_http_client;
use crate::common::tv_watch::{TvWatch, usenet_release};
use kobload_api::jobs::handlers::WantRequestHandler;
use kobload_api::jobs::worker::JobHandler;
use kobload_api::nats::NatsState;
use kobload_api::repositories::watch as watch_repo;
use kobload_api::watch::process_releases;

const HELD: &str = "Spider-Man.Brand.New.Day.2026.2160p.WEB-DL.DDP5.1.H.265-GRP";
const BLURAY: &str = "Spider-Man.Brand.New.Day.2026.1080p.BluRay.x264-GRP";

#[derive(Clone, Copy, Debug)]
enum Entry {
    Route,
    Job,
}

fn movie(in_library: bool) -> nats_jobs::MediaWant {
    nats_jobs::MediaWant::Movie {
        title: "Spider-Man: Brand New Day".to_string(),
        year: Some(2026),
        release_date: Some("2026-07-31".to_string()),
        identifiers: None,
        alternate_titles: None,
        quality_profile_id: None,
        quality_overrides: None,
        in_library: Some(in_library),
        library_video_height: in_library.then_some(2160),
    }
}

async fn want(tv: &TvWatch, entry: Entry, source_id: &str, in_library: bool) -> Uuid {
    let media_want = movie(in_library);
    let request = json!({
        "source_system": "kobbler",
        "source_id": source_id,
        "callback_url": "http://localhost:1111/callback",
        "patterns": kobload_api::media::search_terms_from_media_want(&media_want),
        "match_targets": [],
        "match_mode": "fuzzy",
        "media_want": media_want,
        "media_type": "movies",
        "auto_download": true,
        "min_score": 0.75,
    });
    let body: Value = match entry {
        Entry::Route => {
            let response = tv
                .server
                .admin_client()
                .post_json("/api/v1/want", &request)
                .await;
            response.assert_ok();
            response.json()
        }
        Entry::Job => {
            let state = &tv.server.app_state;
            WantRequestHandler::new(
                tv.server.pool.clone(),
                NatsState::new(None),
                local_only_http_client(),
                state.download_events.clone(),
                state.download_clients.clone(),
                state.indexers.clone(),
                state.xem_cache.clone(),
                state.scene_mappings.clone(),
                state.trash_filters.clone(),
                state.pattern_search_locks.clone(),
            )
            .execute(Uuid::now_v7(), request, CancellationToken::new())
            .await
            .expect("want job")
        }
    };
    sqlx::query("DELETE FROM search_cache")
        .execute(&tv.server.pool)
        .await
        .unwrap();
    body["watch_pattern_id"].as_str().unwrap().parse().unwrap()
}

/// What a confirmed import leaves behind: an imported match and an open upgrade window.
async fn imported(tv: &TvWatch, pattern_id: Uuid) {
    let pool = &tv.server.pool;
    let match_id = watch_repo::create_match(
        pool,
        &watch_repo::WatchMatchInput {
            pattern_id,
            indexer_source_id: Some(tv.source.id),
            release_guid: HELD,
            release_title: HELD,
            release_data: Some(&json!({})),
            match_score: 0.9,
            matched_pattern: "Spider-Man Brand New Day",
            action: "downloaded",
            download_id: None,
            hold_until: None,
            held: false,
            quality_score: Some(0.9),
            rejected: false,
            rejected_at: None,
            rejected_reason: None,
            episode_key: None,
        },
    )
    .await
    .unwrap();
    sqlx::query("UPDATE watch_matches SET import_confirmed_at = NOW() WHERE id = $1")
        .bind(match_id)
        .execute(pool)
        .await
        .unwrap();
    watch_repo::set_upgrade_until(
        pool,
        pattern_id,
        OffsetDateTime::now_utc() + Duration::days(30),
    )
    .await
    .unwrap();
}

async fn upgrade_until(tv: &TvWatch, pattern_id: Uuid) -> Option<OffsetDateTime> {
    watch_repo::get_pattern_by_id(&tv.server.pool, pattern_id)
        .await
        .unwrap()
        .unwrap()
        .upgrade_until
}

/// RSS is where a lost file used to bite: the pattern still measured
/// candidates against the import, and the window later deleted the want.
async fn rss_grabs(tv: &TvWatch, pattern_id: Uuid) -> Vec<String> {
    let pattern = watch_repo::get_pattern_by_id(&tv.server.pool, pattern_id)
        .await
        .unwrap()
        .unwrap();
    process_releases(
        &tv.server.app_state,
        &tv.source,
        &[usenet_release(BLURAY, BLURAY)],
        std::slice::from_ref(&pattern),
    )
    .await;
    tv.grabbed(pattern_id).await
}

#[tokio::test]
async fn a_film_gone_from_the_library_is_wanted_afresh() {
    let tv = TvWatch::start().await;
    tv.indexer.set_search_results(vec![]);
    for entry in [Entry::Route, Entry::Job] {
        let source_id = Uuid::now_v7().to_string();
        let pattern_id = want(&tv, entry, &source_id, false).await;
        imported(&tv, pattern_id).await;
        assert_eq!(
            rss_grabs(&tv, pattern_id).await,
            vec![HELD],
            "{entry:?}: held"
        );

        assert_eq!(want(&tv, entry, &source_id, false).await, pattern_id);
        assert_eq!(upgrade_until(&tv, pattern_id).await, None, "{entry:?}");
        assert_eq!(
            rss_grabs(&tv, pattern_id).await,
            vec![BLURAY],
            "{entry:?}: file gone"
        );
    }
    tv.server.cleanup().await;
}

#[tokio::test]
async fn a_film_still_in_the_library_keeps_its_upgrade_state() {
    let tv = TvWatch::start().await;
    tv.indexer.set_search_results(vec![]);
    let source_id = Uuid::now_v7().to_string();
    let pattern_id = want(&tv, Entry::Route, &source_id, false).await;
    imported(&tv, pattern_id).await;

    want(&tv, Entry::Route, &source_id, true).await;

    assert_eq!(rss_grabs(&tv, pattern_id).await, vec![HELD]);
    tv.server.cleanup().await;
}
