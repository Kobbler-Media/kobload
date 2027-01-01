use crate::common::tv_watch::{TvWatch, episode_want, usenet_release};

use kobload_api::jobs::handlers::{SearchGates, backlog_search_pattern};
use kobload_api::repositories::quality_profiles::{self, QualityProfileInput};
use kobload_api::repositories::watch as watch_repo;
use serde_json::json;

#[tokio::test]
async fn backlog_grabs_the_best_scored_candidate_not_the_first_listed() {
    let tv = TvWatch::start().await;
    tv.indexer.set_search_results(vec![
        usenet_release("hdtv-720p", "Kitsune.Days.S01E13.720p.HDTV.x264-GRP"),
        usenet_release(
            "web-2160p",
            "Kitsune.Days.S01E13.2160p.WEB-DL.DDP5.1.H.265-GRP",
        ),
    ]);
    let pattern = tv
        .pattern(&episode_want("Kitsune Days", "1", "13", None))
        .await;

    backlog_search_pattern(&tv.server.app_state, &pattern, SearchGates::AUTOMATIC).await;

    assert_eq!(tv.grabbed(pattern.id).await, ["web-2160p"]);
    tv.server.cleanup().await;
}

#[tokio::test]
async fn backlog_keeps_searching_sources_until_a_release_reaches_the_profile_cutoff() {
    let tv = TvWatch::start().await;
    let pool = &tv.server.pool;
    // Searched first: higher priority.
    let second = watch_repo::create_indexer_source(
        pool,
        watch_repo::IndexerSourceInput {
            debrid_mode: None,
            name: "Preferred Newznab".to_string(),
            handler_type: "newznab".to_string(),
            handler_config: json!({ "base_url": "http://localhost:9997" }),
            category_ids: None,
            media_type_ids: vec![],
            enabled: true,
            priority: 1,
            seed_ratio: None,
            seed_time_minutes: None,
            search_mode: None,
            auto_throttle: None,
            api_limit_daily: None,
            download_client_id: None,
            skip_vpn: false,
        },
    )
    .await
    .unwrap();
    tv.indexer.set_source_results(
        second,
        vec![usenet_release(
            "hdtv-720p",
            "Kitsune.Days.S01E13.720p.HDTV.x264-GRP",
        )],
    );
    tv.indexer.set_source_results(
        tv.source.id,
        vec![usenet_release(
            "web-1080p",
            "Kitsune.Days.S01E13.1080p.WEB-DL.DDP5.1.H.264-GRP",
        )],
    );
    let profile_id = quality_profiles::create_quality_profile(
        pool,
        QualityProfileInput {
            name: "Cutoff 1.0".to_string(),
            media_kind: "tv".to_string(),
            upgrade_cutoff_score: Some(1.0),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let mut want = episode_want("Kitsune Days", "1", "13", None);
    if let nats_jobs::MediaWant::TvEpisode {
        quality_profile_id, ..
    } = &mut want
    {
        *quality_profile_id = Some(profile_id);
    }
    let pattern = tv.pattern(&want).await;

    backlog_search_pattern(&tv.server.app_state, &pattern, SearchGates::AUTOMATIC).await;

    assert_eq!(tv.grabbed(pattern.id).await, ["web-1080p"]);
    tv.server.cleanup().await;
}
