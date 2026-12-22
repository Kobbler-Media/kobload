use std::time::Duration;

use axum::http::StatusCode;
use kob_usenet::vendor::testkit::{Impairment, LoopbackServer};
use usenet_proto::Purpose;

use crate::support::{Fixture, Harness, collect, output, token};

const FIRST_BYTE: &str = "kobload_usenet_stream_first_byte_seconds";
const WAITS: &str = "kobload_usenet_stream_wait_seconds_total";
const REPLY_DELAY: Duration = Duration::from_millis(60);

fn value(text: &str, series: &str) -> f64 {
    text.lines()
        .find_map(|line| line.strip_prefix(series)?.strip_prefix(' '))
        .unwrap_or_else(|| panic!("missing {series}"))
        .parse()
        .unwrap()
}

#[tokio::test]
async fn a_read_reports_its_first_byte_and_what_its_articles_waited_on() {
    for (purpose, label, other) in [
        (Purpose::Play, "play", "cache"),
        (Purpose::Cache, "cache", "play"),
    ] {
        let fixture = Fixture::feature();
        let nntp = LoopbackServer::start_impaired(
            fixture.articles(),
            Impairment {
                handshake_delay: Duration::from_millis(5),
                response_delay: REPLY_DELAY,
                bandwidth: None,
            },
        )
        .await
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let harness = Harness::new(dir.path(), &nntp).await;
        let release = harness.import(&fixture, "idx:guid").await;
        let index = output(&release, "Feature.2026.mkv");
        let response = harness
            .stream(
                "GET",
                &token(&release.release_key, index, purpose),
                Some("bytes=40000-99999"),
            )
            .await;
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(collect(response).await.1, None);

        let text = harness.metrics().await;
        let count = |l: &str| value(&text, &format!("{FIRST_BYTE}_count{{purpose=\"{l}\"}}"));
        assert_eq!((count(label), count(other)), (1.0, 0.0));
        let sum = value(&text, &format!("{FIRST_BYTE}_sum{{purpose=\"{label}\"}}"));
        assert!(sum >= REPLY_DELAY.as_secs_f64() * 0.9, "{sum}");
        let provider = |l: &str| {
            value(
                &text,
                &format!("{WAITS}{{purpose=\"{l}\",cause=\"provider\"}}"),
            )
        };
        assert!(provider(label) >= REPLY_DELAY.as_secs_f64() * 0.9);
        assert_eq!(provider(other), 0.0);
        assert!(!text.contains(fixture.message_id(0, 0)));
    }
}
