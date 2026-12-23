use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use torrent_proto::{Purpose, TorrentState};

use crate::seeder::{PIECE, Seeder, bytes};
use crate::support::Service;

fn season() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("E01.mkv", bytes(20 * PIECE, 1)),
        ("E02.mkv", bytes(20 * PIECE, 2)),
        ("E03.mkv", bytes(20 * PIECE + 99, 3)),
    ]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_magnet_streams_any_range_then_downloads_whole() {
    let seeder = Seeder::new(season()).await;
    let service = Service::new().await;
    let added = service.add_magnet(&seeder, None).await;
    assert_eq!(added.state, TorrentState::Idle);
    let names: Vec<&str> = added.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(names, ["E01.mkv", "E02.mkv", "E03.mkv"]);

    let hash = &seeder.info_hash;
    let episode = &seeder.files[1].1;
    assert!(service.read(hash, 1, None).await == *episode);
    assert_eq!(
        service.read(hash, 1, Some("bytes=70000-170000")).await,
        episode[70_000..=170_000]
    );
    assert_eq!(
        service.read(hash, 1, Some("bytes=-500")).await,
        episode[episode.len() - 500..]
    );
    let response = service
        .stream(hash, 1, Purpose::Play, Some("bytes=5-9"))
        .await;
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(response.headers()[header::CONTENT_LENGTH], "5");
    drop(response);

    let done = service.wait_for(hash, TorrentState::Seeding).await;
    assert_eq!(done.downloaded_bytes, done.total_bytes);
    for (name, data) in &seeder.files {
        let stored = std::fs::read(format!("{}/{name}", done.storage)).unwrap();
        assert!(stored == *data, "{name}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_file_being_played_is_fetched_before_the_rest_of_the_pack() {
    let seeder = Seeder::new(season()).await;
    let service = Service::new().await;
    service.add_magnet(&seeder, None).await;
    service.read(&seeder.info_hash, 1, None).await;
    service
        .wait_for(&seeder.info_hash, TorrentState::Seeding)
        .await;
    let asked = seeder.asked.lock().unwrap().clone();
    let first: Vec<usize> = asked[..20].to_vec();
    assert!(first.iter().all(|p| (20..40).contains(p)), "{first:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn warming_fetches_only_the_ends_of_one_file() {
    let big = 32 * 1024 * 1024;
    let seeder = Seeder::new(vec![("a.mkv", bytes(big, 1)), ("b.mkv", bytes(big, 2))]).await;
    let service = Service::new().await;
    service.add_magnet(&seeder, None).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(seeder.asked.lock().unwrap().is_empty(), "nothing unasked");

    let warm = format!("/v1/torrents/{}/files/1/warm", seeder.info_hash);
    let (status, _) = service.control("POST", &warm, "").await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let expected = (20 << 20) as u64;
    let mut last = 0;
    for _ in 0..100 {
        last = service.status(&seeder.info_hash).await.downloaded_bytes;
        if last >= expected {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let status = service.status(&seeder.info_hash).await;
    assert_eq!(status.downloaded_bytes, expected, "{last}");
    assert_eq!(status.state, TorrentState::Idle);

    // Reading ahead for a warm-up is not playing.
    let response = service
        .stream(&seeder.info_hash, 1, Purpose::Warm, Some("bytes=0-9"))
        .await;
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    drop(response);
    let status = service.status(&seeder.info_hash).await;
    assert_eq!(status.state, TorrentState::Idle);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_swarm_without_data_fails_the_stream_before_its_headers() {
    let seeder = Seeder::stingy(season()).await;
    let service = Service::new().await;
    service.add_magnet(&seeder, None).await;
    let response = service
        .stream(&seeder.info_hash, 0, Purpose::Play, None)
        .await;
    assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn refuses_bad_tokens_ranges_and_files() {
    let seeder = Seeder::new(season()).await;
    let service = Service::new().await;
    service.add_magnet(&seeder, None).await;
    let request = Request::builder()
        .uri("/stream/not.atoken")
        .body(Body::empty())
        .unwrap();
    assert_eq!(service.call(request).await.0, StatusCode::FORBIDDEN);
    for (file, range, expected) in [
        (9, None, StatusCode::NOT_FOUND),
        (
            0,
            Some("bytes=99999999-"),
            StatusCode::RANGE_NOT_SATISFIABLE,
        ),
    ] {
        let response = service
            .stream(&seeder.info_hash, file, Purpose::Play, range)
            .await;
        assert_eq!(response.status(), expected);
    }
}
