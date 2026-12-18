use serde_json::{Value, json};
use uuid::Uuid;

use crate::common::TestServer;
use kobload_api::decision_log::{FlushPayload, LogRelease, QualityScoreBreakdown, repository};

fn release(title: &str, decision: &str, is_best: bool, total: f64) -> LogRelease {
    LogRelease {
        provider_call_id: None,
        release_title: title.to_string(),
        release_guid: None,
        release_size: None,
        protocol: None,
        indexer_name: None,
        match_score: Some(0.84),
        matched_pattern: None,
        match_mode: None,
        quality_score: Some(0.6),
        quality_score_breakdown: Some(QualityScoreBreakdown {
            resolution_tier: 0.4,
            preferred_source: 0.2,
            total: 0.6,
            ..Default::default()
        }),
        total_score: Some(total),
        parsed_quality: None,
        structural_result: None,
        match_explanation: None,
        decision: decision.to_string(),
        decision_reason: None,
        episode_key: None,
        is_best,
        release_data: None,
    }
}

#[tokio::test]
async fn session_releases_carry_scores_out_of_100() {
    let server = TestServer::start().await;
    let session_id = Uuid::now_v7();
    repository::flush_session(
        &server.pool,
        FlushPayload {
            session_id,
            trigger_type: "manual_search".to_string(),
            watch_pattern_id: None,
            indexer_source_id: None,
            is_test: false,
            outcome: None,
            download_id: None,
            releases_evaluated: 2,
            search_queries: None,
            error_message: None,
            started_at: time::OffsetDateTime::now_utc(),
            finished_at: None,
            duration_ms: None,
            provider_calls: vec![],
            releases: vec![
                release("Film.2026.1080p.WEB-DL-GRP", "accepted", true, 1.46),
                release("Film.2026.CAM-GRP", "rejected_quality", false, 1.46),
            ],
        },
    )
    .await
    .unwrap();

    let body: Value = server
        .admin_client()
        .get(&format!("/api/v1/decision-logs/sessions/{session_id}"))
        .await
        .json();
    let releases = body["releases"].as_array().unwrap();
    let best = &releases[0];
    assert_eq!(best["total_score"], json!(1.46), "raw score kept");
    assert_eq!(best["score"], json!(73));
    assert_eq!(best["match_percent"], json!(84));
    assert_eq!(
        best["score_parts"],
        json!([
            { "key": "match", "points": 42 },
            { "key": "preferred_source", "points": 10 },
            { "key": "resolution_tier", "points": 20 },
            { "key": "tie_breakers", "points": 1 },
        ])
    );
    assert_eq!(releases[1]["score"], json!(0), "ruled out scores nothing");
    server.cleanup().await;
}
