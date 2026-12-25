use axum::http::StatusCode;
use kob_usenet::vendor::testkit::LoopbackServer;
use usenet_proto::HealthSample;

use crate::support::{Fixture, Harness, json};

#[tokio::test]
async fn a_health_sample_counts_missing_articles_of_an_imported_release() {
    let fixture = Fixture::season();
    let articles: usize = fixture.files.iter().map(|f| f.articles.len()).sum();
    let nntp = LoopbackServer::start(fixture.without(0, 5)).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let harness = Harness::new(dir.path(), &nntp).await;
    let release = harness.import(&fixture, "idx:guid").await;
    let health = |query: &'static str| {
        let uri = format!("/v1/releases/{}/health{query}", release.release_key);
        let harness = &harness;
        async move { harness.control("POST", &uri, None).await }
    };

    let bodies = nntp.body_commands();
    let full = health("?percent=100").await;
    assert_eq!(full.status(), StatusCode::OK);
    assert_eq!(
        json::<HealthSample>(full).await,
        HealthSample {
            checked: articles,
            missing: 1
        }
    );

    let sampled = health("?percent=5").await;
    assert_eq!(sampled.status(), StatusCode::OK);
    let sampled: HealthSample = json(sampled).await;
    assert!(
        (1..=articles.div_ceil(20)).contains(&sampled.checked),
        "{sampled:?}"
    );

    for (query, missing) in [("?articles=4&output=0", 1), ("?articles=4&output=1", 0)] {
        let quick: HealthSample = json(health(query).await).await;
        assert!(quick.checked > 0, "{query}: {quick:?}");
        assert_eq!(quick.missing, missing, "{query}");
    }
    assert_eq!(
        nntp.body_commands(),
        bodies,
        "a quick check never fetches bodies"
    );

    for invalid in ["", "?output=0", "?percent=5&articles=4", "?articles=0"] {
        assert_eq!(
            health(invalid).await.status(),
            StatusCode::BAD_REQUEST,
            "{invalid:?}"
        );
    }

    let one_file: HealthSample = json(health("?percent=100&output=1").await).await;
    assert!(one_file.checked > 0, "{one_file:?}");
    assert_eq!(
        health("?percent=100&output=2").await.status(),
        StatusCode::NOT_FOUND,
        "the season has two outputs"
    );

    let unknown = harness
        .control(
            "POST",
            &format!("/v1/releases/nzb-{}/health?percent=5", "0".repeat(64)),
            None,
        )
        .await;
    assert_eq!(unknown.status(), StatusCode::NOT_FOUND);
}
