//! A release grabbed by hand for a want is parsed as the want's kind. The
//! pattern search modal posts no `media_kind`, so a MotoGP race was parsed as
//! a movie titled "MotoGP" and lost its location, round and session. The grab
//! also counts as the want's own, so nothing else is fetched for it.

use serde_json::json;

use crate::common::sport::motogp_race_want;
use crate::common::tv_watch::TvWatch;
use kobload_api::repositories::clients as clients_repo;
use serde_json::Value;
use uuid::Uuid;

async fn grab(tv: &TvWatch, pattern_id: Uuid, protocol: &str, url: &str) -> Uuid {
    let response = tv
        .server
        .admin_client()
        .post_json(
            "/api/v1/downloads",
            &json!({
                "source": "manual",
                "protocol": protocol,
                "name": "MotoGP.2026.Round16.Japan.Race.1080p.WEB.h264-VERUM",
                "download_url": url,
                "callback_url": "http://localhost:1111/callback",
                "metadata": {"origin": "manual-search", "pattern_id": pattern_id},
            }),
        )
        .await;
    response.assert_ok();
    response.json::<Value>()["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}

#[tokio::test]
async fn a_manual_grab_counts_as_the_wants_own_and_lets_a_held_release_go() {
    let tv = TvWatch::start().await;
    clients_repo::create_client(
        &tv.server.pool,
        clients_repo::DownloadClientInput {
            name: "Mock Torrent Client".to_string(),
            client_type: "mock".to_string(),
            protocol: "torrent".to_string(),
            base_url: "http://localhost:9999".to_string(),
            is_default: true,
            enabled: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let pattern = tv.pattern(&motogp_race_want()).await;
    sqlx::query(
        "INSERT INTO watch_matches (watch_pattern_id, release_guid, release_title, release_data, match_score, matched_pattern, action, held, hold_until)
         VALUES ($1, 'h', 'MotoGP.2026.Japan.Race', '{}', 0.9, 'auto', 'held', TRUE, NOW() + INTERVAL '1 hour')",
    )
    .bind(pattern.id)
    .execute(&tv.server.pool)
    .await
    .unwrap();

    let missing = format!("{}/no-such-nzb", tv.server.api_url);
    let magnet = format!("magnet:?xt=urn:btih:{}", "a".repeat(40));
    for (protocol, url, state) in [
        ("usenet", missing.as_str(), "holding"),
        ("torrent", magnet.as_str(), "downloading"),
    ] {
        let id = grab(&tv, pattern.id, protocol, url).await;
        let want: Value = tv
            .server
            .admin_client()
            .get(&format!("/api/v1/watch/{}", pattern.id))
            .await
            .json();
        assert_eq!(want["pattern"]["state"], state, "{protocol}: {want}");
        assert!(
            want["matches"]
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m["download_id"] == id.to_string()),
            "{protocol}: {want}"
        );
    }
    let held: bool = sqlx::query_scalar("SELECT held FROM watch_matches WHERE release_guid = 'h'")
        .fetch_one(&tv.server.pool)
        .await
        .unwrap();
    assert!(!held);
    tv.server.cleanup().await;
}

#[tokio::test]
async fn a_manual_grab_for_a_sport_pattern_is_parsed_as_sport() {
    let tv = TvWatch::start().await;
    let pattern = tv.pattern(&motogp_race_want()).await;
    let id = grab(&tv, pattern.id, "usenet", "http://example.invalid/motogp").await;

    let (media_kind,): (Option<String>,) =
        sqlx::query_as("SELECT media_kind FROM downloads WHERE id = $1")
            .bind(id)
            .fetch_one(&tv.server.pool)
            .await
            .unwrap();
    assert_eq!(media_kind.as_deref(), Some("sports"));
    tv.server.cleanup().await;
}
