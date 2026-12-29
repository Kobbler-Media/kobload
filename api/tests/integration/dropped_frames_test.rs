//! A capture that lost frames before it was encoded stutters in every player, and no release
//! name says so. It is failed like a fake, and another one searched for.
//! Regression: early leaks of a 24 fps show, captured at 30 fps.

use serde_json::Value;

use crate::common::grab::{Case, episodes, extract, film};
use crate::common::sab::SabFixture;
use crate::common::video_host::{LOST_FRAMES, PULLDOWN};

const EPISODE: &str = "Show.S01E05.1080p.WEB.H264-GRP";
const PACK: &str = "Show.S01.1080p.WEB.H264-GRP";
const FILM: &str = "Film.2024.1080p.WEB.H264-GRP";

#[tokio::test]
async fn test_a_grab_that_lost_frames_is_failed_and_never_taken_again() {
    let case = |case, want, name, files, picked_by, kept| Case {
        case,
        want,
        name,
        files,
        picked_by,
        kept,
    };
    let episode = || episodes("1", Some(1));
    let cases = [
        case("episode", episode(), EPISODE, &[LOST_FRAMES], "Show", false),
        case("film", film(Some(1)), FILM, &[LOST_FRAMES], "Film", false),
        case(
            "one episode of a pack",
            episode(),
            PACK,
            &[PULLDOWN, LOST_FRAMES],
            "Show",
            false,
        ),
        case(
            "whole episode",
            episode(),
            EPISODE,
            &[PULLDOWN],
            "Show",
            true,
        ),
        case("whole film", film(Some(1)), FILM, &[PULLDOWN], "Film", true),
        case(
            "picked by hand",
            episode(),
            EPISODE,
            &[LOST_FRAMES],
            "manual",
            true,
        ),
    ];
    let fx = SabFixture::start(true).await;
    for (n, c) in cases.iter().enumerate() {
        let out = extract(&fx, n, c).await;
        assert_eq!(
            out["status"] != "failed_no_content",
            c.kept,
            "{}: {out}",
            c.case
        );
        if !c.kept {
            let reason = out["reason"].as_str().unwrap();
            assert!(
                reason.contains("frames are missing"),
                "{}: {reason}",
                c.case
            );
        }
        let excluded: Option<Value> = sqlx::query_scalar(
            "SELECT p.excluded_releases FROM watch_patterns p
             JOIN watch_matches m ON m.watch_pattern_id = p.id
             WHERE m.release_guid = $1",
        )
        .bind(c.case)
        .fetch_one(&fx.server.pool)
        .await
        .unwrap();
        let excluded = excluded.is_some_and(|e| e[0]["release_title"] == c.name);
        assert_eq!(excluded, !c.kept, "{}", c.case);
    }
    fx.cleanup().await;
}
