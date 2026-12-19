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
        home_release_date: None,
        runtime_minutes: None,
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

fn season(missing: &[&str]) -> nats_jobs::MediaWant {
    nats_jobs::MediaWant::TvSeason {
        show_name: "Kitsune Days".to_string(),
        season: "1".to_string(),
        year: None,
        episodes_needed: Some(
            ["1", "2", "3"]
                .iter()
                .map(|e| nats_jobs::EpisodeRef {
                    runtime_minutes: None,
                    absolute: None,
                    season: "1".to_string(),
                    episode: e.to_string(),
                    sort_order: e.parse().ok(),
                    air_date: None,
                    in_library: Some(!missing.contains(e)),
                    library_video_height: None,
                    title: None,
                })
                .collect(),
        ),
        total_episodes: Some(3),
        pack_preference: "auto".to_string(),
        last_air_date: None,
        identifiers: None,
        alternate_titles: None,
        quality_profile_id: None,
        quality_overrides: None,
    }
}

async fn want_season(tv: &TvWatch, source_id: &str, missing: &[&str]) -> Uuid {
    let media_want = season(missing);
    let response = tv
        .server
        .admin_client()
        .post_json(
            "/api/v1/want",
            &json!({
                "source_system": "kobbler",
                "source_id": source_id,
                "callback_url": "http://localhost:1111/callback",
                "patterns": kobload_api::media::search_terms_from_media_want(&media_want),
                "media_want": media_want,
                "media_type": "tv",
                "auto_download": true,
                "min_score": 0.75,
            }),
        )
        .await;
    response.assert_ok();
    let body: Value = response.json();
    body["watch_pattern_id"].as_str().unwrap().parse().unwrap()
}

async fn import_key(tv: &TvWatch, pattern_id: Uuid, key: &str) {
    let match_id = watch_repo::create_match(
        &tv.server.pool,
        &watch_repo::WatchMatchInput {
            pattern_id,
            indexer_source_id: Some(tv.source.id),
            release_guid: &format!("{pattern_id}-{key}"),
            release_title: &format!("Kitsune.Days.{key}.1080p.WEB-DL-GRP"),
            release_data: Some(&json!({})),
            match_score: 0.9,
            matched_pattern: "Kitsune Days",
            action: "downloaded",
            download_id: None,
            hold_until: None,
            held: false,
            quality_score: Some(1.0),
            rejected: false,
            rejected_at: None,
            rejected_reason: None,
            episode_key: Some(key),
        },
    )
    .await
    .unwrap();
    sqlx::query("UPDATE watch_matches SET import_confirmed_at = NOW() WHERE id = $1")
        .bind(match_id)
        .execute(&tv.server.pool)
        .await
        .unwrap();
}

async fn held_keys(tv: &TvWatch, pattern_id: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT episode_key FROM watch_matches
         WHERE watch_pattern_id = $1 AND import_confirmed_at IS NOT NULL AND action <> 'replaced'
         ORDER BY episode_key",
    )
    .bind(pattern_id)
    .fetch_all(&tv.server.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn an_episode_gone_from_the_library_stops_counting_as_held() {
    let tv = TvWatch::start().await;
    tv.indexer.set_search_results(vec![]);
    let source_id = Uuid::now_v7().to_string();
    let pattern_id = want_season(&tv, &source_id, &["3"]).await;
    for key in ["S01E01", "S01E02"] {
        import_key(&tv, pattern_id, key).await;
    }

    want_season(&tv, &source_id, &["2", "3"]).await;

    assert_eq!(held_keys(&tv, pattern_id).await, vec!["S01E01"]);
    tv.server.cleanup().await;
}

#[tokio::test]
async fn a_two_episode_file_counts_as_held_until_both_episodes_are_gone() {
    let tv = TvWatch::start().await;
    tv.indexer.set_search_results(vec![]);
    let source_id = Uuid::now_v7().to_string();
    let pattern_id = want_season(&tv, &source_id, &["3"]).await;
    import_key(&tv, pattern_id, "S01E01-E02").await;

    want_season(&tv, &source_id, &["2", "3"]).await;
    assert_eq!(held_keys(&tv, pattern_id).await, vec!["S01E01-E02"]);

    want_season(&tv, &source_id, &["1", "2", "3"]).await;
    assert!(held_keys(&tv, pattern_id).await.is_empty());
    tv.server.cleanup().await;
}

#[tokio::test]
async fn a_season_pack_missing_an_episode_stops_counting_as_held() {
    let tv = TvWatch::start().await;
    tv.indexer.set_search_results(vec![]);
    let source_id = Uuid::now_v7().to_string();
    let pattern_id = want_season(&tv, &source_id, &[]).await;
    import_key(&tv, pattern_id, "SEASON_PACK").await;

    want_season(&tv, &source_id, &[]).await;
    assert_eq!(held_keys(&tv, pattern_id).await, vec!["SEASON_PACK"]);

    want_season(&tv, &source_id, &["2"]).await;
    assert!(held_keys(&tv, pattern_id).await.is_empty());
    tv.server.cleanup().await;
}
