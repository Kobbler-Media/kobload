//! Fake torrents carry malware named after the release next to a short padded `readme.mkv`,
//! the only video in them, so picking "the video" used to play it as the episode.

use std::time::Duration;

use serde_json::json;

use crate::common::TestServer;
use crate::common::debrid_mock::MockDebrid;
use crate::common::resolve_fixture::Fixture;
use crate::common::stream_fixtures::hash;
use crate::common::tv_watch::{TvWatch, episode_want, torrent_release};
use kobload_api::hash_sources::torrentio::parse_streams;
use kobload_api::repositories::hash_index::{
    self, HashFileEntry, HashIndexEntry, IndexWant, classify_hash_file, derive_season_episodes,
};
use kobload_api::services::stream::{KnownAvailability, known_availability};
use nats_jobs::types::StreamGroup;

const FAKE: &[&str] = &["Show.S01E01.1080p.WEB.h264-GRP.exe", "readme/readme.mkv"];

#[tokio::test]
async fn test_a_fake_torrent_never_resolves_whether_added_or_already_held() {
    let f = Fixture::with_mock(
        MockDebrid::new(Duration::from_millis(1))
            .with_pack(&hash('a'), FAKE)
            .with_pack(&hash('b'), FAKE)
            .with_torrent(&hash('b'), &[2]),
    )
    .await;
    for h in [hash('a'), hash('b')] {
        for file_id in [None, Some(1)] {
            let err = f.resolve_with(&h, file_id, None).await.unwrap_err();
            assert!(
                err.contains("not a video"),
                "kobbler classifies on this text: {err}"
            );
        }
        assert_eq!(f.mock.count("unrestrict_link", Some(&h)), 0);
        assert_eq!(
            known_availability(&f.server.pool, f.provider_id, std::slice::from_ref(&h))
                .await
                .get(&h),
            Some(&KnownAvailability::Dead)
        );
    }
    assert_eq!(
        f.mock.torrents_for(&hash('a')),
        0,
        "what we added is removed"
    );
    f.server.cleanup().await;
}

#[tokio::test]
async fn test_a_release_that_served_malware_stays_below_the_real_one() {
    const FAKE_TITLE: &str = "Harbour.Lights.S01E05.1080p.WEB.H264-FAKE";
    const REAL_TITLE: &str = "Harbour.Lights.S01E05.480p.HDTV.x264-REAL";
    for already_held in [false, true] {
        let mut mock = MockDebrid::new(Duration::from_millis(1));
        if already_held {
            mock = mock.with_torrent(&hash('a'), &[1]);
        }
        mock.serve_as(
            &hash('a'),
            "Harbour.Lights.S01E05.exe",
            "application/octet-stream",
        );
        let tv = TvWatch::start_with_debrid(mock.resolver()).await;
        tv.indexer.set_search_results(vec![
            torrent_release("fake", FAKE_TITLE, 'a'),
            torrent_release("real", REAL_TITLE, 'b'),
        ]);
        let resolved = tv
            .server
            .admin_client()
            .post_json(
                "/api/v1/stream/resolve",
                &json!({"debrid_provider_id": tv.debrid_provider().await, "release_key": hash('a')}),
            )
            .await;
        assert!(resolved.text().contains("not a video"));
        sqlx::query("UPDATE debrid_availability_cache SET checked_at = NOW() - INTERVAL '3 days'")
            .execute(&tv.server.pool)
            .await
            .unwrap();

        let options = tv
            .stream_options(&episode_want("Harbour Lights", "1", "5", None))
            .await;
        let listed: Vec<_> = options
            .iter()
            .map(|o| (o.release_title.as_str(), o.group, o.cached))
            .collect();
        assert_eq!(
            listed,
            [
                (REAL_TITLE, Some(StreamGroup::Available), false),
                (FAKE_TITLE, Some(StreamGroup::Failed), false),
            ],
            "already held: {already_held}"
        );
        assert_eq!(
            mock.torrents_for(&hash('a')),
            usize::from(already_held),
            "only what we added is removed"
        );
        tv.server.cleanup().await;
    }
}

#[tokio::test]
async fn test_a_fake_torrent_is_not_warmed_or_polled_to_ready() {
    let f = Fixture::with_mock(
        MockDebrid::new(Duration::from_millis(1))
            .with_pack(&hash('a'), FAKE)
            .with_pack(&hash('b'), FAKE)
            .with_torrent(&hash('b'), &[2]),
    )
    .await;
    f.warm(&[&hash('a')]).await.unwrap();
    assert_eq!(f.mock.count("unrestrict_link", None), 0);
    assert_eq!(f.mock.torrents_for(&hash('a')), 0);

    let polled = f.poll_status("rd_T1").await;
    assert_eq!(polled["status"], "error", "{polled}");
    f.server.cleanup().await;
}

#[tokio::test]
async fn test_a_readme_video_beside_the_real_one_is_passed_over() {
    let f = Fixture::with_mock(
        MockDebrid::new(Duration::from_millis(1))
            .with_pack(&hash('a'), &["readme.mkv", "Show.S01E01.1080p.mkv"]),
    )
    .await;
    let played = f.resolve(&hash('a')).await.unwrap();
    assert_eq!(played.filename, "Show.S01E01.1080p.mkv");
    f.server.cleanup().await;
}

#[tokio::test]
async fn test_hash_index_searches_leave_out_fake_torrents() {
    let server = TestServer::start().await;
    let pool = &server.pool;
    let title = "Decoy Show S01E01 1080p WEB h264-GRP";
    let torrents: [(char, &[&str]); 3] = [
        ('a', FAKE),
        ('b', &["Decoy.Show.S01E01.1080p.mkv", "readme.txt"]),
        ('c', &["Decoy.Show.S01E01.720p.mkv", "readme.mkv"]),
    ];
    let (season, episodes) = derive_season_episodes(title);
    let entries: Vec<HashIndexEntry> = torrents
        .iter()
        .map(|(c, _)| HashIndexEntry {
            info_hash: hash(*c),
            imdb_id: Some("tt7777777".to_string()),
            tmdb_id: None,
            original_title: title.to_string(),
            parsed_title: None,
            year: None,
            quality: None,
            size: Some(1_000_000_000),
            magnet_url: None,
            source: "dht".to_string(),
            seeders: Some(10),
            season,
            episodes: episodes.clone(),
        })
        .collect();
    let files: Vec<HashFileEntry> = torrents
        .iter()
        .flat_map(|(c, paths)| {
            paths.iter().enumerate().map(|(i, path)| {
                let (season, episodes, media_type) = classify_hash_file(path);
                HashFileEntry {
                    info_hash: hash(*c),
                    file_idx: i as i32,
                    filename: path.to_string(),
                    size: Some(1_000_000_000),
                    season,
                    episodes,
                    media_type,
                }
            })
        })
        .collect();
    hash_index::upsert_batch(pool, &entries).await.unwrap();
    hash_index::upsert_files(pool, &files).await.unwrap();

    let by_imdb = hash_index::search_with_files(
        pool,
        &IndexWant {
            imdb_id: "tt7777777".to_string(),
            season: Some(1),
            episode: Some(1),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(
        by_imdb
            .iter()
            .flat_map(|r| &r.files)
            .all(|f| f.filename != "readme.mkv"),
        "{by_imdb:?}"
    );
    let since = time::OffsetDateTime::now_utc() - time::Duration::hours(1);
    let found = [
        (
            "imdb",
            by_imdb.into_iter().map(|r| r.info_hash).collect::<Vec<_>>(),
        ),
        (
            "title",
            hashes(hash_index::search_by_title(pool, "Decoy Show", None).await),
        ),
        (
            "title and year",
            hashes(hash_index::search_by_title(pool, "Decoy Show", Some(2026)).await),
        ),
        ("since", hashes(hash_index::search_since(pool, since).await)),
    ];
    for (search, mut got) in found {
        got.sort();
        assert_eq!(got, [hash('b'), hash('c')], "{search}");
    }
    server.cleanup().await;
}

fn hashes(rows: kobload_api::repositories::Result<Vec<hash_index::HashIndexRow>>) -> Vec<String> {
    rows.unwrap().into_iter().map(|r| r.info_hash).collect()
}

#[test]
fn test_torrentio_streams_of_a_readme_video_are_dropped() {
    let stream = |c: char, filename: &str| {
        json!({
            "name": "[RD+] Torrentio\n1080p",
            "title": "Show S01E01 1080p.webrip.avc-GRP",
            "infoHash": hash(c),
            "fileIdx": 1,
            "behaviorHints": { "filename": filename },
        })
    };
    let body = json!({ "streams": [
        stream('a', "readme.mkv"),
        stream('b', "Show.S01E01.1080p.WEB.h264-GRP.mkv"),
    ] });
    let parsed = parse_streams(&body.to_string(), "tt1", "tv", Some(1), Some(1)).unwrap();
    let got: Vec<String> = parsed.into_iter().map(|r| r.entry.info_hash).collect();
    assert_eq!(got, [hash('b')]);
}
