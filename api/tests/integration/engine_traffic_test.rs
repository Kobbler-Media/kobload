//! The usenet engine's traffic history: downloads and streams apart, per account, across
//! engine restarts; how fast each engine play was served; and where it shows.

use serde_json::{Value, json};

use kobload_api::repositories::stream_plays::{self, NewPlay};
use kobload_api::services::speed;

use crate::common::TestClient;
use crate::common::usenet_jobs::EngineFixture;

const STARTED: i64 = 1_765_000_000;

fn reply(started_at: i64, traffic: Value, streams: Value) -> Value {
    json!({
        "started_at": started_at,
        "activity": { "kind": "streaming" }, "speed_bps": null, "providers": [], "jobs": [],
        "streams": streams, "traffic": traffic
    })
}

fn account(id: &str, download: u64, stream: u64, background: u64) -> Value {
    json!({ "server_id": id, "host": format!("news.{id}.test"), "download_bytes": download,
            "stream_bytes": stream, "background_bytes": background, "quota_used_bytes": 9_999 })
}

fn playing(id: u64, release_key: &str, sent: u64, speed: u64) -> Value {
    json!({ "id": id, "name": "Feature.mkv", "kind": "playing", "position_percent": 10,
            "speed_bps": speed, "release_key": release_key, "output": 0, "sent_bytes": sent })
}

async fn sample(fx: &EngineFixture, status: Value) {
    *fx.engine.status_reply.lock().unwrap() = status;
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    speed::sample_engine(&fx.server.app_state).await;
}

async fn minute_bytes(fx: &EngineFixture, kind: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(bytes), 0)::BIGINT FROM engine_traffic_minutes WHERE kind = $1",
    )
    .bind(kind)
    .fetch_one(&fx.server.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn engine_traffic_is_recorded_by_purpose_per_account_across_restarts() {
    let fx = EngineFixture::start().await;
    let a = |d, s, b| account("a", d, s, b);
    sample(&fx, reply(STARTED, json!([a(1_000, 5_000, 10)]), json!([]))).await;
    assert_eq!(
        minute_bytes(&fx, "download").await + minute_bytes(&fx, "stream").await,
        0,
        "the first reading is a baseline: those bytes predate the record"
    );

    sample(
        &fx,
        reply(
            STARTED,
            json!([a(3_000, 9_000, 10), account("b", 0, 0, 0)]),
            json!([]),
        ),
    )
    .await;
    assert_eq!(minute_bytes(&fx, "download").await, 2_000);
    assert_eq!(minute_bytes(&fx, "stream").await, 4_000);
    assert_eq!(minute_bytes(&fx, "background").await, 0);

    // The engine restarted: its counters start again from zero.
    sample(&fx, reply(STARTED + 600, json!([a(500, 0, 0)]), json!([]))).await;
    assert_eq!(minute_bytes(&fx, "download").await, 2_500);

    let peak: i64 = sqlx::query_scalar(
        "SELECT MAX(peak_rate_bps) FROM engine_traffic_minutes WHERE kind = 'stream'",
    )
    .fetch_one(&fx.server.pool)
    .await
    .unwrap();
    assert!(peak > 0 && peak <= 4_000, "{peak}");

    let resp = fx
        .server
        .admin_client()
        .get("/api/v1/admin/usenet/traffic?range=today")
        .await;
    resp.assert_ok();
    let body: Value = resp.json();
    assert_eq!(body["range"], "today");
    assert_eq!(
        body["downloads"]["curve"].as_array().unwrap().len(),
        48,
        "{body}"
    );
    assert!(body["downloads"]["avg_bps"].as_i64().unwrap() > 0, "{body}");
    assert!(body["streams"]["peak_bps"].as_i64().unwrap() > 0, "{body}");
    assert_eq!(body["engine"]["download_bytes"], 500, "{body}");
    assert_eq!(body["engine"]["stream_bytes"], 0);
    assert!(body["engine"]["started_at"].is_string(), "{body}");
    let a_row = body["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["server_id"] == "a")
        .unwrap_or_else(|| panic!("{body}"));
    assert_eq!(a_row["host"], "news.a.test");
    assert_eq!(a_row["today"]["download_bytes"], 2_500);
    assert_eq!(a_row["today"]["stream_bytes"], 4_000);
    assert_eq!(a_row["last_30_days"]["download_bytes"], 2_500);
    assert_eq!(a_row["since_start"]["download_bytes"], 500);
    assert_eq!(
        a_row["quota_used_bytes"], 9_999,
        "the engine's own allowance count"
    );
    // A day older than 30 is left out of the usage.
    sqlx::query(
        "INSERT INTO engine_traffic_days (day, server_id, kind, bytes)
         VALUES (CURRENT_DATE - 90, 'a', 'download', 1000)",
    )
    .execute(&fx.server.pool)
    .await
    .unwrap();
    let body: Value = fx
        .server
        .admin_client()
        .get("/api/v1/admin/usenet/traffic")
        .await
        .json();
    let a_row = &body["accounts"][0];
    assert_eq!(a_row["server_id"], "a", "{body}");
    assert_eq!(a_row["last_30_days"]["download_bytes"], 2_500);

    fx.server
        .admin_client()
        .get("/api/v1/admin/usenet/traffic?range=never")
        .await
        .assert_status(reqwest::StatusCode::BAD_REQUEST);
    TestClient::new(&fx.server.api_url)
        .get("/api/v1/admin/usenet/traffic")
        .await
        .assert_status(reqwest::StatusCode::UNAUTHORIZED);

    let home: Value = fx
        .server
        .admin_client()
        .get("/api/v1/overview")
        .await
        .json();
    assert_eq!(
        home["speed"]["streams"]["curve"].as_array().unwrap().len(),
        48,
        "{home}"
    );
    assert!(
        home["speed"]["streams"]["avg_bps"].as_i64().unwrap() > 0,
        "{home}"
    );
    assert_eq!(
        home["speed"]["avg_bps"], 0,
        "engine bytes don't count twice as downloads"
    );
    let today = home["days"].as_array().unwrap().last().unwrap();
    assert_eq!(today["streamed"], 4_000, "{home}");
    assert_eq!(today["bytes"], 0, "{home}");
    assert_eq!(home["days"][0]["streamed"], 0, "{home}");
    fx.cleanup().await;
}

#[tokio::test]
async fn the_traffic_history_still_answers_when_the_engine_is_down() {
    let fx = EngineFixture::unreachable().await;
    let body: Value = fx
        .server
        .admin_client()
        .get("/api/v1/admin/usenet/traffic")
        .await
        .json();
    assert_eq!(body["range"], "today");
    assert!(body["engine"].is_null(), "{body}");
    assert_eq!(body["accounts"], json!([]));
    fx.cleanup().await;
}

#[tokio::test]
async fn an_engine_play_keeps_how_fast_it_was_served() {
    let fx = EngineFixture::start().await;
    let pool = &fx.server.pool;
    let new = |title: &'static str, source: &'static str, key: &'static str| NewPlay {
        fold_key: title,
        title,
        kind: "movie",
        source,
        provider: None,
        quality: None,
        release_key: Some(key),
        file_id: None,
        search_id: None,
        options_ranked: None,
    };
    let usenet = stream_plays::insert(pool, &new("feature (2026)", "usenet", "rk-feature"))
        .await
        .unwrap();
    let debrid = stream_plays::insert(pool, &new("other (2026)", "debrid", "abc123"))
        .await
        .unwrap();

    let caching = json!({ "id": 8, "name": "Feature.mkv", "kind": "caching_ahead", "position_percent": 30,
        "speed_bps": 1_000_000, "release_key": "RK-Feature", "output": 0, "sent_bytes": 2_000_000 });
    sample(
        &fx,
        reply(
            STARTED,
            json!([]),
            json!([playing(7, "RK-Feature", 8_000_000, 4_000_000), caching]),
        ),
    )
    .await;
    sample(
        &fx,
        reply(
            STARTED,
            json!([]),
            json!([playing(7, "RK-Feature", 20_000_000, 12_000_000)]),
        ),
    )
    .await;

    let detail: Value = fx
        .server
        .admin_client()
        .get(&format!("/api/v1/streams/{usenet}"))
        .await
        .json();
    assert_eq!(detail["speed"]["bytes"], 22_000_000, "{detail}");
    assert_eq!(detail["speed"]["peak_bps"], 12_000_000, "{detail}");
    let avg = detail["speed"]["avg_bps"].as_i64().unwrap();
    assert!(avg > 0 && avg <= 12_000_000, "{detail}");

    let list: Value = fx.server.admin_client().get("/api/v1/streams").await.json();
    let row = |id: uuid::Uuid| {
        list["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id.to_string())
            .cloned()
            .unwrap()
    };
    assert_eq!(row(usenet)["speed"]["bytes"], 22_000_000, "{list}");
    assert!(
        row(debrid).get("speed").is_none(),
        "a debrid play's speed isn't knowable: {list}"
    );

    // Starting the title again measures the new play on its own.
    stream_plays::restart(
        pool,
        usenet,
        &new("feature (2026)", "usenet", "rk-feature"),
        true,
    )
    .await
    .unwrap();
    let again: Value = fx
        .server
        .admin_client()
        .get(&format!("/api/v1/streams/{usenet}"))
        .await
        .json();
    assert!(again.get("speed").is_none(), "{again}");
    fx.cleanup().await;
}
