//! Torrents of private sites whose settings let the engine in.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kobload_torrent::Engine;
use torrent_proto::{AddRequest, EngineConfig, SeedGoals, TorrentState, TorrentStatus};

use tokio::net::TcpStream;

use crate::seeder::{PIECE, Seeder, bytes};
use crate::support::{Service, options};

const PUBLIC_TRACKER: &str = "http://127.0.0.1:9/announce";
const MINUTE: SeedGoals = SeedGoals {
    ratio: None,
    minutes: Some(1),
};

struct Tracker {
    url: String,
    answer: Arc<Mutex<Vec<u8>>>,
    asked: Arc<Mutex<usize>>,
}

impl Tracker {
    /// Names `peer` to everyone, and wants to hear from them every second.
    async fn naming(peer: SocketAddr) -> Self {
        let mut answer = b"d8:intervali1e5:peers6:".to_vec();
        answer.extend_from_slice(&[127, 0, 0, 1]);
        answer.extend_from_slice(&peer.port().to_be_bytes());
        answer.push(b'e');
        let answer = Arc::new(Mutex::new(answer));
        let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let url = format!("http://{}/announce", listener.local_addr().unwrap());
        let asked = Arc::<Mutex<usize>>::default();
        let (said, count) = (Arc::clone(&answer), Arc::clone(&asked));
        let app = Router::new().route(
            "/announce",
            get(move || async move {
                *count.lock().unwrap() += 1;
                said.lock().unwrap().clone()
            }),
        );
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self { url, answer, asked }
    }

    fn refuse(&self) {
        *self.answer.lock().unwrap() = b"d14:failure reason14:unknown cliente".to_vec();
    }
}

fn config() -> EngineConfig {
    EngineConfig {
        keep_days: 7,
        trackers: vec![PUBLIC_TRACKER.to_owned()],
        ..EngineConfig::default()
    }
}

struct Site {
    service: Service,
    seeder: Seeder,
    tracker: Tracker,
    direct: bool,
}

impl Site {
    async fn with(seeder: Seeder) -> Self {
        let dir = Arc::new(tempfile::tempdir().unwrap());
        Self {
            service: Service::announcing(dir, config()).await,
            tracker: Tracker::naming(seeder.addr).await,
            seeder,
            direct: false,
        }
    }

    async fn new() -> Self {
        Self::with(Seeder::private(vec![("Movie.mkv", bytes(5 * PIECE, 7))]).await).await
    }

    async fn grab(&self, seed: Option<SeedGoals>) -> TorrentStatus {
        let (status, body) = self
            .service
            .add(&AddRequest {
                torrent_base64: Some(STANDARD.encode(self.seeder.torrent_at(&self.tracker.url))),
                category: Some("movies".to_owned()),
                private: true,
                direct: self.direct,
                seed,
                ..AddRequest::default()
            })
            .await;
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        self.service
            .wait_for(&self.seeder.info_hash, TorrentState::Seeding)
            .await
    }

    /// Skips the VPN, which is down.
    async fn direct() -> Self {
        let dir = Arc::new(tempfile::tempdir().unwrap());
        Self {
            service: Service::without_vpn(dir, config()).await,
            direct: true,
            ..Self::new().await
        }
    }

    async fn release(&self, watched: bool) {
        let path = format!("/v1/torrents/{}/release", self.seeder.info_hash);
        let (status, _) = self
            .service
            .control("POST", &path, &format!("{{\"watched\":{watched}}}"))
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }

    async fn status(&self) -> TorrentStatus {
        self.service.status(&self.seeder.info_hash).await
    }

    fn trackers(service: &Service, hash: &str) -> Vec<String> {
        let entry = service.engine.library.get(hash).unwrap();
        assert!(entry.torrent.meta().private);
        let trackers = &entry.torrent.meta().trackers;
        trackers.iter().map(ToString::to_string).collect()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_private_sites_torrent_keeps_to_its_own_tracker_across_restarts() {
    let movie = || vec![("Movie.mkv", bytes(5 * PIECE, 7))];
    for seeder in [Seeder::private(movie()).await, Seeder::new(movie()).await] {
        let site = Site::with(seeder).await;
        site.grab(None).await;
        let hash = &site.seeder.info_hash;
        let own = [site.tracker.url.clone()];
        assert_eq!(Site::trackers(&site.service, hash), own);
        site.service.engine.shutdown().await;
        let again = Service::announcing(Arc::clone(&site.service.dir), config()).await;
        assert_eq!(Site::trackers(&again, hash), own);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_private_sites_magnet_is_not_looked_for() {
    let site = Site::new().await;
    let (status, body) = site
        .service
        .add(&AddRequest {
            magnet: Some(site.seeder.magnet()),
            private: true,
            ..AddRequest::default()
        })
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(String::from_utf8_lossy(&body).contains("\"private\""));
    assert_eq!(*site.seeder.connections.lock().unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_it_owes_is_seeded_before_it_makes_room() {
    let site = Site::new().await;
    site.grab(Some(MINUTE)).await;
    site.release(false).await;
    let library = &site.service.engine.library;
    assert!(library.make_room(u64::MAX).is_err());
    assert_eq!(library.list().len(), 1);
    library.tend(Duration::from_secs(60));
    library.tend(Duration::from_secs(1));
    assert!(library.make_room(u64::MAX).is_err());
    assert!(library.list().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_later_grab_can_change_the_goals() {
    let site = Site::new().await;
    site.grab(Some(SeedGoals {
        ratio: None,
        minutes: Some(2),
    }))
    .await;
    site.grab(Some(MINUTE)).await;
    site.grab(None).await;
    let library = &site.service.engine.library;
    library.tend(Duration::from_secs(60));
    library.tend(Duration::from_secs(1));
    assert_eq!(site.status().await.state, TorrentState::Finished);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn time_the_tracker_turns_us_away_is_not_seeding() {
    let site = Site::new().await;
    assert_eq!(site.grab(Some(MINUTE)).await.tracker_error, None);
    site.tracker.refuse();
    for _ in 0..100 {
        if site.status().await.tracker_error.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let refused = site.status().await;
    assert_eq!(
        refused.tracker_error.as_deref(),
        Some("the tracker refused: unknown client")
    );
    site.service.engine.library.tend(Duration::from_secs(30));
    assert_eq!(site.status().await.seeding_seconds, refused.seeding_seconds);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn time_without_the_vpn_is_not_seeding() {
    let site = Site::new().await;
    site.grab(Some(MINUTE)).await;
    site.service.engine.upkeep(Duration::from_secs(5));
    assert_eq!(site.status().await.seeding_seconds, 5);
    site.service.engine.shutdown().await;

    let dir = Arc::clone(&site.service.dir);
    let engine = Engine::start(options(&dir), EngineConfig::default())
        .await
        .unwrap();
    let down = Service::around(engine, dir);
    down.engine.upkeep(Duration::from_secs(5));
    let status = down.status(&site.seeder.info_hash).await;
    assert_eq!(status.state, TorrentState::Seeding);
    assert_eq!(status.seeding_seconds, 5);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_watched_one_outlives_its_seeding() {
    for (watched, left) in [(true, 1), (false, 0)] {
        let site = Site::new().await;
        site.grab(Some(MINUTE)).await;
        site.release(watched).await;
        let library = &site.service.engine.library;
        for seconds in [60, 1, 1] {
            library.tend(Duration::from_secs(seconds));
        }
        assert_eq!(library.list().len(), left, "{watched}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_torrent_that_skips_the_vpn_needs_none_even_after_a_restart() {
    let site = Site::direct().await;
    site.grab(None).await;
    site.service.engine.upkeep(Duration::from_secs(5));
    assert_eq!(site.status().await.seeding_seconds, 5);
    site.service.engine.shutdown().await;

    let again = Service::without_vpn(Arc::clone(&site.service.dir), config()).await;
    again.engine.upkeep(Duration::from_secs(5));
    let status = again.status(&site.seeder.info_hash).await;
    assert_eq!(status.seeding_seconds, 10);
    let hash = &site.seeder.info_hash;
    assert_eq!(
        Site::trackers(&again, hash),
        std::slice::from_ref(&site.tracker.url)
    );
    let (health, _) = again.control("GET", "/healthz", "").await;
    assert_eq!(health, StatusCode::OK, "it needs no VPN");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn others_stay_behind_the_vpn_beside_one_that_skips_it() {
    let site = Site::direct().await;
    site.grab(None).await;
    let other = Seeder::private(vec![("Other.mkv", bytes(2 * PIECE, 9))]).await;
    let tracker = Tracker::naming(other.addr).await;
    let (status, _) = site
        .service
        .add(&AddRequest {
            torrent_base64: Some(STANDARD.encode(other.torrent_at(&tracker.url))),
            category: Some("movies".to_owned()),
            private: true,
            ..AddRequest::default()
        })
        .await;
    assert_eq!(status, StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(*other.connections.lock().unwrap(), 0);
    assert_eq!(*tracker.asked.lock().unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_private_torrents_skip_the_vpn() {
    let site = Site::direct().await;
    for torrent_base64 in [Some(STANDARD.encode(&site.seeder.torrent)), None] {
        let (status, body) = site
            .service
            .add(&AddRequest {
                magnet: Some(site.seeder.magnet()),
                torrent_base64,
                direct: true,
                ..AddRequest::default()
            })
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(String::from_utf8_lossy(&body).contains("public_direct"));
    }
    assert_eq!(*site.seeder.connections.lock().unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn peers_can_connect_only_while_a_torrent_skips_the_vpn() {
    let site = Site::direct().await;
    let port = site.service.engine.direct_port();
    let reachable = || async { TcpStream::connect(("127.0.0.1", port)).await.is_ok() };
    site.service.engine.upkeep(Duration::from_secs(5));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!reachable().await);

    site.grab(None).await;
    site.service.engine.upkeep(Duration::from_secs(5));
    wait_for(&reachable).await;

    let library = &site.service.engine.library;
    library.remove(&site.seeder.info_hash, true).unwrap();
    site.service.engine.upkeep(Duration::from_secs(5));
    wait_for(|| async { !reachable().await }).await;
}

async fn wait_for<F: Future<Output = bool>>(check: impl Fn() -> F) {
    for _ in 0..100 {
        if check().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("never happened");
}
