//! Torrents from our own engine: which are offered, in what order, and how one plays.

use std::sync::Arc;
use std::time::Duration;

use kobload_api::debrid::DefaultDebridProviderResolver;
use kobload_api::repositories::hash_index::{self, HashIndexEntry};
use nats_jobs::types::{StreamAvailability, StreamOption};
use serde_json::{Value, json};
use torrent_proto::Purpose;
use uuid::Uuid;

use crate::common::stream_fixtures::{create_provider, hash};
use crate::common::torrents::{MockTorrents, STREAM_SECRET};
use crate::common::tv_watch::{TvWatch, episode_want};

struct Rig {
    tv: TvWatch,
    engine: Arc<MockTorrents>,
    provider: Uuid,
}

impl Rig {
    async fn start() -> Self {
        let engine = MockTorrents::start().await;
        let resolver = DefaultDebridProviderResolver::with_torrents(engine.engine());
        let tv = TvWatch::start_with_debrid(Arc::new(resolver)).await;
        let provider = create_provider(&tv.server.pool, "torrent").await.id;
        Self {
            tv,
            engine,
            provider,
        }
    }

    async fn index(&self, source: &str, title: &str, c: char) -> String {
        let entry = HashIndexEntry {
            info_hash: hash(c),
            imdb_id: None,
            tmdb_id: None,
            original_title: title.to_string(),
            parsed_title: None,
            year: None,
            quality: None,
            size: Some(2_000_000_000),
            magnet_url: None,
            source: source.to_string(),
            seeders: None,
            season: None,
            episodes: None,
        };
        hash_index::upsert_batch(&self.tv.server.pool, &[entry])
            .await
            .unwrap();
        hash(c)
    }

    async fn options(&self, show: &str) -> Vec<StreamOption> {
        self.tv
            .stream_options(&episode_want(show, "1", "5", None))
            .await
    }

    async fn resolve(&self, body: Value) -> (reqwest::StatusCode, Value) {
        let mut body = body;
        body["debrid_provider_id"] = json!(self.provider);
        let admin = self.tv.server.admin_client();
        let resp = admin.post_json("/api/v1/stream/resolve", &body).await;
        let value = serde_json::from_str(&resp.text()).unwrap_or(Value::String(resp.text()));
        (resp.status, value)
    }
}

fn keys(options: &[StreamOption]) -> Vec<&str> {
    options
        .iter()
        .map(|o| o.release_key.as_deref().unwrap())
        .collect()
}

#[tokio::test]
async fn only_torrents_known_to_be_public_are_offered_best_seeded_first() {
    let rig = Rig::start().await;
    let index = |source, tag: &'static str, c| {
        let rig = &rig;
        async move {
            let title = format!("Swarm Show S01E05 1080p WEB-DL x264-{tag}");
            rig.index(source, &title, c).await
        }
    };
    let poor = index("eztv", "POOR", 'a').await;
    let good = index("torrentio", "GOOD", 'b').await;
    let gone = index("dht", "GONE", 'c').await;
    let private = index("live_search", "PRIV", 'd').await;
    let feed = index("rss", "FEED", 'e').await;
    for (hash, seeders) in [
        (&poor, 1),
        (&good, 80),
        (&gone, 0),
        (&private, 500),
        (&feed, 500),
    ] {
        rig.engine.share(hash, seeders, &["Swarm.Show.S01E05.mkv"]);
    }

    let options = rig.options("Swarm Show").await;

    assert_eq!(keys(&options), [&good, &poor], "{options:#?}");
    assert!(options.iter().all(|o| o.debrid_provider == "torrent"));
    assert_eq!(options[0].availability, Some(StreamAvailability::Likely));
    assert_eq!(options[1].availability, Some(StreamAvailability::Uncached));
    let seeders: Vec<_> = options.iter().map(|o| o.seeders).collect();
    assert_eq!(seeders, [Some(80), Some(1)]);

    tokio::time::sleep(Duration::from_millis(500)).await;
    let added = rig.engine.added.lock().unwrap().clone();
    assert!(!added.is_empty(), "the best is opened ahead of a play");
    assert!(
        added
            .iter()
            .all(|a| a.info_hash != private && a.info_hash != feed),
        "a private torrent must never reach the engine"
    );
    assert!(added.iter().all(|a| a.category.is_none()));
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn a_torrent_that_delivered_ahead_of_a_play_is_ready_next_time() {
    let rig = Rig::start().await;
    let quick = rig
        .index("torrentio", "Ahead Show S01E05 1080p WEB-DL x264-A", 'a')
        .await;
    let stalls = rig
        .index("torrentio", "Ahead Show S01E05 1080p WEB-DL x264-B", 'b')
        .await;
    for hash in [&quick, &stalls] {
        rig.engine.share(hash, 50, &["Ahead.Show.S01E05.mkv"]);
    }
    rig.engine.stalled.lock().unwrap().push(stalls.clone());
    rig.options("Ahead Show").await;
    tokio::time::sleep(Duration::from_millis(800)).await;

    let options = rig.options("Ahead Show").await;

    let availability = |hash: &str| {
        let option = options
            .iter()
            .find(|o| o.release_key.as_deref() == Some(hash));
        option.unwrap().availability.unwrap()
    };
    assert_eq!(options[0].release_key.as_ref(), Some(&quick));
    assert_eq!(availability(&quick), StreamAvailability::Ready);
    assert_eq!(availability(&stalls), StreamAvailability::Likely);
    let streamed = rig.engine.streamed.lock().unwrap().clone();
    assert!(
        streamed.iter().all(|c| c.purpose == Purpose::Warm),
        "looking must not make the engine download the whole torrent"
    );
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn a_debrid_account_keeps_its_place_ahead_of_the_swarm() {
    let rig = Rig::start().await;
    let account = create_provider(&rig.tv.server.pool, "premiumize").await.id;
    let cached = rig
        .index("torrentio", "Account Show S01E05 1080p WEB-DL x264-A", 'a')
        .await;
    let seeded = rig
        .index("torrentio", "Account Show S01E05 1080p WEB-DL x264-B", 'b')
        .await;
    for hash in [&cached, &seeded] {
        rig.engine.share(hash, 90, &["Account.Show.S01E05.mkv"]);
    }
    kobload_api::services::stream::warm_cache::record_availability(
        &rig.tv.server.pool,
        &cached,
        account,
        None,
    )
    .await;

    let options = rig.options("Account Show").await;

    let listed: Vec<(&str, &str)> = options
        .iter()
        .map(|o| {
            (
                o.release_key.as_deref().unwrap(),
                o.debrid_provider.as_str(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            (cached.as_str(), "premiumize"),
            (seeded.as_str(), "torrent"),
            (seeded.as_str(), "premiumize"),
        ]
    );
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn a_pack_plays_the_wanted_episode_through_a_signed_url() {
    let rig = Rig::start().await;
    let pack = hash('a');
    let files = ["Pack.S01E04.mkv", "Pack.S01E05.mkv", "Pack.S01E05.srt"];
    rig.engine.share(&pack, 30, &files);

    let (status, body) = rig
        .resolve(json!({
            "release_key": pack.to_uppercase(),
            "magnet_url": format!("magnet:?xt=urn:btih:{pack}&dn=Pack"),
            "release_title": "Pack S01 1080p",
            "episode": { "season": 1, "episode": 5 },
        }))
        .await;

    assert_eq!(status, 200, "{body}");
    assert_eq!(body["filename"], "Pack.S01E05.mkv");
    assert_eq!(body["file_id"], 1);
    let url = body["stream_url"].as_str().unwrap();
    let token = url.rsplit('/').next().unwrap();
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let claims = torrent_proto::verify(STREAM_SECRET.as_bytes(), token, now).unwrap();
    assert_eq!(
        (claims.release_key.as_str(), claims.output),
        (pack.as_str(), 1)
    );
    assert_eq!(claims.purpose, Purpose::Play);
    assert_eq!(*rig.engine.warmed.lock().unwrap(), [(pack.clone(), 1)]);

    let plays: Value = rig
        .tv
        .server
        .admin_client()
        .get("/api/v1/streams?source=torrent")
        .await
        .json();
    assert!(plays.to_string().contains("torrent"), "{plays}");
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn a_torrent_nobody_shares_fails_and_sinks() {
    let rig = Rig::start().await;
    let dead = rig
        .index("torrentio", "Dead Show S01E05 1080p WEB-DL x264-A", 'a')
        .await;
    let (status, body) = rig.resolve(json!({ "release_key": dead })).await;
    assert!(!status.is_success());
    assert!(body.to_string().contains("nobody is sharing"), "{body}");
    let options = rig.options("Dead Show").await;
    assert_eq!(options[0].availability, Some(StreamAvailability::Uncached));
    rig.tv.server.cleanup().await;
}
