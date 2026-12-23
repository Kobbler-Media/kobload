//! Private torrents played on Transmission: who is offered, what a play starts, and reading a
//! file that is still arriving.

use std::sync::Arc;

use kobload_api::debrid::DefaultDebridProviderResolver;
use kobload_api::download_clients::DefaultDownloadClientResolver;
use kobload_api::repositories::clients as clients_repo;
use kobload_api::watch::Release;
use nats_jobs::types::{StreamAvailability, StreamOption};
use reqwest::StatusCode;
use reqwest::header::{CONTENT_RANGE, RANGE};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::common::local_only_http_client;
use crate::common::stream_fixtures::{create_provider, hash};
use crate::common::torrents::MockTorrents;
use crate::common::transmission::{HASH, MockTransmission};
use crate::common::tv_watch::{TvWatch, episode_want, torrent_release};

const EPISODES: [(&str, usize); 2] = [
    ("Private.Show.S01/Private.Show.S01E04.mkv", 700_000),
    ("Private.Show.S01/Private.Show.S01E05.mkv", 3_000_000),
];

struct Rig {
    tv: TvWatch,
    transmission: Arc<MockTransmission>,
    engine: Arc<MockTorrents>,
    provider: Uuid,
    /// Its own, as live searches are cached by title across the whole process.
    show: String,
}

impl Rig {
    async fn start(handler_type: &str, stream_with: &str) -> Self {
        let engine = MockTorrents::start().await;
        let debrid = Arc::new(DefaultDebridProviderResolver::with_torrents(
            engine.engine(),
        ));
        let pool = sqlx::PgPool::connect_lazy("postgres://dummy").unwrap();
        let clients =
            DefaultDownloadClientResolver::new(pool, local_only_http_client(), debrid.clone());
        let tv = TvWatch::start_with(Arc::new(clients), debrid).await;
        let pool = &tv.server.pool;
        let provider = create_provider(pool, "torrent").await.id;
        let transmission = MockTransmission::start(&EPISODES).await;
        clients_repo::create_client(
            pool,
            clients_repo::DownloadClientInput {
                name: "Transmission".to_string(),
                client_type: "transmission".to_string(),
                protocol: "torrent".to_string(),
                base_url: transmission.url.clone(),
                is_default: true,
                enabled: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        sqlx::query("UPDATE indexer_sources SET handler_type = $2, seed_ratio = 1.5 WHERE id = $1")
            .bind(tv.source.id)
            .bind(handler_type)
            .execute(pool)
            .await
            .unwrap();
        let admin = tv.server.admin_client();
        let resp = admin
            .put_json(
                "/api/v1/admin/torrents/settings",
                &json!({ "stream_with": stream_with }),
            )
            .await;
        assert_eq!(resp.status, 200, "{}", resp.text());
        Self {
            tv,
            transmission,
            engine,
            provider,
            show: Uuid::new_v4()
                .simple()
                .to_string()
                .chars()
                .map(|c| char::from(b'a' + c.to_digit(16).unwrap() as u8))
                .collect(),
        }
    }

    fn list(&self, releases: Vec<Release>) {
        self.tv.indexer.set_search_results(releases);
    }

    fn private_episode(&self) -> Release {
        let mut release = torrent_release(
            "episode",
            &format!("{} S01E05 1080p WEB-DL x264-GRP", self.show),
            'a',
        );
        release.info_hash = None;
        release.magnet_url = Some(format!("magnet:?xt=urn:btih:{HASH}"));
        release.indexer_source_id = Some(self.tv.source.id);
        release.seeders = Some(12);
        release
    }

    async fn options(&self) -> Vec<StreamOption> {
        self.tv
            .stream_options(&episode_want(&self.show, "1", "5", None))
            .await
    }

    async fn resolve(&self, key: &str, priority: &str) -> (StatusCode, Value) {
        let body = json!({
            "debrid_provider_id": self.provider,
            "release_key": key,
            "release_title": "Private Show S01E05 1080p",
            "episode": { "season": 1, "episode": 5 },
            "priority": priority,
        });
        let admin = self.tv.server.admin_client();
        let resp = admin.post_json("/api/v1/stream/resolve", &body).await;
        let value = serde_json::from_str(&resp.text()).unwrap_or(Value::String(resp.text()));
        (resp.status, value)
    }

    async fn playing(&self) -> String {
        self.list(vec![self.private_episode()]);
        let options = self.options().await;
        let key = options[0].release_key.clone().unwrap();
        let (status, body) = self.resolve(&key, "user").await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["filename"], "Private.Show.S01E05.mkv");
        body["stream_url"].as_str().unwrap().to_string()
    }
}

#[tokio::test]
async fn a_private_torrent_is_offered_without_starting_it() {
    let rig = Rig::start("torrentday", "transmission_for_private").await;
    let mut unseeded = rig.private_episode();
    unseeded.guid = "unseeded".to_string();
    unseeded.seeders = Some(0);
    rig.list(vec![rig.private_episode(), unseeded]);

    let options = rig.options().await;

    assert_eq!(options.len(), 1, "{options:#?}");
    let option = &options[0];
    assert_eq!(option.debrid_provider, "torrent");
    assert_eq!(option.magnet_url, None, "it carries the tracker login");
    assert_ne!(option.availability, Some(StreamAvailability::Ready));
    let (status, body) = rig
        .resolve(option.release_key.as_ref().unwrap(), "warm")
        .await;
    assert!(!status.is_success());
    assert!(body.to_string().contains("once someone plays it"), "{body}");
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(rig.transmission.calls_to("torrent-add").is_empty());
    assert!(rig.engine.added.lock().unwrap().is_empty());
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn the_setting_and_the_tracker_decide_what_plays_a_torrent() {
    for (handler_type, stream_with, offered) in [
        ("torrentday", "transmission_for_private", 1),
        ("torrentday", "transmission", 1),
        ("torrentday", "engine", 0),
        ("torznab", "transmission_for_private", 0),
        ("torznab", "transmission", 0),
    ] {
        let rig = Rig::start(handler_type, stream_with).await;
        rig.list(vec![rig.private_episode()]);
        let options = rig.options().await;
        assert_eq!(options.len(), offered, "{handler_type} {stream_with}");
        rig.tv.server.cleanup().await;
    }
}

#[tokio::test]
async fn a_private_torrent_with_a_hash_never_reaches_our_engine() {
    let rig = Rig::start("torrentday", "transmission_for_private").await;
    let mut release = rig.private_episode();
    release.info_hash = Some(hash('d'));
    rig.engine
        .share(&hash('d'), 500, &["Private.Show.S01E05.mkv"]);
    rig.list(vec![release]);
    let options = rig.options().await;
    assert_eq!(options.len(), 1);
    assert_ne!(options[0].release_key, Some(hash('d')));
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(rig.engine.added.lock().unwrap().is_empty());
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn a_play_is_one_download_with_its_seeding_rules() {
    let rig = Rig::start("torrentday", "transmission_for_private").await;
    rig.playing().await;
    let options = rig.options().await;
    assert_eq!(options[0].availability, Some(StreamAvailability::Ready));
    for priority in ["user", "warm"] {
        let (status, body) = rig
            .resolve(options[0].release_key.as_ref().unwrap(), priority)
            .await;
        assert_eq!(status, 200, "{body}");
    }

    assert_eq!(rig.transmission.calls_to("torrent-add").len(), 1);
    let limits = &rig.transmission.calls_to("torrent-set")[0];
    assert_eq!(limits["seedRatioLimit"], 1.5);
    let downloads: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM downloads")
        .fetch_one(&rig.tv.server.pool)
        .await
        .unwrap();
    assert_eq!(downloads, 1);
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn a_seek_moves_the_download_and_reads_what_arrives() {
    let rig = Rig::start("torrentday", "transmission_for_private").await;
    let url = rig.playing().await;
    let held = rig.transmission.pieces_held();
    let http = reqwest::Client::new();
    let bytes = rig.transmission.bytes(1);

    let (from, to) = (2_500_000, 2_699_999);
    let resp = http
        .get(&url)
        .header(RANGE, format!("bytes={from}-{to}"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        resp.headers()[CONTENT_RANGE],
        "bytes 2500000-2699999/3000000"
    );
    assert_eq!(resp.bytes().await.unwrap(), bytes[from..=to]);
    let sought = rig.transmission.calls_to("torrent-set");
    let piece = (700_000 + from) / (64 * 1024);
    assert_eq!(
        sought.last().unwrap()["sequential_download_from_piece"],
        piece
    );
    assert!(
        rig.transmission.pieces_held() < held + 20,
        "it did not wait for the gap"
    );

    let whole = http.get(&url).send().await.unwrap();
    assert_eq!(whole.status(), StatusCode::OK);
    assert_eq!(whole.bytes().await.unwrap(), bytes);

    let forged = format!("{}x", url);
    let refused = http.get(forged).send().await.unwrap();
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    rig.tv.server.cleanup().await;
}
