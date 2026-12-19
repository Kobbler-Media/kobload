//! Once a want is removed nothing Kobload already had in hand brings it back: not a want
//! request still queued behind the removal, and not a search already running.

use std::time::Duration;

use crate::common::local_only_http_client;
use crate::common::tv_watch::{TvWatch, usenet_release};
use kobload_api::jobs::handlers::{WantRequestHandler, WatchPatternDeleteHandler};
use kobload_api::jobs::worker::JobHandler;
use kobload_api::nats::NatsState;
use kobload_api::repositories::watch as watch_repo;
use serde_json::{Value, json};
use time::OffsetDateTime;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Clone, Copy, Debug)]
enum Removal {
    Page,
    Job,
}

const REMOVALS: [Removal; 2] = [Removal::Page, Removal::Job];

fn season() -> Value {
    json!({
        "kind": "tv_season",
        "show_name": "Kitsune Days",
        "season": "1",
        "episodes_needed": (1..=3)
            .map(|n| json!({ "season": "1", "episode": n.to_string(), "sort_order": n, "in_library": false }))
            .collect::<Vec<_>>(),
        "total_episodes": 3,
        "pack_preference": "auto",
    })
}

fn movie() -> Value {
    json!({ "kind": "movie", "title": "Kitsune Nights", "year": 2026 })
}

fn request(source_id: &str, media_want: Value) -> Value {
    json!({
        "source_system": "kobbler",
        "source_id": source_id,
        "callback_url": "http://localhost:1111/callback",
        "match_mode": "fuzzy",
        "media_want": media_want,
        "auto_download": true,
        "min_score": 0.65,
    })
}

async fn queued(tv: &TvWatch, job_type: &str, at: OffsetDateTime) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO job_status (id, job_type, status, payload, created_at)
         VALUES ($1, $2, 'running', '{}', $3)",
    )
    .bind(id)
    .bind(job_type)
    .bind(at)
    .execute(&tv.server.pool)
    .await
    .unwrap();
    id
}

fn want_handler(tv: &TvWatch) -> WantRequestHandler {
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
}

async fn want_asked_at(tv: &TvWatch, body: &Value, at: OffsetDateTime) {
    let job = queued(tv, "want_request", at).await;
    want_handler(tv)
        .execute(job, body.clone(), CancellationToken::new())
        .await
        .expect("want job");
}

async fn pattern_id(tv: &TvWatch, source_id: &str) -> Option<Uuid> {
    watch_repo::get_pattern_by_source(&tv.server.pool, "kobbler", source_id)
        .await
        .unwrap()
        .map(|p| p.id)
}

async fn remove(tv: &TvWatch, removal: Removal, source_id: &str, at: OffsetDateTime) {
    match removal {
        Removal::Page => {
            let id = pattern_id(tv, source_id)
                .await
                .expect("a pattern to remove");
            tv.server
                .admin_client()
                .post_json("/api/v1/watch/bulk-delete", &json!({ "ids": [id] }))
                .await
                .assert_ok();
        }
        Removal::Job => {
            let job = queued(tv, "watch_pattern_delete", at).await;
            WatchPatternDeleteHandler::new(tv.server.app_state.clone())
                .execute(
                    job,
                    json!({ "source_system": "kobbler", "source_id": source_id }),
                    CancellationToken::new(),
                )
                .await
                .expect("delete job");
        }
    }
}

async fn downloads(tv: &TvWatch) -> Vec<String> {
    sqlx::query_scalar("SELECT name FROM downloads ORDER BY name")
        .fetch_all(&tv.server.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_want_queued_before_its_removal_does_not_bring_the_pattern_back() {
    let tv = TvWatch::start().await;
    tv.indexer.set_search_results(vec![]);
    for removal in REMOVALS {
        let source_id = Uuid::now_v7().to_string();
        let body = request(&source_id, season());
        let asked = OffsetDateTime::now_utc() - time::Duration::minutes(5);
        want_asked_at(&tv, &body, asked).await;
        assert!(pattern_id(&tv, &source_id).await.is_some(), "{removal:?}");

        remove(&tv, removal, &source_id, OffsetDateTime::now_utc()).await;
        let searches = tv.indexer.searches();
        want_asked_at(&tv, &body, asked).await;
        assert_eq!(pattern_id(&tv, &source_id).await, None, "{removal:?}");
        assert_eq!(tv.indexer.searches(), searches, "{removal:?}");

        let again = OffsetDateTime::now_utc() + time::Duration::seconds(1);
        want_asked_at(&tv, &body, again).await;
        assert!(
            pattern_id(&tv, &source_id).await.is_some(),
            "{removal:?}: wanted again since"
        );
    }
    tv.server.cleanup().await;
}

#[tokio::test]
async fn a_removal_that_beats_the_want_to_kobload_still_counts() {
    let tv = TvWatch::start().await;
    tv.indexer.set_search_results(vec![]);
    let source_id = Uuid::now_v7().to_string();
    let now = OffsetDateTime::now_utc();

    remove(&tv, Removal::Job, &source_id, now).await;
    want_asked_at(
        &tv,
        &request(&source_id, season()),
        now - time::Duration::minutes(1),
    )
    .await;

    assert_eq!(pattern_id(&tv, &source_id).await, None);
    tv.server.cleanup().await;
}

#[tokio::test]
async fn a_search_running_when_its_want_is_removed_downloads_nothing() {
    let tv = TvWatch::start().await;
    let episodes: Vec<_> = (1..=3)
        .map(|n| format!("Kitsune.Days.S01E0{n}.1080p.WEB-DL.H264-GRP"))
        .map(|t| usenet_release(&t, &t))
        .collect();
    let film = "Kitsune.Nights.2026.1080p.WEB-DL.H264-GRP";
    for (want, results, grabs) in [
        (season(), episodes, 3),
        (movie(), vec![usenet_release(film, film)], 1),
    ] {
        tv.indexer.set_search_results(results);
        tv.indexer.set_search_delay(Duration::ZERO);
        let kept = Uuid::now_v7().to_string();
        want_asked_at(
            &tv,
            &request(&kept, want.clone()),
            OffsetDateTime::now_utc(),
        )
        .await;
        assert_eq!(downloads(&tv).await.len(), grabs, "{want}: control");

        for removal in REMOVALS {
            sqlx::query("DELETE FROM downloads")
                .execute(&tv.server.pool)
                .await
                .unwrap();
            sqlx::query("DELETE FROM search_cache")
                .execute(&tv.server.pool)
                .await
                .unwrap();
            tv.indexer.set_search_delay(Duration::from_millis(600));
            let source_id = Uuid::now_v7().to_string();
            let body = request(&source_id, want.clone());
            let asked = OffsetDateTime::now_utc();
            let started = tv.indexer.searches();
            tokio::join!(want_asked_at(&tv, &body, asked), async {
                while tv.indexer.searches() == started {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                remove(&tv, removal, &source_id, OffsetDateTime::now_utc()).await;
            });

            assert_eq!(
                downloads(&tv).await,
                Vec::<String>::new(),
                "{removal:?}: {want}"
            );
            assert_eq!(
                tv.indexer.searches() - started,
                1,
                "{removal:?}: the search stops with the want"
            );
        }
        sqlx::query("DELETE FROM downloads")
            .execute(&tv.server.pool)
            .await
            .unwrap();
    }
    tv.server.cleanup().await;
}
