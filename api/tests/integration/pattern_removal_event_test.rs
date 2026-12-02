//! Every way kobload removes a watch pattern on its own tells the source, so
//! Kobbler never keeps showing a want nothing is watching for.

use crate::common::TestServer;

use serde_json::json;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use kobload_api::jobs::handlers::UpgradeCleanupHandler;
use kobload_api::jobs::worker::JobHandler;
use kobload_api::repositories::watch as watch_repo;
use kobload_api::types::WatchPatternStreamEvent;
use kobload_api::watch::cleanup_orphaned_patterns;
use tokio_util::sync::CancellationToken;

async fn movie_pattern(server: &TestServer, upgrade_allowed: bool) -> Uuid {
    watch_repo::create_pattern(
        &server.pool,
        "kobbler",
        &Uuid::now_v7().to_string(),
        watch_repo::WatchPatternInput {
            callback_url: "http://localhost:1111/callback".to_string(),
            patterns: vec!["Spider-Man Brand New Day".to_string()],
            media_want: None,
            match_targets: None,
            match_mode: Some("fuzzy".to_string()),
            min_score: Some(0.5),
            media_type_id: None,
            auto_download: true,
            metadata: Some(json!({ "source_type": "movie" })),
            enabled: true,
            upgrade_allowed,
            search_not_before: None,
        },
    )
    .await
    .expect("create pattern")
}

async fn confirm_import(server: &TestServer, pattern_id: Uuid) {
    sqlx::query(
        "INSERT INTO watch_matches
             (watch_pattern_id, release_guid, release_title, release_data, match_score, action,
              import_confirmed_at)
         VALUES ($1, 'guid-1', 'Spider-Man Brand New Day 2026 HDTS', '{}', 1.0, 'downloaded', NOW())",
    )
    .bind(pattern_id)
    .execute(&server.pool)
    .await
    .expect("insert match");
}

async fn pattern_exists(server: &TestServer, id: Uuid) -> bool {
    sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM watch_patterns WHERE id = $1)")
        .bind(id)
        .fetch_one(&server.pool)
        .await
        .unwrap()
}

fn deleted_ids(rx: &mut tokio::sync::broadcast::Receiver<WatchPatternStreamEvent>) -> Vec<Uuid> {
    let mut ids = Vec::new();
    while let Ok(event) = rx.try_recv() {
        if let WatchPatternStreamEvent::Deleted { id } = event {
            ids.push(id);
        }
    }
    ids
}

#[tokio::test]
async fn expired_upgrade_window_announces_the_deletion() {
    let server = TestServer::start().await;
    let expired = movie_pattern(&server, true).await;
    let open = movie_pattern(&server, true).await;
    let now = OffsetDateTime::now_utc();
    watch_repo::set_upgrade_until(&server.pool, expired, now - Duration::hours(1))
        .await
        .unwrap();
    watch_repo::set_upgrade_until(&server.pool, open, now + Duration::hours(1))
        .await
        .unwrap();
    let mut rx = server.app_state.watch_pattern_events.subscribe();

    UpgradeCleanupHandler::new(server.app_state.clone())
        .execute(Uuid::now_v7(), json!({}), CancellationToken::new())
        .await
        .expect("upgrade cleanup");

    assert_eq!(deleted_ids(&mut rx), vec![expired]);
    assert!(!pattern_exists(&server, expired).await);
    assert!(pattern_exists(&server, open).await);
    server.cleanup().await;
}

#[tokio::test]
async fn orphan_without_upgrades_announces_the_deletion() {
    let server = TestServer::start().await;
    let pattern = movie_pattern(&server, false).await;
    confirm_import(&server, pattern).await;
    let mut rx = server.app_state.watch_pattern_events.subscribe();

    cleanup_orphaned_patterns(&server.app_state).await;

    assert_eq!(deleted_ids(&mut rx), vec![pattern]);
    assert!(!pattern_exists(&server, pattern).await);
    server.cleanup().await;
}
