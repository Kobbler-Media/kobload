//! Private torrents played on Transmission: who is offered, what a play starts, and reading a
//! file that is still arriving.

use std::sync::Arc;

use kobload_api::debrid::DefaultDebridProviderResolver;
use kobload_api::download_clients::DefaultDownloadClientResolver;
use kobload_api::repositories::clients as clients_repo;
use kobload_api::repositories::hash_index;
use kobload_api::startup::ensure_torrent_client;
use kobload_api::vpn::VpnSettings;
use kobload_api::watch::Release;
use nats_jobs::types::{StreamAvailability, StreamOption};
use reqwest::StatusCode;
use reqwest::header::{CONTENT_RANGE, RANGE};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::common::local_only_http_client;
use crate::common::stream_fixtures::{create_provider, hash};
use crate::common::torrents::{MockTorrents, torrent_link};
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

impl Rig {
    async fn status(&self, body: &Value) -> Value {
        let path = format!(
            "/api/v1/stream/resolve/status?provider_id={}&torrent_id={}",
            self.provider,
            body["torrent_id"].as_str().unwrap()
        );
        let resp = self.tv.server.admin_client().get(&path).await;
        assert_eq!(resp.status, 200, "{}", resp.text());
        resp.json()
    }

    async fn buffering(&self) -> (String, Value) {
        self.list(vec![self.private_episode()]);
        let key = self.options().await[0].release_key.clone().unwrap();
        let (status, body) = self.resolve(&key, "user").await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["cached"], false, "{body}");
        assert_eq!(body["stream_url"], "");
        (key, body)
    }
}

#[tokio::test]
async fn a_slow_start_is_waited_for_and_then_plays() {
    let rig = Rig::start("torrentday", "transmission_for_private").await;
    let start = rig.transmission.pieces_of(1, 0..=0);
    rig.transmission.hold(start.clone());
    let (key, body) = rig.buffering().await;

    let waiting = rig.status(&body).await;
    assert_eq!(waiting["status"], "downloading", "{waiting}");
    assert!(waiting["progress"].as_f64().unwrap() > 0.0, "{waiting}");
    assert_eq!(waiting["speed"], 1_500_000);
    let message = waiting["message"].as_str().unwrap();
    assert!(message.contains("start of the video"), "{message}");
    let asked = rig.transmission.calls_to("torrent-set");
    assert_eq!(
        asked.last().unwrap()["sequential_download_from_piece"],
        *start.start()
    );
    let option = &rig.options().await[0];
    assert_eq!(option.seeders, Some(12), "as the site just said");
    assert!(!option.cached, "it cannot play yet");
    assert_eq!(option.availability, Some(StreamAvailability::Uncached));

    rig.transmission.release();
    rig.status(&body).await;
    assert_eq!(rig.status(&body).await["status"], "ready");
    let (status, body) = rig.resolve(&key, "user").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["cached"], true);
    assert_eq!(rig.transmission.calls_to("torrent-add").len(), 1);
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn a_wait_ends_when_nothing_comes_or_the_disk_fails() {
    let rig = Rig::start("torrentday", "transmission_for_private").await;
    rig.transmission.hold(rig.transmission.pieces_of(1, 0..=0));
    let (key, body) = rig.buffering().await;

    rig.transmission.go_idle(10);
    rig.transmission.fail(2, "Unregistered torrent");
    let stalled = rig.status(&body).await;
    assert_eq!(stalled["status"], "error", "{stalled}");
    let message = stalled["message"].as_str().unwrap();
    assert!(message.contains("Unregistered torrent"), "{message}");

    rig.transmission.go_idle(0);
    rig.transmission.fail(3, "No space left on device");
    let full = rig.status(&body).await;
    assert_eq!(full["status"], "error");
    assert!(full["message"].to_string().contains("No space left"));
    let (status, body) = rig.resolve(&key, "user").await;
    assert_eq!(status, 500);
    assert!(body.to_string().contains("No space left"), "{body}");
    assert_eq!(rig.transmission.calls_to("torrent-add").len(), 1);
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn a_gap_answers_in_time_for_the_player_to_ask_again() {
    let rig = Rig::start("torrentday", "transmission_for_private").await;
    rig.transmission
        .hold(rig.transmission.pieces_of(1, 2_500_000..=2_600_000));
    let url = rig.playing().await;
    let http = reqwest::Client::new();
    let read = || {
        http.get(&url)
            .header(RANGE, "bytes=2550000-2560000")
            .timeout(std::time::Duration::from_secs(10))
            .send()
    };

    let resp = read().await.expect("an answer before Kobbler gives up");
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(resp.json::<Value>().await.unwrap()["error"], "timeout");

    rig.transmission.release();
    let resp = read().await.unwrap();
    assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        resp.bytes().await.unwrap(),
        rig.transmission.bytes(1)[2_550_000..=2_560_000]
    );
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn a_mount_that_lags_behind_transmission_is_waited_for() {
    let rig = Rig::start("torrentday", "transmission_for_private").await;
    rig.transmission
        .lag_mount(std::time::Duration::from_millis(700));
    let url = rig.playing().await;
    let whole = reqwest::get(&url).await.unwrap();
    assert_eq!(whole.status(), StatusCode::OK);
    assert_eq!(whole.bytes().await.unwrap(), rig.transmission.bytes(1));
    rig.tv.server.cleanup().await;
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
    assert_eq!(
        option.availability,
        Some(StreamAvailability::Uncached),
        "an automatic pick would start one after another"
    );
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
        ("torznab", "transmission_for_private", 1),
        ("torznab", "transmission", 1),
        ("private torznab", "transmission_for_private", 1),
        ("private torznab", "engine", 0),
    ] {
        let private = handler_type.strip_prefix("private ");
        let rig = Rig::start(private.unwrap_or(handler_type), stream_with).await;
        sqlx::query("UPDATE indexer_sources SET tracker_access = $2 WHERE id = $1")
            .bind(rig.tv.source.id)
            .bind(private.map(|_| "private"))
            .execute(&rig.tv.server.pool)
            .await
            .unwrap();
        rig.list(vec![rig.private_episode()]);
        let options = rig.options().await;
        assert_eq!(options.len(), offered, "{handler_type} {stream_with}");
        rig.tv.server.cleanup().await;
    }
}

#[tokio::test]
async fn an_indexed_torrent_nothing_can_play_does_not_keep_the_sites_from_being_asked() {
    let rig = Rig::start("torrentday", "transmission_for_private").await;
    let entry = hash_index::HashIndexEntry {
        info_hash: hash('e'),
        imdb_id: None,
        tmdb_id: None,
        original_title: format!("{} S01E05 1080p WEB-DL x264-FEED", rig.show),
        parsed_title: None,
        year: None,
        quality: None,
        size: Some(2_000_000_000),
        magnet_url: None,
        source: "rss".to_string(),
        seeders: None,
        season: None,
        episodes: None,
    };
    hash_index::upsert_batch(&rig.tv.server.pool, &[entry])
        .await
        .unwrap();
    rig.list(vec![rig.private_episode()]);

    let options = rig.options().await;

    assert_eq!(options.len(), 1, "{options:#?}");
    assert_eq!(options[0].seeders, Some(12));
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn streaming_only_sites_play_from_our_engine() {
    for mode in ["both", "always"] {
        let rig = Rig::start("torznab", "transmission_for_private").await;
        sqlx::query("UPDATE indexer_sources SET debrid_mode = $2 WHERE id = $1")
            .bind(rig.tv.source.id)
            .bind(mode)
            .execute(&rig.tv.server.pool)
            .await
            .unwrap();
        let mut release = rig.private_episode();
        release.info_hash = Some(hash('d'));
        rig.engine.share(&hash('d'), 500, &["Show.S01E05.mkv"]);
        rig.list(vec![release]);
        let keys: Vec<_> = rig
            .options()
            .await
            .into_iter()
            .map(|o| o.release_key)
            .collect();
        assert_eq!(keys, [Some(hash('d'))], "{mode}");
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
    let title = hash_index::get_original_title(&rig.tv.server.pool, &hash('d')).await;
    assert_eq!(title.unwrap(), None, "the index would offer it to anyone");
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

impl Rig {
    /// A site whose torrents go to `app`.
    async fn picked(handler_type: &str, stream_with: &str, app: &str) -> Self {
        let rig = Self::start(handler_type, stream_with).await;
        let pool = &rig.tv.server.pool;
        ensure_torrent_client(pool).await.unwrap();
        VpnSettings {
            wireguard: Some("[Interface]".to_string()),
            ..VpnSettings::default()
        }
        .save(pool)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE indexer_sources SET download_client_id =
                 (SELECT id FROM download_clients WHERE client_type = $2) WHERE id = $1",
        )
        .bind(rig.tv.source.id)
        .bind(app)
        .execute(pool)
        .await
        .unwrap();
        rig.engine.share(HASH, 9, &["Private.Show.S01E05.mkv"]);
        rig
    }

    async fn linked_episode(&self) -> Release {
        let mut release = self.private_episode();
        release.magnet_url = None;
        release.download_url = Some(torrent_link(HASH).await);
        release
    }
}

#[tokio::test]
async fn a_sites_own_choice_of_app_decides_what_plays_it() {
    for (handler_type, stream_with, app, on_engine) in [
        ("torrentday", "transmission_for_private", "torrent", true),
        ("torrentday", "transmission", "torrent", true),
        ("torrentday", "engine", "torrent", true),
        ("torrentday", "engine", "transmission", false),
        ("torznab", "transmission_for_private", "transmission", false),
        ("torznab", "transmission", "torrent", true),
    ] {
        let case = format!("{handler_type} {stream_with} {app}");
        let rig = Rig::picked(handler_type, stream_with, app).await;
        let mut release = rig.linked_episode().await;
        release.info_hash = (handler_type == "torznab").then(|| HASH.to_string());
        rig.list(vec![release]);
        let options = rig.options().await;
        assert_eq!(options.len(), 1, "{case}: {options:#?}");
        let key = options[0].release_key.as_ref().unwrap();
        let (status, body) = rig.resolve(key, "user").await;
        assert_eq!(status, 200, "{case}: {body}");
        let url = body["stream_url"].as_str().unwrap();
        assert_eq!(url.starts_with(&rig.engine.url), on_engine, "{case}: {url}");
        let given = rig.transmission.calls_to("torrent-add").len();
        assert_eq!(given, usize::from(!on_engine), "{case}");
        rig.tv.server.cleanup().await;
    }
}

#[tokio::test]
async fn a_private_play_on_our_engine_is_one_download_with_its_seeding_rules() {
    let rig = Rig::picked("torrentday", "transmission_for_private", "torrent").await;
    rig.list(vec![rig.linked_episode().await]);
    let option = rig.options().await.remove(0);
    assert_eq!(option.availability, Some(StreamAvailability::Uncached));
    let key = option.release_key.unwrap();

    let (status, body) = rig.resolve(&key, "warm").await;
    assert!(!status.is_success());
    assert!(body.to_string().contains("once someone plays it"), "{body}");
    assert!(rig.engine.added.lock().unwrap().is_empty());

    for priority in ["user", "user", "warm"] {
        let (status, body) = rig.resolve(&key, priority).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["release_key"], key.as_str());
        assert_eq!(body["filename"], "Private.Show.S01E05.mkv");
    }
    let added = rig.engine.added.lock().unwrap().clone();
    assert_eq!(added.len(), 1);
    assert!(added[0].private);
    assert_eq!(added[0].seed.unwrap().ratio, Some(1.5));
    assert_eq!(*rig.engine.watched.lock().unwrap(), [HASH]);
    let options = rig.options().await;
    assert_eq!(options[0].availability, Some(StreamAvailability::Ready));
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn a_site_that_skips_the_vpn_plays_without_one() {
    for (skip, offered) in [(true, 1), (false, 0)] {
        let rig = Rig::picked("torrentday", "engine", "torrent").await;
        let pool = &rig.tv.server.pool;
        VpnSettings::default().save(pool).await.unwrap();
        sqlx::query("UPDATE indexer_sources SET skip_vpn = $1")
            .bind(skip)
            .execute(pool)
            .await
            .unwrap();
        rig.list(vec![rig.linked_episode().await]);
        let options = rig.options().await;
        assert_eq!(options.len(), offered, "{options:#?}");
        for option in options {
            let (status, body) = rig.resolve(&option.release_key.unwrap(), "user").await;
            assert_eq!(status, 200, "{body}");
            assert!(rig.engine.added.lock().unwrap()[0].direct);
        }
        rig.tv.server.cleanup().await;
    }
}

#[tokio::test]
async fn a_play_says_why_the_tracker_turned_our_engine_away() {
    let rig = Rig::picked("torrentday", "transmission_for_private", "torrent").await;
    rig.list(vec![rig.linked_episode().await]);
    let key = rig.options().await.remove(0).release_key.unwrap();
    rig.resolve(&key, "user").await;
    {
        let mut jobs = rig.engine.jobs.lock().unwrap();
        let job = jobs.get_mut(HASH).unwrap();
        job.peers = 0;
        job.tracker_error = Some("the tracker refused: unknown client".to_string());
    }
    let (status, body) = rig.resolve(&key, "user").await;
    assert!(!status.is_success());
    assert!(body.to_string().contains("unknown client"), "{body}");
    let options = rig.options().await;
    assert_eq!(options[0].availability, Some(StreamAvailability::Uncached));
    rig.tv.server.cleanup().await;
}
