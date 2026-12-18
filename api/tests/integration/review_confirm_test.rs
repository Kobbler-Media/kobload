//! A "Not sure" card shows which words of the release matched and which nothing could place;
//! "Yes, that's right" closes it and remembers the unplaced words for the want.

use serde_json::{Value, json};

use crate::common::sport::motogp_race_want;
use crate::common::tv_watch::{TvWatch, episode_want};
use kobload_api::repositories::review as review_repo;

const TITLE: &str = "MotoGP.2026.Nippon.Race.1080p";

fn doubtful(title: &str, unexplained: &[&str], alias: Option<&str>) -> Value {
    json!({
        "want": "MotoGP 2026 Japan Race", "media_kind": "sports", "candidates": [],
        "grab": {
            "watch_match_id": uuid::Uuid::new_v4(), "release_key": title, "title": title,
            "match_score": 0.8, "matched_pattern": null, "explanation": null,
            "unexplained": unexplained, "runner_up": null, "suggested_alias": alias
        }
    })
}

#[tokio::test]
async fn confirming_a_doubtful_grab_remembers_its_unplaced_words() {
    let tv = TvWatch::start().await;
    let pattern = tv.pattern(&motogp_race_want()).await;
    let id = review_repo::insert_item(
        &tv.server.pool,
        pattern.id,
        "doubtful",
        &doubtful(TITLE, &["nippon"], Some("nippon")),
    )
    .await
    .unwrap()
    .unwrap();
    let client = tv.server.admin_client();

    let listed: Value = client.get("/api/v1/review").await.json();
    let spans = listed["items"][0]["spans"].as_array().unwrap().clone();
    let joined: String = spans.iter().map(|s| s["text"].as_str().unwrap()).collect();
    assert_eq!(joined, TITLE, "the spans spell the name");
    let state_of = |word: &str| {
        spans
            .iter()
            .find(|s| s["text"].as_str().unwrap().split('.').any(|w| w == word))
            .map(|s| s["state"].as_str().unwrap().to_string())
            .unwrap_or_else(|| panic!("{word} not a span: {spans:?}"))
    };
    assert_eq!(state_of("Nippon"), "unplaced");
    assert_eq!(state_of("MotoGP"), "matched");
    assert_eq!(state_of("1080p"), "plain");

    let resp = client.post(&format!("/api/v1/review/{id}/confirm")).await;
    resp.assert_ok();
    let confirmed: Value = resp.json();
    let remembered = confirmed["remembered"].as_array().unwrap();
    assert_eq!(remembered.len(), 1, "{confirmed}");
    assert_eq!(remembered[0]["alias"], "nippon");
    assert_eq!(remembered[0]["scope"], "sport_want");
    let open: Value = client.get("/api/v1/review/count").await.json();
    assert_eq!(open["open"], 0);
    let aliases: Value = client.get("/api/v1/learned-aliases").await.json();
    assert_eq!(aliases.as_array().unwrap().len(), 1);

    let again = client.post(&format!("/api/v1/review/{id}/confirm")).await;
    assert_eq!(again.status, reqwest::StatusCode::CONFLICT);
    tv.server.cleanup().await;
}

#[tokio::test]
async fn confirming_a_grab_with_nothing_unplaced_remembers_nothing() {
    let tv = TvWatch::start().await;
    let pattern = tv.pattern(&episode_want("Stick", "2", "8", Some(1))).await;
    let id = review_repo::insert_item(
        &tv.server.pool,
        pattern.id,
        "doubtful",
        &doubtful("Stick.S02E08.1080p", &[], None),
    )
    .await
    .unwrap()
    .unwrap();
    let missed = tv.pattern(&episode_want("Other", "1", "1", None)).await;
    let missed_id = review_repo::insert_item(
        &tv.server.pool,
        missed.id,
        "missed",
        &json!({ "want": "Other", "media_kind": "tv", "candidates": [] }),
    )
    .await
    .unwrap()
    .unwrap();
    let client = tv.server.admin_client();
    let confirmed: Value = client
        .post(&format!("/api/v1/review/{id}/confirm"))
        .await
        .json();
    assert_eq!(confirmed["remembered"], json!([]));
    let wrong = client
        .post(&format!("/api/v1/review/{missed_id}/confirm"))
        .await;
    assert_eq!(
        wrong.status,
        reqwest::StatusCode::UNPROCESSABLE_ENTITY,
        "a missed item has no grab to confirm"
    );
    tv.server.cleanup().await;
}
