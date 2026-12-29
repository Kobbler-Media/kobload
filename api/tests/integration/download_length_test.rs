//! A grab that plays a fraction of its listed length is failed and another one searched for,
//! whatever its size. A release a person picked is theirs to judge.

use crate::common::grab::{Case, episodes, extract, film};
use crate::common::sab::SabFixture;
use crate::common::video_host::{FULL, SHORT};

#[tokio::test]
async fn test_a_grab_is_failed_only_for_playing_far_too_little() {
    const EPISODE: &str = "Show.S01E05.1080p.WEB-DL.x264-GRP";
    const FILM: &str = "Film.2024.1080p.WEB-DL.x264-GRP";
    let case = |case, want, name, files, picked_by, kept| Case {
        case,
        want,
        name,
        files,
        picked_by,
        kept,
    };
    let cases = [
        case(
            "fake episode",
            episodes("1", Some(48)),
            EPISODE,
            &[SHORT],
            "Show",
            false,
        ),
        case(
            "fake episode, unlisted",
            episodes("1", None),
            EPISODE,
            &[SHORT],
            "Show",
            false,
        ),
        case("fake film", film(Some(165)), FILM, &[SHORT], "Film", false),
        case(
            "whole episode",
            episodes("1", Some(48)),
            EPISODE,
            &[FULL],
            "Show",
            true,
        ),
        case(
            "first half of a film",
            film(Some(120)),
            FILM,
            &[FULL],
            "Film",
            true,
        ),
        case(
            "special",
            episodes("0", Some(48)),
            "Show.S00E05.1080p.WEB-DL.x264-GRP",
            &[SHORT],
            "Show",
            true,
        ),
        case(
            "picked by hand",
            episodes("1", Some(48)),
            EPISODE,
            &[SHORT],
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
    }
    fx.cleanup().await;
}
