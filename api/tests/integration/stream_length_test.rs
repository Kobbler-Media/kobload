//! Fakes that are a few minutes of real video are told apart by what they play, never by
//! their size: a tiny rip of a whole episode streams like any other.

use std::time::Duration;

use serde_json::{Value, json};

use crate::common::debrid_mock::{MockDebrid, MockRelease};
use crate::common::resolve_fixture::Fixture;
use crate::common::stream_fixtures::hash;
use crate::common::usenet::UsenetRig;
use crate::common::video_host::{FULL, FULL_INDEX_LAST, SHORT, VideoHost};
use kobload_api::repositories::app_settings::{self, keys::MIN_VIDEO_MINUTES};
use kobload_api::services::stream::{KnownAvailability, known_availability};
use kobload_api::video_length::Expected;

const TINY: i64 = 160_000_000;
const TITLE: &str = "Show.S01E05.1080p.WEB.h264-GRP";

async fn serving(host: &VideoHost, h: &str, file: &str, size: i64) -> Fixture {
    let f = Fixture::with_mock(
        MockDebrid::new(Duration::from_millis(1)).with_pack(h, &["Show.S01E05.1080p.mkv"]),
    )
    .await;
    f.mock.serve_from(h, host.url(file), size);
    f
}

fn body(runtime: Option<u32>, season: i32, episode: i32) -> Value {
    json!({
        "release_title": TITLE,
        "runtime_minutes": runtime,
        "episode": { "season": season, "episode": episode },
    })
}

#[tokio::test]
async fn test_a_small_stream_is_judged_on_the_length_it_plays() {
    let host = VideoHost::start().await;
    let cases = [
        ("fake", SHORT, TINY, body(Some(48), 1, 5), false),
        (
            "fake, no length listed",
            SHORT,
            TINY,
            body(None, 1, 5),
            false,
        ),
        ("tiny rip", FULL, TINY, body(Some(45), 1, 5), true),
        (
            "tiny rip, length last",
            FULL_INDEX_LAST,
            TINY,
            body(Some(45), 1, 5),
            true,
        ),
        (
            "tiny rip of a special",
            SHORT,
            TINY,
            body(Some(48), 0, 5),
            true,
        ),
        ("episode 0", SHORT, TINY, body(Some(48), 3, 0), true),
        ("short episodes", SHORT, TINY, body(Some(11), 1, 5), true),
        (
            "unreadable",
            "missing.mkv",
            TINY,
            body(Some(48), 1, 5),
            true,
        ),
    ];
    for (n, (case, file, size, body, plays)) in cases.into_iter().enumerate() {
        let size = size + n as i64 * 1000; // lengths are remembered by name and size
        let h = hash('a');
        let f = serving(&host, &h, file, size).await;
        let resolved = f.http_resolve_with(&h, body).await;
        assert_eq!(
            resolved["stream_url"].is_string(),
            plays,
            "{case}: {resolved}"
        );
        if !plays {
            let error = resolved["error"].as_str().unwrap();
            assert!(
                error.contains("not a video"),
                "kobbler classifies on this text: {error}"
            );
            assert_eq!(
                f.mock.torrents_for(&h),
                0,
                "{case}: what we added is removed"
            );
            assert_eq!(
                known_availability(&f.server.pool, f.provider_id, std::slice::from_ref(&h))
                    .await
                    .get(&h),
                Some(&KnownAvailability::Dead),
                "{case}"
            );
        }
        f.server.cleanup().await;
    }
}

#[tokio::test]
async fn test_only_a_small_file_is_opened_and_only_once() {
    let host = VideoHost::start().await;
    let h = hash('b');
    let f = serving(&host, &h, FULL, 2_000_000_000).await;
    f.http_resolve_with(&h, body(Some(45), 1, 5)).await;
    assert_eq!(host.requests(), 0, "a normal size plays without a look");
    f.server.cleanup().await;

    let f = serving(&host, &h, FULL, TINY + 1).await;
    f.http_resolve_with(&h, body(Some(45), 1, 5)).await;
    assert_eq!(host.requests(), 1, "the header alone answers");
    f.server.cleanup().await;
    let f = serving(&host, &h, FULL, TINY + 1).await;
    f.http_resolve_with(&h, body(Some(45), 1, 5)).await;
    assert_eq!(host.requests(), 1, "its length is remembered");
    f.server.cleanup().await;
}

#[tokio::test]
async fn test_the_minimum_without_a_listed_length_is_a_setting() {
    let host = VideoHost::start().await;
    let h = hash('c');
    let f = serving(&host, &h, SHORT, TINY + 2).await;
    let admin = f.server.admin_client();
    let path = "/api/v1/settings/video-length";
    let shown: Value = admin.get(path).await.json();
    assert_eq!(shown, json!({ "min_video_minutes": 5 }));
    admin
        .put_json(path, &json!({ "min_video_minutes": 2 }))
        .await
        .assert_success();
    assert_eq!(
        app_settings::get(&f.server.pool, MIN_VIDEO_MINUTES)
            .await
            .unwrap(),
        Some(json!(2))
    );
    let resolved = f.http_resolve_with(&h, body(None, 1, 5)).await;
    assert!(resolved["stream_url"].is_string(), "{resolved}");
    f.server.cleanup().await;
}

#[tokio::test]
async fn test_a_fake_is_not_warmed() {
    let host = VideoHost::start().await;
    let h = hash('d');
    let f = serving(&host, &h, SHORT, TINY + 3).await;
    f.warm_expecting(vec![f.option(&h)], Expected::Minutes(48))
        .await
        .unwrap();
    assert_eq!(f.mock.count("unrestrict_link", Some(&h)), 1);
    assert_eq!(f.mock.torrents_for(&h), 0);
    f.server.cleanup().await;
}

#[tokio::test]
async fn test_a_fake_the_provider_had_to_fetch_fails_its_status_poll() {
    let host = VideoHost::start().await;
    let h = hash('e');
    let f = serving(&host, &h, SHORT, TINY + 4).await;
    f.mock.set_release(&h, MockRelease::Uncached);
    let pending = f.http_resolve_with(&h, body(Some(48), 1, 5)).await;
    assert_eq!(pending["cached"], false, "{pending}");
    f.mock.set_release(&h, MockRelease::Cached);
    let polled = f.poll_status(pending["torrent_id"].as_str().unwrap()).await;
    assert_eq!(polled["status"], "error", "{polled}");
    f.server.cleanup().await;
}

#[tokio::test]
async fn test_one_short_file_does_not_condemn_its_pack() {
    let host = VideoHost::start().await;
    let h = hash('f');
    let f = Fixture::with_mock(
        MockDebrid::new(Duration::from_millis(1))
            .with_pack(&h, &["Show.S01E05.1080p.mkv", "Show.S01E06.1080p.mkv"]),
    )
    .await;
    f.mock.serve_from(&h, host.url(SHORT), TINY + 5);
    let resolved = f.http_resolve_with(&h, body(Some(48), 1, 5)).await;
    assert!(resolved["error"].is_string(), "{resolved}");
    assert_eq!(f.mock.torrents_for(&h), 1, "the other episodes stay");
    assert_eq!(
        known_availability(&f.server.pool, f.provider_id, std::slice::from_ref(&h))
            .await
            .get(&h),
        None
    );
    f.server.cleanup().await;
}

#[tokio::test]
async fn test_usenet_streams_are_held_to_the_same_length() {
    let host = VideoHost::start().await;
    for (guid, file, status) in [("g-fake", SHORT, 500), ("g-tiny", FULL, 200)] {
        let rig = UsenetRig::streaming_from(&host.url(file)).await;
        rig.engine
            .layout(guid, &[("Show.S01E05.1080p.mkv", TINY as u64)]);
        let nzb_ref = rig.list(guid, TITLE).await;
        let mut request = body(Some(45), 1, 5);
        request["nzb_ref"] = json!(nzb_ref);
        let (got, resolved) = rig.resolve(request).await;
        assert_eq!(got.as_u16(), status, "{guid}: {resolved}");
        rig.tv.server.cleanup().await;
    }
}
