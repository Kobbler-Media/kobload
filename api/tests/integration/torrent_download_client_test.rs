//! Ordinary downloads on our own torrent engine: which it is given, and how each one ends.

use std::sync::Arc;

use kobload_api::debrid::DefaultDebridProviderResolver;
use kobload_api::download_clients::DefaultDownloadClientResolver;
use kobload_api::jobs::handlers::{SearchGates, backlog_search_pattern};
use kobload_api::repositories::downloads as downloads_repo;
use kobload_api::repositories::{clients as clients_repo, watch as watch_repo};
use kobload_api::services::downloads::{
    DownloadServiceContext, DownloadServiceError, DownloadSubmission, DownloadUrlContext,
    submit_download,
};
use kobload_api::services::import_outcome::{confirm_import, fail_import};
use kobload_api::startup::ensure_torrent_client;
use kobload_api::watch::holds::process_expired_holds;
use serde_json::{Value, json};
use torrent_proto::{SeedGoals, TorrentState};
use uuid::Uuid;

use crate::common::local_only_http_client;
use crate::common::torrents::{MockTorrents, torrent_link};
use crate::common::transmission::{HASH, MockTransmission};
use crate::common::tv_watch::{TvWatch, episode_want, torrent_release, usenet_release};

const PUBLIC: &str = "cardigann";
const PRIVATE: &str = "torrentday";
const UNKNOWN: &str = "newznab";
const TORZNAB: &str = "torznab";
const WIREGUARD: &str = "[Interface]\nPrivateKey = c2VjcmV0LWtleQ==\nAddress = 10.14.0.2/16\n\n[Peer]\nPublicKey = cHVibGlj\nEndpoint = nl-ams.vpn.example:51820\nAllowedIPs = 0.0.0.0/0\n";

struct Rig {
    tv: TvWatch,
    engine: Arc<MockTorrents>,
    transmission: Arc<MockTransmission>,
    engine_client: Uuid,
}

impl Rig {
    async fn start() -> Self {
        let engine = MockTorrents::start().await;
        engine.share(HASH, 9, &["Film.mkv"]);
        let debrid = Arc::new(DefaultDebridProviderResolver::with_torrents(
            engine.engine(),
        ));
        let pool = sqlx::PgPool::connect_lazy("postgres://dummy").unwrap();
        let clients =
            DefaultDownloadClientResolver::new(pool, local_only_http_client(), debrid.clone());
        let tv = TvWatch::start_with(Arc::new(clients), debrid).await;
        let pool = &tv.server.pool;
        let transmission = MockTransmission::start(&[("Film.mkv", 700_000)]).await;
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
        ensure_torrent_client(pool).await.unwrap();
        let engine_client =
            sqlx::query_scalar("SELECT id FROM download_clients WHERE client_type = 'torrent'")
                .fetch_one(pool)
                .await
                .unwrap();
        let rig = Self {
            tv,
            engine,
            transmission,
            engine_client,
        };
        rig.site(PUBLIC).await;
        rig.put(
            "/api/v1/admin/vpn",
            json!({ "wireguard": WIREGUARD, "indexers": false, "debrid": false }),
        )
        .await;
        rig
    }

    async fn put(&self, path: &str, body: Value) {
        let resp = self.tv.server.admin_client().put_json(path, &body).await;
        assert!(resp.status.is_success(), "{path}: {}", resp.text());
    }

    async fn torrent_settings(&self, body: Value) {
        self.put("/api/v1/admin/torrents/settings", body).await;
    }

    async fn site(&self, handler_type: &str) {
        self.set_source("handler_type", handler_type).await;
    }

    async fn set_source(&self, column: &str, value: &str) {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE indexer_sources SET {column} = $2 WHERE id = $1"
        )))
        .bind(self.tv.source.id)
        .bind(value)
        .execute(&self.tv.server.pool)
        .await
        .unwrap();
    }

    async fn submit(&self, client: Option<Uuid>) -> Result<Uuid, DownloadServiceError> {
        self.submit_from("test", Some(self.tv.source.id), Value::Null, client)
            .await
    }

    async fn submit_from(
        &self,
        source: &str,
        indexer: Option<Uuid>,
        release: Value,
        client: Option<Uuid>,
    ) -> Result<Uuid, DownloadServiceError> {
        let magnet = format!("magnet:?xt=urn:btih:{HASH}");
        self.submit_link(magnet, source, indexer, release, client)
            .await
    }

    async fn submit_link(
        &self,
        download_url: String,
        source: &str,
        indexer: Option<Uuid>,
        release: Value,
        client: Option<Uuid>,
    ) -> Result<Uuid, DownloadServiceError> {
        let state = &self.tv.server.app_state;
        let ctx = DownloadServiceContext {
            pool: &state.pool,
            http_client: &state.http_client,
            download_events: &state.download_events,
            download_clients: state.download_clients.as_ref(),
            indexers: state.indexers.as_ref(),
        };
        let submission = DownloadSubmission {
            source: source.to_string(),
            protocol: "torrent".to_string(),
            name: "Film.2026.1080p.WEB-DL-GRP".to_string(),
            download_url,
            download_client_id: client,
            callback_url: Some(String::new()),
            auth_token: None,
            metadata: json!({}),
            release_payload: Some(release),
            api_key_id: None,
            url_context: DownloadUrlContext::default(),
            indexer_source_id: indexer,
            quality_profile_id: None,
            media_kind: None,
            skip_duplicate_url: false,
        };
        submit_download(&ctx, submission).await.map(|d| d.id)
    }

    async fn grab_torrent(&self, client: Option<Uuid>) -> Result<Uuid, DownloadServiceError> {
        let link = torrent_link(HASH).await;
        let site = Some(self.tv.source.id);
        self.submit_link(link, "watch", site, json!({}), client)
            .await
    }

    async fn pick(&self, client_type: &str) {
        sqlx::query(
            "UPDATE indexer_sources SET seed_ratio = 1.5, seed_time_minutes = 4320,
                 download_client_id = (SELECT id FROM download_clients WHERE client_type = $2)
             WHERE id = $1",
        )
        .bind(self.tv.source.id)
        .bind(client_type)
        .execute(&self.tv.server.pool)
        .await
        .unwrap();
    }

    async fn skip_vpn(&self) {
        self.run("UPDATE indexer_sources SET skip_vpn = TRUE").await;
    }

    async fn run(&self, sql: &'static str) {
        sqlx::query(sql)
            .execute(&self.tv.server.pool)
            .await
            .unwrap();
    }

    /// How many each was given: the engine, Transmission.
    fn given(&self) -> (usize, usize) {
        (
            self.engine.jobs.lock().unwrap().len(),
            self.transmission.calls_to("torrent-add").len(),
        )
    }

    async fn row(&self, id: Uuid) -> (String, Option<Uuid>, Option<String>) {
        sqlx::query_as("SELECT status, download_client_id, error FROM downloads WHERE id = $1")
            .bind(id)
            .fetch_one(&self.tv.server.pool)
            .await
            .unwrap()
    }

    fn report(&self, change: impl FnOnce(&mut torrent_proto::TorrentStatus)) {
        change(self.engine.jobs.lock().unwrap().get_mut(HASH).unwrap());
    }

    async fn poll(&self) {
        kobload_api::polling::poll_once(&self.tv.server.app_state).await;
    }
}

#[tokio::test]
async fn only_torrents_known_to_be_public_go_to_the_engine() {
    let hash_index = json!({ "indexer": "hash_index:torrentio" });
    let cases = [
        (PUBLIC, "watch", true, Value::Null, (1, 0)),
        (PRIVATE, "watch", true, Value::Null, (0, 1)),
        (UNKNOWN, "watch", true, Value::Null, (0, 1)),
        (TORZNAB, "watch", true, Value::Null, (1, 0)),
        (PUBLIC, "watch", false, Value::Null, (0, 1)),
        (PUBLIC, "watch", false, hash_index, (1, 0)),
        (PUBLIC, "hash_index:torrentio", false, Value::Null, (1, 0)),
        (PUBLIC, "hash_index:rss", false, Value::Null, (0, 1)),
    ];
    for (site, source, from_site, release, expected) in cases {
        let rig = Rig::start().await;
        rig.site(site).await;
        let indexer = from_site.then_some(rig.tv.source.id);
        let id = rig
            .submit_from(source, indexer, release, None)
            .await
            .unwrap();
        assert_eq!(rig.given(), expected, "{site} {source} {from_site}");
        assert_eq!(rig.row(id).await.0, "downloading");
        rig.tv.server.cleanup().await;
    }
}

#[tokio::test]
async fn settings_keep_ordinary_downloads_on_transmission() {
    let rig = Rig::start().await;
    let settings = [
        json!({ "streaming_only": true }),
        json!({ "stream_with": "transmission" }),
    ];
    for (done, setting) in settings.into_iter().enumerate() {
        rig.torrent_settings(setting.clone()).await;
        rig.submit(None).await.unwrap();
        assert_eq!(rig.given(), (0, done + 1), "{setting}");
    }
    rig.torrent_settings(json!({})).await;
    sqlx::query("DELETE FROM app_settings WHERE key = 'vpn'")
        .execute(&rig.tv.server.pool)
        .await
        .unwrap();
    rig.submit(None).await.unwrap();
    assert_eq!(rig.given(), (0, 3), "without a VPN");
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn a_private_torrent_never_stays_on_the_engine() {
    let rig = Rig::start().await;
    rig.site(PRIVATE).await;
    let refused = rig.submit(Some(rig.engine_client)).await;
    assert!(refused.is_err(), "chosen by hand");
    assert!(rig.engine.added.lock().unwrap().is_empty());

    rig.site(PUBLIC).await;
    rig.engine.private.lock().unwrap().push(HASH.to_string());
    let id = rig.submit(None).await.unwrap();
    let (status, client, _) = rig.row(id).await;
    assert_eq!(rig.given(), (0, 1));
    assert_eq!(status, "downloading");
    assert_ne!(client, Some(rig.engine_client));
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn a_torrent_nobody_shares_yet_is_tried_again_on_the_engine() {
    let rig = Rig::start().await;
    rig.engine.shared.lock().unwrap().clear();
    let id = rig.submit(None).await.unwrap();
    let (status, client, _) = rig.row(id).await;
    assert_eq!(status, "pending_retry");
    assert_eq!(client, Some(rig.engine_client));
    assert_eq!(rig.given(), (0, 0));

    rig.engine.share(HASH, 1, &["Film.mkv"]);
    sqlx::query("UPDATE downloads SET submission_last_attempt_at = NULL")
        .execute(&rig.tv.server.pool)
        .await
        .unwrap();
    rig.poll().await;
    assert_eq!(rig.row(id).await.0, "downloading");
    assert_eq!(rig.given(), (1, 0));
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn an_imported_torrent_is_left_seeding_and_a_failed_one_is_deleted() {
    for imported in [true, false] {
        let rig = Rig::start().await;
        let id = rig.submit(None).await.unwrap();
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("Film.mkv"), b"film").unwrap();
        rig.report(|torrent| {
            torrent.state = TorrentState::Seeding;
            torrent.storage = folder.path().to_string_lossy().into_owned();
        });
        rig.poll().await;
        let detail = downloads_repo::fetch_pending_download_by_id(&rig.tv.server.pool, id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(detail.status, "completed");
        assert!(
            detail.files_json.unwrap().to_string().contains("Film.mkv"),
            "its files are found"
        );

        let state = &rig.tv.server.app_state;
        if imported {
            assert!(confirm_import(state, id).await.unwrap());
        } else {
            fail_import(state, id, Some("wrong film")).await;
        }
        let released = rig.engine.released.lock().unwrap().clone();
        let removed = rig.engine.removed.lock().unwrap().clone();
        if imported {
            assert_eq!((released, removed), (vec![HASH.to_string()], vec![]));
        } else {
            assert_eq!(
                (released, removed),
                (vec![], vec![(HASH.to_string(), true)])
            );
        }
        rig.tv.server.cleanup().await;
    }
}

#[tokio::test]
async fn a_download_that_gets_nothing_for_hours_fails() {
    let rig = Rig::start().await;
    let id = rig.submit(None).await.unwrap();
    for (stalled, expected) in [(6 * 3600 - 1, "downloading"), (6 * 3600, "failed")] {
        rig.report(|torrent| {
            torrent.state = TorrentState::Downloading;
            torrent.stalled_seconds = stalled;
        });
        rig.poll().await;
        assert_eq!(rig.row(id).await.0, expected, "{stalled}");
    }
    rig.tv.server.cleanup().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn usenet_gets_its_head_start_before_the_engine_is_used() {
    for (then, on_usenet) in [("still there", false), ("gone", false), ("on usenet", true)] {
        let rig = Rig::start().await;
        rig.set_source("debrid_mode", "both").await;
        let pool = &rig.tv.server.pool;
        sqlx::query(
            "UPDATE media_type_config SET protocol_priority = '{usenet,torrent}', protocol_delay_minutes = 150 WHERE id = $1",
        )
        .bind(rig.tv.media_type_id)
        .execute(pool)
        .await
        .unwrap();
        let title = "Harbour Lights S01E05 1080p WEB-DL x264-GRP";
        let mut torrent = torrent_release("torrent", title, 'a');
        torrent.info_hash = Some(HASH.to_string());
        torrent.magnet_url = Some(format!("magnet:?xt=urn:btih:{HASH}"));
        torrent.indexer_source_id = Some(rig.tv.source.id);
        rig.tv.indexer.set_search_results(vec![torrent.clone()]);
        let pattern = rig
            .tv
            .pattern(&episode_want("Harbour Lights", "1", "5", None))
            .await;
        let state = &rig.tv.server.app_state;
        backlog_search_pattern(state, &pattern, SearchGates::AUTOMATIC).await;
        let held = watch_repo::get_held_matches_for_pattern(pool, pattern.id)
            .await
            .unwrap();
        assert_eq!(held.len(), 1);
        assert_eq!(rig.given(), (0, 0));

        if on_usenet {
            let mut usenet = usenet_release("usenet", title);
            usenet.indexer_source_id = Some(rig.tv.source.id);
            rig.tv.indexer.set_search_results(vec![usenet, torrent]);
        } else if then == "gone" {
            rig.tv.indexer.set_search_results(vec![]);
        }
        sqlx::query("UPDATE watch_matches SET hold_until = now() - interval '1 minute'")
            .execute(pool)
            .await
            .unwrap();
        process_expired_holds(state).await;

        let expected = if on_usenet { (0, 0) } else { (1, 0) };
        assert_eq!(rig.given(), expected, "{then}");
        let protocols: Vec<String> = sqlx::query_scalar("SELECT protocol FROM downloads")
            .fetch_all(pool)
            .await
            .unwrap();
        let protocol = if on_usenet { "usenet" } else { "torrent" };
        assert_eq!(protocols, [protocol]);
        rig.tv.server.cleanup().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_hash_index_feeds_downloads_with_what_is_shared_now() {
    let on = json!({ "index_downloads": true });
    let unasked = json!({});
    let streaming_only = json!({ "index_downloads": true, "streaming_only": true });
    // Where the index learnt of it, its size, the seeders trackers report, the settings.
    let cases = [
        ("dht", 2_000_000_000, Some(12), &on, true),
        ("dht", 2_000_000_000, Some(12), &unasked, false),
        ("dht", 2_000_000_000, Some(2), &on, false),
        ("dht", 2_000_000_000, None, &on, false),
        ("dht", 4_000_000, Some(12), &on, false),
        ("rss", 2_000_000_000, Some(12), &on, false),
        ("dht", 2_000_000_000, Some(12), &streaming_only, false),
    ];
    for (source, size, seeders, settings, downloads) in cases {
        let case = format!("{source} {size} {seeders:?} {settings}");
        let rig = Rig::start().await;
        rig.torrent_settings(settings.clone()).await;
        let pool = &rig.tv.server.pool;
        match seeders {
            Some(seeders) => rig.engine.share(HASH, seeders, &["Film.mkv"]),
            None => rig.engine.seeders.lock().unwrap().clear(),
        }
        sqlx::query(
            "INSERT INTO torrent_hash_index (info_hash, original_title, size, source, seeders)
             VALUES ($1, 'Harbour Lights S01E05 1080p WEB-DL x264-GRP', $2, $3, 900)",
        )
        .bind(HASH)
        .bind(size)
        .bind(source)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE media_type_config SET protocol_priority = '{usenet,torrent}', protocol_delay_minutes = 150 WHERE id = $1",
        )
        .bind(rig.tv.media_type_id)
        .execute(pool)
        .await
        .unwrap();
        rig.tv.indexer.set_search_results(vec![]);
        let want = episode_want("Harbour Lights", "1", "5", None);
        let pattern = rig.tv.pattern(&want).await;
        let state = &rig.tv.server.app_state;
        backlog_search_pattern(state, &pattern, SearchGates::AUTOMATIC).await;
        assert_eq!(rig.given(), (0, 0), "{case}: usenet still goes first");
        sqlx::query("UPDATE watch_matches SET hold_until = now() - interval '1 minute'")
            .execute(pool)
            .await
            .unwrap();
        process_expired_holds(state).await;
        assert_eq!(rig.given(), (usize::from(downloads), 0), "{case}");
        rig.tv.server.cleanup().await;
    }
}

const SITE_RULES: Option<SeedGoals> = Some(SeedGoals {
    ratio: Some(1.5),
    minutes: Some(4320),
});

#[tokio::test]
async fn a_sites_own_choice_of_app_beats_ours() {
    for (site, app, expected) in [
        (PRIVATE, "torrent", (1, 0)),
        (UNKNOWN, "torrent", (1, 0)),
        (PUBLIC, "torrent", (1, 0)),
        (PUBLIC, "transmission", (0, 1)),
        (PRIVATE, "transmission", (0, 1)),
    ] {
        let rig = Rig::start().await;
        rig.site(site).await;
        rig.pick(app).await;
        // Without the choice this would keep the engine from public torrents.
        rig.torrent_settings(json!({ "streaming_only": app == "torrent" }))
            .await;
        rig.engine.private.lock().unwrap().push(HASH.to_string());
        if site == PUBLIC {
            rig.engine.private.lock().unwrap().clear();
        }
        let id = rig.grab_torrent(None).await.unwrap();
        assert_eq!(rig.given(), expected, "{site} {app}");
        assert_eq!(rig.row(id).await.0, "downloading");
        if let Some(added) = rig.engine.added.lock().unwrap().first() {
            assert_eq!(added.private, site != PUBLIC, "{site}");
            assert_eq!(added.seed, SITE_RULES);
        }
        rig.tv.server.cleanup().await;
    }
}

#[tokio::test]
async fn a_site_whose_app_cannot_take_a_torrent_falls_back() {
    for (why, sql) in [
        (
            "the app is off",
            "UPDATE download_clients SET enabled = FALSE WHERE client_type = 'torrent'",
        ),
        (
            "the app was removed",
            "DELETE FROM download_clients WHERE client_type = 'torrent'",
        ),
        (
            "there is no VPN",
            "DELETE FROM app_settings WHERE key = 'vpn'",
        ),
    ] {
        let rig = Rig::start().await;
        rig.site(PRIVATE).await;
        rig.pick("torrent").await;
        rig.run(sql).await;
        rig.grab_torrent(None).await.unwrap();
        assert_eq!(rig.given(), (0, 1), "{why}");
        rig.tv.server.cleanup().await;
    }
}

#[tokio::test]
async fn only_a_private_site_set_to_it_skips_the_vpn() {
    for (site, skip, vpn, expected) in [
        (PRIVATE, true, true, Some(true)),
        (PRIVATE, true, false, Some(true)),
        (UNKNOWN, true, false, Some(true)),
        (PRIVATE, false, true, Some(false)),
        (PUBLIC, true, true, Some(false)),
        (PUBLIC, true, false, None),
    ] {
        let case = format!("{site} skip {skip} vpn {vpn}");
        let rig = Rig::start().await;
        rig.site(site).await;
        rig.pick("torrent").await;
        if skip {
            rig.skip_vpn().await;
        }
        if !vpn {
            rig.run("DELETE FROM app_settings WHERE key = 'vpn'").await;
        }
        rig.grab_torrent(None).await.unwrap();
        let on_engine = usize::from(expected.is_some());
        assert_eq!(rig.given(), (on_engine, 1 - on_engine), "{case}");
        let direct = rig.engine.added.lock().unwrap().first().map(|a| a.direct);
        assert_eq!(direct, expected, "{case}");
        rig.tv.server.cleanup().await;
    }
}

#[tokio::test]
async fn a_private_magnet_is_left_to_transmission() {
    let rig = Rig::start().await;
    rig.site(PRIVATE).await;
    rig.pick("torrent").await;
    rig.submit(None).await.unwrap();
    assert_eq!(rig.given(), (0, 1));
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn a_sites_choice_is_not_for_what_the_index_lists() {
    let rig = Rig::start().await;
    rig.pick("transmission").await;
    let index = json!({ "indexer": "hash_index:torrentio" });
    let site = Some(rig.tv.source.id);
    rig.submit_from("watch", site, index, None).await.unwrap();
    assert_eq!(rig.given(), (1, 0));
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn the_engine_picked_by_hand_takes_private_torrents_only_where_the_site_does() {
    let rig = Rig::start().await;
    rig.site(PRIVATE).await;
    assert!(rig.grab_torrent(Some(rig.engine_client)).await.is_err());
    rig.pick("torrent").await;
    rig.grab_torrent(Some(rig.engine_client)).await.unwrap();
    assert_eq!(rig.given(), (1, 0));
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn a_private_torrent_tried_again_keeps_its_terms() {
    for (still_picked, status) in [(true, "downloading"), (false, "pending_retry")] {
        let rig = Rig::start().await;
        rig.site(PRIVATE).await;
        rig.pick("torrent").await;
        rig.skip_vpn().await;
        rig.engine.shared.lock().unwrap().clear();
        let id = rig.grab_torrent(None).await.unwrap();
        assert_eq!(rig.row(id).await.0, "pending_retry");

        rig.engine.share(HASH, 1, &["Film.mkv"]);
        rig.engine.added.lock().unwrap().clear();
        if !still_picked {
            rig.run("UPDATE indexer_sources SET download_client_id = NULL")
                .await;
        }
        rig.run("UPDATE downloads SET submission_last_attempt_at = NULL")
            .await;
        rig.poll().await;
        assert_eq!(rig.row(id).await.0, status);
        let added = rig.engine.added.lock().unwrap().clone();
        assert_eq!(added.len(), usize::from(still_picked));
        for request in added {
            assert!(request.private);
            assert!(request.direct);
            assert_eq!(request.seed, SITE_RULES);
        }
        rig.tv.server.cleanup().await;
    }
}

#[tokio::test]
async fn a_tracker_that_turns_the_engine_away_ends_the_download() {
    let rig = Rig::start().await;
    rig.site(PRIVATE).await;
    rig.pick("torrent").await;
    let id = rig.grab_torrent(None).await.unwrap();
    for (stalled, expected) in [(9 * 60, "downloading"), (10 * 60, "failed")] {
        rig.report(|torrent| {
            torrent.state = TorrentState::Downloading;
            torrent.stalled_seconds = stalled;
            torrent.tracker_error = Some("the tracker refused: unknown client".to_string());
        });
        rig.poll().await;
        assert_eq!(rig.row(id).await.0, expected, "{stalled}");
    }
    let error = rig.row(id).await.2.unwrap();
    assert!(error.contains("unknown client"), "{error}");
    rig.tv.server.cleanup().await;
}
