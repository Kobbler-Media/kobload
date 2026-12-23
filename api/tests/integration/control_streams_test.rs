//! The Streaming page's always-on record of plays: written for every play the user asks for
//! whatever the debrid logging switch says, folding repeat plays and the options tried within
//! one play, finished by the resolve and by Kobbler's outcome report, kept 90 days.

use std::time::Duration;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::common::debrid_mock::MockRelease;
use crate::common::resolve_fixture::Fixture;
use crate::common::stream_fixtures::hash;
use crate::common::usenet::UsenetRig;
use kobload_api::jobs::worker::JobHandler;
use nats_jobs::types::StreamPriority;

const FILM: &str = "Clayface.2026.1080p.WEB-DL.x264-GRP";

async fn page(fx: &Fixture, query: &str) -> Value {
    let resp = fx
        .server
        .admin_client()
        .get(&format!("/api/v1/streams{query}"))
        .await;
    assert_eq!(resp.status, 200, "{}", resp.text());
    resp.json()
}

async fn detail(fx: &Fixture, id: &str) -> Value {
    let resp = fx
        .server
        .admin_client()
        .get(&format!("/api/v1/streams/{id}"))
        .await;
    assert_eq!(resp.status, 200, "{}", resp.text());
    resp.json()
}

fn kinds(detail: &Value) -> Vec<&str> {
    detail["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["kind"].as_str().unwrap())
        .collect()
}

async fn play(fx: &Fixture, h: &str, title: &str) -> Value {
    fx.http_resolve_with(h, json!({ "release_title": title }))
        .await
}

async fn age(fx: &Fixture, id: &str, interval: &str) {
    sqlx::query("UPDATE stream_plays SET updated_at = updated_at - $2::interval WHERE id = $1")
        .bind(id.parse::<Uuid>().unwrap())
        .bind(interval)
        .execute(&fx.server.pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_play_is_recorded_with_debrid_logging_off() {
    let fx = Fixture::new(0, &[(&hash('a'), MockRelease::Cached)]).await;
    let resolved = play(&fx, &hash('a'), FILM).await;
    assert!(resolved.get("stream_url").is_some(), "{resolved}");

    let listed = page(&fx, "").await;
    let items = listed["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{listed}");
    let item = &items[0];
    assert_eq!(item["title"], "Clayface (2026)");
    assert_eq!(item["kind"], "movie");
    assert_eq!(item["source"], "debrid");
    assert_eq!(item["quality"], "1080p WEB-DL");
    assert_eq!(item["outcome"], "playing");
    assert_eq!(item["plays"], 1);
    assert_eq!(item["options_tried"], 1);
    assert_eq!(item["played_at"].as_array().unwrap().len(), 1);
    assert!(item["started_in_ms"].as_i64().is_some(), "{item}");
    assert_eq!(item["pill"], json!({ "label": "Playing", "tone": "live" }));
    assert!(listed.get("next").is_none());

    let story = detail(&fx, item["id"].as_str().unwrap()).await;
    assert_eq!(kinds(&story), ["asked", "handed"]);
    assert_eq!(story["steps"][1]["tone"], "ok");
    assert_eq!(story["steps"][0]["event_ids"].as_array().unwrap().len(), 1);
    fx.server.cleanup().await;
}

#[tokio::test]
async fn options_tried_within_one_play_and_repeat_plays_fold_into_one_row() {
    let fx = Fixture::new(
        0,
        &[
            (&hash('r'), MockRelease::Refused),
            (&hash('a'), MockRelease::Cached),
        ],
    )
    .await;
    play(&fx, &hash('r'), FILM).await;
    let first = page(&fx, "").await;
    assert_eq!(first["items"][0]["outcome"], "failed");
    assert!(first["items"][0]["reason"].as_str().is_some(), "{first}");

    play(&fx, &hash('a'), "Clayface.2026.2160p.WEB-DL.x265-OTHER").await;
    let listed = page(&fx, "").await;
    let items = listed["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "one row per title: {listed}");
    assert_eq!(items[0]["options_tried"], 2);
    assert_eq!(items[0]["plays"], 1);
    assert_eq!(items[0]["outcome"], "playing");
    assert_eq!(items[0]["quality"], "2160p WEB-DL");
    let id = items[0]["id"].as_str().unwrap().to_string();
    assert_eq!(
        kinds(&detail(&fx, &id).await),
        ["asked", "turned_down", "retried", "handed"]
    );

    play(&fx, &hash('a'), FILM).await;
    let again = page(&fx, "").await;
    assert_eq!(again["items"].as_array().unwrap().len(), 1);
    assert_eq!(again["items"][0]["plays"], 2, "{again}");
    assert_eq!(again["items"][0]["options_tried"], 1);
    assert_eq!(again["items"][0]["played_at"].as_array().unwrap().len(), 2);

    age(&fx, &id, "1 day").await;
    let played = page(&fx, "?outcome=played").await;
    assert_eq!(played["items"][0]["outcome"], "played");
    assert_eq!(
        played["items"][0]["pill"],
        json!({ "label": "Played 2 times", "tone": "ok" })
    );
    fx.server.cleanup().await;
}

#[tokio::test]
async fn kobblers_outcome_report_finishes_the_play() {
    let fx = Fixture::new(0, &[(&hash('a'), MockRelease::Cached)]).await;
    play(&fx, &hash('a'), FILM).await;
    let resp = fx
        .server
        .admin_client()
        .post_json(
            "/api/v1/stream/outcome",
            &json!({ "release_key": hash('a').to_uppercase(), "ok": false, "reason": "The video stalled" }),
        )
        .await;
    assert_eq!(resp.status, 204, "{}", resp.text());

    let failed = page(&fx, "?outcome=failed").await;
    let item = &failed["items"][0];
    assert_eq!(item["outcome"], "failed");
    assert_eq!(item["reason"], "The video stalled");
    assert_eq!(
        item["pill"],
        json!({ "label": "Couldn't play", "tone": "err" })
    );
    assert!(
        page(&fx, "?outcome=played").await["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        kinds(&detail(&fx, item["id"].as_str().unwrap()).await),
        ["asked", "handed", "turned_down"]
    );
    fx.server.cleanup().await;
}

#[tokio::test]
async fn warm_resolves_are_not_plays() {
    let fx = Fixture::new(0, &[(&hash('a'), MockRelease::Cached)]).await;
    fx.resolve_with(&hash('a'), None, Some(StreamPriority::Warm))
        .await
        .unwrap();
    assert!(page(&fx, "").await["items"].as_array().unwrap().is_empty());
    fx.server.cleanup().await;
}

#[tokio::test]
async fn the_list_pages_and_filters_by_source() {
    let fx = Fixture::new(
        0,
        &[
            (&hash('a'), MockRelease::Cached),
            (&hash('b'), MockRelease::Cached),
            (&hash('c'), MockRelease::Cached),
        ],
    )
    .await;
    play(&fx, &hash('a'), "First.Film.2024.1080p.WEB-DL-GRP").await;
    play(&fx, &hash('b'), "Second.Film.2025.1080p.WEB-DL-GRP").await;
    play(&fx, &hash('c'), "Show.S02E08.720p.HDTV-GRP").await;

    let first = page(&fx, "?limit=2").await;
    let titles: Vec<&str> = first["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["Show · S02E08", "Second Film (2025)"]);
    assert_eq!(first["items"][0]["kind"], "tv");
    let next = first["next"].as_str().expect("a next cursor");
    let second = page(&fx, &format!("?limit=2&before={next}")).await;
    assert_eq!(second["items"][0]["title"], "First Film (2024)");
    assert_eq!(second["items"].as_array().unwrap().len(), 1);

    assert_eq!(
        page(&fx, "?source=debrid").await["items"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert!(
        page(&fx, "?source=usenet").await["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    for bad in ["?source=carrier-pigeon", "?outcome=maybe", "?before=nope"] {
        let resp = fx
            .server
            .admin_client()
            .get(&format!("/api/v1/streams{bad}"))
            .await;
        assert_eq!(resp.status, 400, "{bad}");
    }
    fx.server.cleanup().await;
}

#[tokio::test]
async fn the_routes_need_a_token_and_unknown_plays_are_not_found() {
    let fx = Fixture::new(0, &[]).await;
    let anon = fx.server.anon_client();
    for path in [
        "/api/v1/streams".to_string(),
        format!("/api/v1/streams/{}", Uuid::now_v7()),
        "/api/v1/streams/stream".to_string(),
    ] {
        assert_eq!(anon.get(&path).await.status, 401, "{path}");
    }
    let resp = fx
        .server
        .admin_client()
        .get(&format!("/api/v1/streams/{}", Uuid::now_v7()))
        .await;
    assert_eq!(resp.status, 404);
    fx.server.cleanup().await;
}

#[tokio::test]
async fn the_event_stream_announces_new_plays() {
    let fx = Fixture::new(0, &[(&hash('a'), MockRelease::Cached)]).await;
    let mut events = reqwest::Client::new()
        .get(format!(
            "{}/api/v1/streams/stream?token={}",
            fx.server.api_url, fx.server.admin_token
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(events.status(), 200);
    play(&fx, &hash('a'), FILM).await;
    let id = page(&fx, "").await["items"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let mut seen = String::new();
    tokio::time::timeout(Duration::from_secs(10), async {
        while !(seen.contains("\"created\"") && seen.contains(&id)) {
            let chunk = events.chunk().await.unwrap().expect("stream open");
            seen.push_str(&String::from_utf8_lossy(&chunk));
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no created event for {id}: {seen}"));
    assert!(seen.contains("Clayface (2026)"), "{seen}");
    fx.server.cleanup().await;
}

#[tokio::test]
async fn the_cleanup_job_keeps_ninety_days() {
    let fx = Fixture::new(
        0,
        &[
            (&hash('a'), MockRelease::Cached),
            (&hash('b'), MockRelease::Cached),
        ],
    )
    .await;
    play(&fx, &hash('a'), FILM).await;
    play(&fx, &hash('b'), "Other.Film.2025.1080p.WEB-DL-GRP").await;
    let items = page(&fx, "").await["items"].as_array().unwrap().clone();
    let old = items[0]["id"].as_str().unwrap().to_string();
    let kept = items[1]["id"].as_str().unwrap().to_string();
    age(&fx, &old, "91 days").await;
    age(&fx, &kept, "89 days").await;

    kobload_api::jobs::handlers::CacheCleanupHandler::new(fx.server.pool.clone())
        .execute(
            Uuid::now_v7(),
            json!({}),
            tokio_util::sync::CancellationToken::new(),
        )
        .await
        .unwrap();
    let left: Vec<String> = page(&fx, "").await["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(left, [kept]);
    fx.server.cleanup().await;
}

#[tokio::test]
async fn a_usenet_play_is_recorded_under_usenet() {
    let rig = UsenetRig::start().await;
    rig.engine
        .layout("g-play", &[("Engine.Movie.2026.1080p.mkv", 4_000_000_000)]);
    let nzb_ref = rig
        .list("g-play", "Engine.Movie.2026.1080p.BluRay.x264-NZB")
        .await;
    let (status, body) = rig.resolve(json!({ "nzb_ref": nzb_ref })).await;
    assert_eq!(status, 200, "{body}");

    let resp = rig
        .tv
        .server
        .admin_client()
        .get("/api/v1/streams?source=usenet")
        .await;
    let listed: Value = resp.json();
    let item = &listed["items"][0];
    assert_eq!(item["title"], "Engine Movie (2026)", "{listed}");
    assert_eq!(item["source"], "usenet");
    assert_eq!(item["outcome"], "playing");

    let resp = rig
        .tv
        .server
        .admin_client()
        .post_json(
            "/api/v1/stream/outcome",
            &json!({ "release_key": body["release_key"], "ok": true }),
        )
        .await;
    assert_eq!(resp.status, 204);
    let resp = rig
        .tv
        .server
        .admin_client()
        .get(&format!("/api/v1/streams/{}", item["id"].as_str().unwrap()))
        .await;
    let story: Value = resp.json();
    assert_eq!(kinds(&story), ["asked", "handed", "checked"]);
}
