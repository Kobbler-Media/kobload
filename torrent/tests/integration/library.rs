use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use torrent_proto::{AddRequest, EngineConfig, TorrentState};

use crate::seeder::{PIECE, Seeder, bytes};
use crate::support::Service;

fn movie() -> Vec<(&'static str, Vec<u8>)> {
    vec![("Movie.mkv", bytes(30 * PIECE + 5, 7))]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_library_download_is_fetched_unasked_and_removed_with_its_files() {
    let seeder = Seeder::new(movie()).await;
    let service = Service::new().await;
    let added = service.add_magnet(&seeder, Some("movies")).await;
    assert_eq!(added.category.as_deref(), Some("movies"));
    let done = service
        .wait_for(&seeder.info_hash, TorrentState::Seeding)
        .await;
    assert!(Path::new(&done.storage).join("Movie.mkv").exists());

    let path = format!("/v1/torrents/{}?delete_files=true", seeder.info_hash);
    let (status, _) = service.control("DELETE", &path, "").await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!Path::new(&done.storage).exists());
    let (status, _) = service.control("DELETE", &path, "").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_finished_download_survives_a_restart() {
    let seeder = Seeder::new(movie()).await;
    let service = Service::new().await;
    service.add_magnet(&seeder, Some("movies")).await;
    service
        .wait_for(&seeder.info_hash, TorrentState::Seeding)
        .await;
    service.engine.shutdown().await;
    let dir = Arc::clone(&service.dir);
    drop(service);
    let asked = seeder.asked.lock().unwrap().len();

    let service = Service::at(dir, EngineConfig::default()).await;
    let status = service.status(&seeder.info_hash).await;
    assert_eq!(status.state, TorrentState::Seeding);
    assert_eq!(status.category.as_deref(), Some("movies"));
    assert!(service.read(&seeder.info_hash, 0, None).await == seeder.files[0].1);
    assert_eq!(seeder.asked.lock().unwrap().len(), asked);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn seeding_stops_at_the_goal_and_playing_still_works() {
    let seeder = Seeder::new(movie()).await;
    let service = Service::with(EngineConfig {
        seed_minutes: Some(1),
        ..EngineConfig::default()
    })
    .await;
    service.add_magnet(&seeder, Some("movies")).await;
    service
        .wait_for(&seeder.info_hash, TorrentState::Seeding)
        .await;
    service.engine.library.tend(Duration::from_secs(59));
    service.engine.library.tend(Duration::from_secs(1));
    let state = service.status(&seeder.info_hash).await.state;
    assert_eq!(state, TorrentState::Seeding, "60 s are up only next time");
    service.engine.library.tend(Duration::from_secs(1));
    service
        .wait_for(&seeder.info_hash, TorrentState::Finished)
        .await;
    assert!(service.read(&seeder.info_hash, 0, None).await == seeder.files[0].1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pausing_holds_a_download_until_it_resumes() {
    let seeder = Seeder::new(movie()).await;
    let service = Service::new().await;
    service.add_magnet(&seeder, None).await;
    let path = |action| format!("/v1/torrents/{}/{action}", seeder.info_hash);
    service.control("POST", &path("pause"), "").await;
    let claimed = service.add_magnet(&seeder, Some("movies")).await;
    assert_eq!(claimed.state, TorrentState::Paused);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(seeder.asked.lock().unwrap().is_empty());
    service.control("POST", &path("resume"), "").await;
    service
        .wait_for(&seeder.info_hash, TorrentState::Seeding)
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unused_streams_are_dropped_and_library_downloads_kept() {
    let (streamed, kept) = (
        Seeder::new(movie()).await,
        Seeder::new(vec![("Other.mkv", bytes(3 * PIECE, 9))]).await,
    );
    let service = Service::new().await;
    service.add_magnet(&streamed, None).await;
    service.add_magnet(&kept, Some("movies")).await;
    service.engine.shutdown().await;
    let records = service.dir.path().join("data/torrents");
    for hash in [&streamed.info_hash, &kept.info_hash] {
        let path = records.join(format!("{hash}.json"));
        let mut record: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        record["last_used"] = 1.into();
        std::fs::write(&path, record.to_string()).unwrap();
    }
    let service = Service::at(Arc::clone(&service.dir), EngineConfig::default()).await;
    service.engine.library.tend(Duration::from_secs(5));
    let left: Vec<String> = service
        .engine
        .library
        .list()
        .into_iter()
        .map(|t| t.info_hash)
        .collect();
    assert_eq!(left, std::slice::from_ref(&kept.info_hash));
    let folder = |hash: &str| service.dir.path().join("downloads").join(hash).exists();
    assert!(!folder(&streamed.info_hash));
    assert!(folder(&kept.info_hash));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn refuses_private_mismatched_and_malformed_torrents() {
    let private = Seeder::private(movie()).await;
    let public = Seeder::new(movie()).await;
    let service = Service::new().await;
    let encoded = |s: &Seeder| Some(STANDARD.encode(&s.torrent));
    let hash = |s: &Seeder| s.info_hash.clone();
    let cases = [
        (
            hash(&private),
            Some(private.magnet()),
            None,
            None,
            "private",
        ),
        (hash(&private), None, encoded(&private), None, "private"),
        (hash(&private), None, encoded(&public), None, "mismatch"),
        ("zz".to_owned(), None, None, None, "invalid_magnet"),
        (
            hash(&public),
            None,
            Some("%".to_owned()),
            None,
            "invalid_base64",
        ),
        (hash(&public), None, None, Some("../up"), "invalid_category"),
    ];
    for (info_hash, magnet, torrent_base64, category, code) in cases {
        let (_, body) = service
            .add(&AddRequest {
                info_hash,
                magnet,
                torrent_base64,
                category: category.map(str::to_owned),
                ..AddRequest::default()
            })
            .await;
        let error: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(error["error"], code, "{error}");
    }
    assert!(service.engine.library.list().is_empty());
}

#[tokio::test]
async fn control_needs_the_key() {
    let service = Service::new().await;
    let request = Request::builder()
        .uri("/v1/torrents")
        .body(Body::empty())
        .unwrap();
    assert_eq!(service.call(request).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_released_download_seeds_to_its_goal_then_leaves_with_its_files() {
    let seeder = Seeder::new(movie()).await;
    let service = Service::with(EngineConfig {
        seed_minutes: Some(1),
        ..EngineConfig::default()
    })
    .await;
    service.add_magnet(&seeder, Some("movies")).await;
    let done = service
        .wait_for(&seeder.info_hash, TorrentState::Seeding)
        .await;
    let path = format!("/v1/torrents/{}/release", seeder.info_hash);
    let (status, _) = service.control("POST", &path, "{}").await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let library = &service.engine.library;
    library.tend(Duration::from_secs(59));
    assert!(Path::new(&done.storage).exists(), "it still owes a second");
    library.tend(Duration::from_secs(1));
    library.tend(Duration::from_secs(1));
    library.tend(Duration::from_secs(1));
    assert!(library.list().is_empty());
    assert!(!Path::new(&done.storage).exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn says_how_long_a_download_has_got_nothing() {
    let seeder = Seeder::stingy(movie()).await;
    let service = Service::new().await;
    service.add_magnet(&seeder, Some("movies")).await;
    let library = &service.engine.library;
    library.count_stalls(Duration::from_secs(40));
    library.count_stalls(Duration::from_secs(20));
    assert_eq!(service.status(&seeder.info_hash).await.stalled_seconds, 60);
    let pause = |action| format!("/v1/torrents/{}/{action}", seeder.info_hash);
    service.control("POST", &pause("pause"), "").await;
    library.count_stalls(Duration::from_secs(20));
    assert_eq!(service.status(&seeder.info_hash).await.stalled_seconds, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_hash_can_be_left_to_the_torrent_or_magnet() {
    let seeder = Seeder::new(movie()).await;
    let service = Service::new().await;
    for request in [
        AddRequest {
            magnet: Some(seeder.magnet()),
            ..AddRequest::default()
        },
        AddRequest {
            torrent_base64: Some(STANDARD.encode(&seeder.torrent)),
            ..AddRequest::default()
        },
    ] {
        let (status, body) = service.add(&request).await;
        assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        let added: torrent_proto::TorrentStatus = serde_json::from_slice(&body).unwrap();
        assert_eq!(added.info_hash, seeder.info_hash);
    }
    let (status, _) = service.add(&AddRequest::default()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
