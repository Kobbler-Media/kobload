//! Download history for web-v2: speed sampling by the poller, the extended list and detail,
//! the download story and Home's overview.

use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use usenet_proto::{JobProvider, JobState};
use uuid::Uuid;

use kobload_api::download_clients::ScannedFile;
use kobload_api::repositories::downloads::history::{self, Sample};
use kobload_api::services::speed;
use kobload_api::services::story::events;

use crate::common::TestServer;
use crate::common::usenet_jobs::EngineFixture;

struct Dl<'a> {
    name: &'a str,
    status: &'a str,
    media_kind: Option<&'a str>,
    created_ago_min: i64,
    imported: bool,
    callback_url: &'a str,
    error: Option<&'a str>,
    release: Value,
}

impl Default for Dl<'_> {
    fn default() -> Self {
        Self {
            name: "Clayface.2026.REPACK.1080p.MA.WEB-DL.DDP5.1.Atmos.H.264-Kitsune",
            status: "completed",
            media_kind: Some("movies"),
            created_ago_min: 60,
            imported: true,
            callback_url: "http://kobbler.test/ingest",
            error: None,
            release: json!({ "indexer": "NZBgeek", "size": 6_700_000_000i64 }),
        }
    }
}

async fn insert(pool: &PgPool, dl: Dl<'_>) -> Uuid {
    let id = Uuid::now_v7();
    let created = OffsetDateTime::now_utc() - Duration::minutes(dl.created_ago_min);
    sqlx::query(
        r#"INSERT INTO downloads (id, source, protocol, name, download_url, callback_url, metadata,
               status, media_kind, created_at, updated_at, import_confirmed_at, error, release_payload)
           VALUES ($1, 'kobbler', 'usenet', $2, $3, $4, '{}', $5, $6, $7, $7,
                   CASE WHEN $8 THEN $7 + INTERVAL '3 minutes' END, $9, $10)"#,
    )
    .bind(id)
    .bind(dl.name)
    .bind(format!("http://idx.test/{id}"))
    .bind(dl.callback_url)
    .bind(dl.status)
    .bind(dl.media_kind)
    .bind(created)
    .bind(dl.imported)
    .bind(dl.error)
    .bind(dl.release)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn want(pool: &PgPool, title: &str) -> Uuid {
    sqlx::query_scalar(
        r#"INSERT INTO watch_patterns (source_system, source_id, callback_url, patterns, metadata)
           VALUES ('kobbler', $1, '', ARRAY[$2], '{}') RETURNING id"#,
    )
    .bind(Uuid::new_v4().to_string())
    .bind(title)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn link(pool: &PgPool, want: Uuid, download: Uuid, data: Value) {
    sqlx::query(
        r#"INSERT INTO watch_matches (watch_pattern_id, release_guid, release_title, release_data,
               match_score, quality_score, action, download_id)
           VALUES ($1, $2, 'r', $3, 1.0, 0.84, 'downloaded', $4)"#,
    )
    .bind(want)
    .bind(Uuid::new_v4().to_string())
    .bind(data)
    .bind(download)
    .execute(pool)
    .await
    .unwrap();
}

async fn event(pool: &PgPool, id: Uuid, kind: &str, details: Value, ago_min: i64) {
    sqlx::query(
        "INSERT INTO download_events (download_id, event_type, message, details, created_at) VALUES ($1, $2, $2, $3, $4)",
    )
    .bind(id)
    .bind(kind)
    .bind(details)
    .bind(OffsetDateTime::now_utc() - Duration::minutes(ago_min))
    .execute(pool)
    .await
    .unwrap();
}

fn row(items: &Value, id: Uuid) -> Option<&Value> {
    items
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id.to_string())
}

#[tokio::test]
async fn the_poller_samples_engine_downloads_and_finishes_their_timing() {
    let fx = EngineFixture::start().await;
    fx.add_usenet_client(true).await;
    let id = fx
        .grab("g-hist", None, json!({ "indexer": "NZBgeek" }))
        .await;
    let job = id.to_string();

    let picked: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM download_events WHERE download_id = $1 AND event_type = 'picked' AND details->>'by' = 'manual'",
    )
    .bind(id)
    .fetch_one(&fx.server.pool)
    .await
    .unwrap();
    assert_eq!(picked, 1, "a grab from search records its pick");

    fx.poll().await;
    assert!(
        history::samples(&fx.server.pool, id)
            .await
            .unwrap()
            .is_empty(),
        "a queued job with no bytes is still waiting its turn"
    );

    fx.set(&job, |j| {
        j.state = JobState::Downloading;
        j.progress = 0.5;
        j.total_bytes = 1_000_000;
        j.downloaded_bytes = 500_000;
        j.speed_bps = Some(100_000);
    });
    fx.poll().await;
    let samples = history::samples(&fx.server.pool, id).await.unwrap();
    assert_eq!(samples.len(), 1, "{samples:?}");
    assert_eq!(samples[0].rate_bps, 100_000);
    assert_eq!(samples[0].bytes_done, 500_000);

    // The engine's own fast sampling path reads /v1/status.
    *fx.engine.status_reply.lock().unwrap() = json!({
        "started_at": 1_765_000_000, "traffic": [],
        "activity": { "kind": "downloading" }, "speed_bps": 150_000, "providers": [],
        "jobs": [{ "id": job, "phase": "downloading", "downloaded_bytes": 700_000,
                   "total_bytes": 1_000_000, "speed_bps": 150_000, "eta_seconds": 2,
                   "waiting": null }],
        "streams": []
    });
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    speed::sample_engine(&fx.server.app_state).await;
    let samples = history::samples(&fx.server.pool, id).await.unwrap();
    assert_eq!(
        samples.last().map(|s| s.rate_bps),
        Some(150_000),
        "{samples:?}"
    );

    let live = fx
        .server
        .admin_client()
        .get(&format!("/api/v1/downloads/{id}"))
        .await;
    live.assert_ok();
    let body: Value = live.json();
    assert_eq!(body["speed"]["live_bps"], 150_000, "{body}");
    assert!(
        body["pill"]["label"]
            .as_str()
            .unwrap()
            .starts_with("Downloading"),
        "{body}"
    );
    assert_eq!(body["pill"]["tone"], "live");

    fx.touch("kobload/Job/Job.S01E01.mkv");
    let storage = fx.path("kobload/Job").to_string_lossy().into_owned();
    fx.set(&job, |j| {
        j.state = JobState::Completed;
        j.progress = 1.0;
        j.downloaded_bytes = 1_000_000;
        j.speed_bps = None;
        j.storage = Some(storage);
        j.providers = vec![
            JobProvider {
                server_id: "a".into(),
                host: "news.ninja.test".into(),
                bytes: 820,
            },
            JobProvider {
                server_id: "b".into(),
                host: "news.farm.test".into(),
                bytes: 180,
            },
        ];
    });
    fx.poll().await;

    let timing = history::timing(&fx.server.pool, id).await.unwrap().unwrap();
    assert!(timing.finished_at.is_some());
    assert!(timing.started_at.is_some());
    assert_eq!(timing.bytes_total, Some(1_000_000));
    assert!(timing.avg_rate_bps.unwrap() > 0);
    assert!(timing.peak_rate_bps.unwrap() >= 150_000);

    let day_bytes: i64 = sqlx::query_scalar(
        "SELECT bytes FROM throughput_days WHERE day = (NOW() AT TIME ZONE 'UTC')::date",
    )
    .fetch_one(&fx.server.pool)
    .await
    .unwrap();
    assert_eq!(day_bytes, 1_000_000, "every byte is counted once");

    let resp = fx
        .server
        .admin_client()
        .get(&format!("/api/v1/downloads/{id}"))
        .await;
    resp.assert_ok();
    let body: Value = resp.json();
    assert_eq!(body["title"], "g-hist · S01E01");
    assert_eq!(body["kind"], "tv");
    assert!(body["finished_at"].is_string());
    assert!(body["duration_ms"].as_i64().is_some());
    let points = body["speed"]["samples"].as_array().unwrap();
    assert!(points.len() >= 2 && points.len() <= 120, "{points:?}");
    assert_eq!(body["providers"][0]["name"], "news.ninja.test");
    assert!((body["providers"][0]["share"].as_f64().unwrap() - 0.82).abs() < 0.001);
    for field in [
        "download_client_name",
        "files_json",
        "callback_attempts",
        "client_progress",
        "download_url",
        "source",
    ] {
        assert!(body.get(field).is_some(), "detail carries {field}: {body}");
    }

    // A second finish (a late poll, a manual complete) changes nothing.
    speed::finish(&fx.server.pool, id, true, None, OffsetDateTime::now_utc()).await;
    let again = history::timing(&fx.server.pool, id).await.unwrap().unwrap();
    assert_eq!(again.finished_at, timing.finished_at);
    fx.cleanup().await;
}

#[tokio::test]
async fn a_finished_download_keeps_at_most_120_evenly_spaced_samples() {
    let server = TestServer::start().await;
    let pool = &server.pool;
    let id = insert(
        pool,
        Dl {
            status: "downloading",
            imported: false,
            ..Dl::default()
        },
    )
    .await;
    let start = OffsetDateTime::now_utc() - Duration::hours(2);
    for i in 0..300i64 {
        history::insert_sample(
            pool,
            id,
            Sample {
                at: start + Duration::seconds(i * 15),
                bytes_done: i * 1000,
                rate_bps: i,
            },
        )
        .await
        .unwrap();
    }
    speed::finish(pool, id, false, None, OffsetDateTime::now_utc()).await;
    let kept = history::samples(pool, id).await.unwrap();
    assert!(kept.len() <= 120 && kept.len() >= 100, "{}", kept.len());
    assert_eq!(kept.first().unwrap().rate_bps, 0, "the first sample stays");
    assert_eq!(kept.last().unwrap().rate_bps, 299, "the last sample stays");
    server.cleanup().await;
}

#[tokio::test]
async fn the_list_describes_rows_links_upgrades_and_folds_repeats() {
    let server = TestServer::start().await;
    let pool = &server.pool;
    let client = server.admin_client();

    let simpsons = want(pool, "The Simpsons").await;
    let old = insert(
        pool,
        Dl {
            name: "The.Simpsons.S38E11.720p.HDTV.x264-GRP",
            media_kind: Some("tv"),
            created_ago_min: 200,
            ..Dl::default()
        },
    )
    .await;
    link(pool, simpsons, old, json!({})).await;
    let new = insert(
        pool,
        Dl {
            name: "The.Simpsons.S38E11.1080p.WEB.h264-GRP",
            media_kind: Some("tv"),
            created_ago_min: 80,
            imported: false,
            ..Dl::default()
        },
    )
    .await;
    link(
        pool,
        simpsons,
        new,
        json!({ "replaces_download_id": old.to_string() }),
    )
    .await;
    client
        .post(&format!("/api/v1/downloads/{new}/imported"))
        .await
        .assert_success();
    let replaced: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM download_events WHERE event_type = 'upgrade_replaced' AND download_id = ANY($1)",
    )
    .bind(vec![old, new])
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(replaced, 2, "both copies say which replaced which");

    let spidey = want(pool, "Spidey and His Amazing Friends").await;
    let mut copies = Vec::new();
    for ago in [40, 34, 28] {
        let id = insert(
            pool,
            Dl {
                name: "Spidey.and.His.Amazing.Friends.S05E21.1080p.WEB-DL-GRP",
                media_kind: Some("tv"),
                created_ago_min: ago,
                ..Dl::default()
            },
        )
        .await;
        link(pool, spidey, id, json!({})).await;
        copies.push(id);
    }
    let failed = insert(
        pool,
        Dl {
            name: "Dune.Part.Three.2026.720p.WEB-GRP",
            status: "failed",
            imported: false,
            error: Some("Import rejected by Kobbler"),
            created_ago_min: 10,
            ..Dl::default()
        },
    )
    .await;
    let active = insert(
        pool,
        Dl {
            name: "Avengers.Doomsday.2026.2160p.WEB-DL-GRP",
            status: "downloading",
            imported: false,
            created_ago_min: 5,
            ..Dl::default()
        },
    )
    .await;

    let resp = client.get("/api/v1/downloads?limit=50").await;
    resp.assert_ok();
    let body: Value = resp.json();
    let items = &body["items"];

    let up = row(items, new).expect("upgrade row");
    assert_eq!(up["pill"]["label"], "Upgraded", "{up}");
    assert_eq!(up["related"]["upgrade_of"], old.to_string());
    assert_eq!(up["title"], "The Simpsons · S38E11");
    assert!(
        up["note"]["text"]
            .as_str()
            .unwrap()
            .starts_with("Replaced the 720p HDTV copy from 2 hours earlier"),
        "{up}"
    );
    assert!(
        up["meta"].as_str().unwrap().starts_with("Episode · 1080p"),
        "{up}"
    );
    let down = row(items, old).expect("replaced row");
    assert_eq!(down["pill"]["label"], "Replaced");
    assert_eq!(down["related"]["replaced_by"], new.to_string());

    assert!(
        row(items, copies[0]).is_none() && row(items, copies[1]).is_none(),
        "older copies fold away"
    );
    let head = row(items, copies[2]).expect("newest copy");
    assert_eq!(head["pill"]["label"], "Downloaded 3 times");
    assert_eq!(head["related"]["repeats"], 3);

    let turned = row(items, failed).unwrap();
    assert_eq!(turned["title"], "Dune Part Three (2026)");
    assert_eq!(turned["pill"]["tone"], "err");
    assert_eq!(turned["kind"], "movie");

    let now: Value = client.get("/api/v1/downloads?view=now").await.json();
    let ids: Vec<&str> = now["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [active.to_string()]);
    let problems: Value = client.get("/api/v1/downloads?view=problems").await.json();
    assert_eq!(problems["items"].as_array().unwrap().len(), 1);
    assert_eq!(problems["items"][0]["id"], failed.to_string());
    let movies: Value = client.get("/api/v1/downloads?kind=movie").await.json();
    assert_eq!(movies["items"].as_array().unwrap().len(), 2);
    let tv_or_other: Value = client
        .get("/api/v1/downloads?kind=tv,other&view=finished")
        .await
        .json();
    assert!(
        tv_or_other["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["kind"] == "tv")
    );
    client
        .get("/api/v1/downloads?view=sideways")
        .await
        .assert_status(reqwest::StatusCode::BAD_REQUEST);
    client
        .get("/api/v1/downloads?kind=boats")
        .await
        .assert_status(reqwest::StatusCode::BAD_REQUEST);
    server.cleanup().await;
}

fn flac(i: usize) -> ScannedFile {
    serde_json::from_value(json!({
        "absolute_path": format!("/dl/ost/{i:02}.flac"),
        "relative_path": format!("{i:02}.flac"),
        "size": 38_000_000, "extension": "flac"
    }))
    .unwrap()
}

#[tokio::test]
async fn a_failed_download_tells_what_went_wrong_what_we_did_and_what_you_can_do() {
    let server = TestServer::start().await;
    let pool = &server.pool;
    let dune = want(pool, "Dune: Part Three").await;
    let ost = insert(pool, Dl {
        name: "Hans.Zimmer-Dune.Part.Three.Original.Motion.Picture.Soundtrack-24BIT-WEB-FLAC-2026",
        status: "failed",
        imported: false,
        error: Some("Import rejected by Kobbler"),
        created_ago_min: 600,
        ..Dl::default()
    })
    .await;
    link(pool, dune, ost, json!({})).await;
    events::picked(
        pool,
        ost,
        &events::Picked {
            release: "Hans Zimmer Dune OST",
            indexer: Some("NZBgeek"),
            match_score: Some(0.9),
            quality_score: Some(0.32),
            by: "want",
            session_id: None,
            rank: Some(1),
            of: Some(3),
        },
    )
    .await;
    event(pool, ost, "client_add_success", json!({}), 599).await;
    event(
        pool,
        ost,
        "status_changed",
        json!({ "old_status": "downloading", "new_status": "completed" }),
        598,
    )
    .await;
    let files: Vec<ScannedFile> = (1..=18).map(flac).collect();
    events::files_checked(pool, ost, &files).await;
    event(pool, ost, "callback_sent", json!({ "attempt": 1 }), 0).await;
    event(
        pool,
        ost,
        "import_failed",
        json!({ "error": "400 Bad Request" }),
        0,
    )
    .await;
    event(
        pool,
        ost,
        "research_triggered",
        json!({ "watch_pattern_id": dune }),
        0,
    )
    .await;
    let film = insert(
        pool,
        Dl {
            name: "Dune.Part.Three.2026.720p.WEB-GRP",
            created_ago_min: 0,
            ..Dl::default()
        },
    )
    .await;
    link(pool, dune, film, json!({})).await;
    // The film's insert time is now; the OST's later events must not predate it.
    sqlx::query("UPDATE downloads SET created_at = NOW() + INTERVAL '1 minute' WHERE id = $1")
        .bind(film)
        .execute(pool)
        .await
        .unwrap();

    let client = server.admin_client();
    let resp = client.get(&format!("/api/v1/downloads/{ost}/story")).await;
    resp.assert_ok();
    let story: Value = resp.json();
    let kinds: Vec<&str> = story["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds[0], "asked");
    for k in ["picked", "downloaded", "checked", "turned_down", "retried"] {
        assert!(kinds.contains(&k), "{k} in {kinds:?}");
    }
    let step = |k: &str| {
        story["steps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["kind"] == k)
            .unwrap()
            .clone()
    };
    assert_eq!(step("asked")["title"], "Kobbler asked for Dune: Part Three");
    assert_eq!(step("picked")["title"], "Picked the best release out of 3");
    assert!(
        step("picked")["chips"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["label"] == "Score 61 of 100"),
        "{}",
        step("picked")
    );
    assert!(
        step("checked")["body"]
            .as_str()
            .unwrap()
            .starts_with("Eighteen audio files")
            || step("checked")["body"]
                .as_str()
                .unwrap()
                .starts_with("18 audio files"),
        "{}",
        step("checked")
    );
    assert_eq!(
        step("turned_down")["body"],
        "Kobbler answered \"400 Bad Request\"."
    );
    assert_eq!(
        step("retried")["links"][0]["href"],
        format!("/downloads/{film}")
    );

    let problem = &story["problem"];
    assert!(
        problem["what"].as_str().unwrap().contains("soundtrack"),
        "{problem}"
    );
    assert!(
        problem["did"]
            .as_str()
            .unwrap()
            .starts_with("Blocked this release for Dune: Part Three")
    );
    assert!(
        problem["actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["action"] == "skip_soundtracks")
    );
    assert_eq!(
        story["files"].as_array().unwrap().len(),
        0,
        "files_json was never stored here"
    );
    assert_eq!(story["same_title"][0]["id"], film.to_string());
    assert!(
        story["release"]["name"]
            .as_str()
            .unwrap()
            .starts_with("Hans.Zimmer")
    );

    client
        .get(&format!("/api/v1/downloads/{}/story", Uuid::now_v7()))
        .await
        .assert_status(reqwest::StatusCode::NOT_FOUND);
    crate::common::TestClient::new(&server.api_url)
        .get(&format!("/api/v1/downloads/{ost}/story"))
        .await
        .assert_status(reqwest::StatusCode::UNAUTHORIZED);
    server.cleanup().await;
}

#[tokio::test]
async fn a_good_download_reads_as_handed_to_kobbler() {
    let server = TestServer::start().await;
    let pool = &server.pool;
    let id = insert(pool, Dl::default()).await;
    sqlx::query("UPDATE downloads SET started_at = created_at + INTERVAL '10 seconds', finished_at = created_at + INTERVAL '96 seconds', avg_rate_bps = 78000000, peak_rate_bps = 112000000, bytes_total = 6700000000 WHERE id = $1")
        .bind(id).execute(pool).await.unwrap();
    event(pool, id, "callback_sent", json!({}), 58).await;
    event(pool, id, "import_confirmed", json!({}), 57).await;
    event(pool, id, "removed", json!({}), 56).await;
    let story: Value = server
        .admin_client()
        .get(&format!("/api/v1/downloads/{id}/story"))
        .await
        .json();
    let steps = story["steps"].as_array().unwrap();
    let dl = steps.iter().find(|s| s["kind"] == "downloaded").unwrap();
    assert_eq!(dl["title"], "Downloaded in 1 minute 26 seconds");
    assert!(
        dl["body"].as_str().unwrap().contains("6.7 GB at 78 MB/s"),
        "{dl}"
    );
    let handed = steps.iter().find(|s| s["kind"] == "imported").unwrap();
    assert_eq!(handed["title"], "Handed it to Kobbler");
    assert!(
        handed["body"]
            .as_str()
            .unwrap()
            .contains("added it to your library")
    );
    assert!(steps.iter().any(|s| s["kind"] == "tidied"));
    assert!(story.get("problem").is_none());
    let fields = story["release"]["fields"].as_array().unwrap();
    assert!(
        fields.iter().any(|f| f[0] == "Picture" && f[1] == "1080p"),
        "{fields:?}"
    );
    assert!(
        fields
            .iter()
            .any(|f| f[0] == "Found on" && f[1] == "NZBgeek"),
        "{fields:?}"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn home_says_what_is_happening_and_stays_live() {
    let server = TestServer::start().await;
    let pool = &server.pool;
    let done = insert(
        pool,
        Dl {
            created_ago_min: 30,
            ..Dl::default()
        },
    )
    .await;
    sqlx::query("UPDATE downloads SET started_at = NOW() - INTERVAL '20 minutes', finished_at = NOW() - INTERVAL '18 minutes', avg_rate_bps = 50000000, bytes_total = 6700000000 WHERE id = $1")
        .bind(done).execute(pool).await.unwrap();
    insert(
        pool,
        Dl {
            name: "Stick.S02E09.1080p.ATVP.WEB-DL-GRP",
            status: "queued",
            media_kind: Some("tv"),
            imported: false,
            created_ago_min: 2,
            ..Dl::default()
        },
    )
    .await;
    kobload_api::repositories::downloads::throughput::add(
        pool,
        OffsetDateTime::now_utc(),
        60_000_000,
        30,
        3_000_000,
    )
    .await
    .unwrap();

    let client = server.admin_client();
    let resp = client.get("/api/v1/overview").await;
    resp.assert_ok();
    let o: Value = resp.json();
    assert_eq!(
        o["headline"], "All good. Nothing downloading right now.",
        "{o}"
    );
    assert_eq!(o["queued"].as_array().unwrap().len(), 1);
    assert_eq!(o["queued"][0]["pill"]["label"], "Next in line");
    assert_eq!(o["days"].as_array().unwrap().len(), 14);
    let today = o["days"].as_array().unwrap().last().unwrap();
    assert_eq!(today["bytes"], 60_000_000);
    assert_eq!(today["finished"], 1);
    assert_eq!(o["speed"]["range"], "today");
    assert_eq!(o["speed"]["avg_bps"], 2_000_000);
    assert_eq!(o["speed"]["peak_bps"], 3_000_000);
    assert_eq!(o["speed"]["curve"].as_array().unwrap().len(), 48);
    let areas: Vec<&str> = o["connections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["area"].as_str().unwrap())
        .collect();
    assert_eq!(areas, ["usenet", "sources", "debrid", "kobbler"]);
    assert_eq!(o["recent"][0]["text"], "Clayface (2026) is in Kobbler.");
    assert_eq!(o["recent"][0]["href"], format!("/downloads/{done}"));
    assert_eq!(o["needs_look"]["total"], 0);

    let week: Value = client.get("/api/v1/overview?range=7d").await.json();
    assert_eq!(week["speed"]["range"], "7d");
    crate::common::TestClient::new(&server.api_url)
        .get("/api/v1/overview")
        .await
        .assert_status(reqwest::StatusCode::UNAUTHORIZED);

    let mut sse = reqwest::Client::new()
        .get(format!(
            "{}/api/v1/overview/stream?token={}",
            server.api_url, server.admin_token
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(sse.status(), 200);
    let mut seen = String::new();
    while !seen.contains("\n\n") {
        let chunk = tokio::time::timeout(std::time::Duration::from_secs(10), sse.chunk())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        seen.push_str(&String::from_utf8_lossy(&chunk));
    }
    assert!(seen.contains("\"type\":\"overview\""), "{seen}");
    assert!(seen.contains("All good"), "{seen}");
    let unauthorized = reqwest::Client::new()
        .get(format!("{}/api/v1/overview/stream", server.api_url))
        .send()
        .await
        .unwrap();
    assert_eq!(unauthorized.status(), 401);
    server.cleanup().await;
}
