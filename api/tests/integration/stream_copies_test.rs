//! Indexers list the same usenet post under references of their own. Each stays an option, to
//! fall back on, and says which one it is a copy of.

use crate::common::usenet::UsenetRig;

const SHOW: &str = "Copied Show";

#[tokio::test]
async fn copies_of_a_release_name_the_one_ranked_above_them() {
    let rig = UsenetRig::start().await;
    let listings = [
        (
            "first",
            "Copied.Show.S01E05.1080p.WEB-DL.x264-GRP",
            2_243_033_315,
        ),
        (
            "rounded",
            "Copied Show S01E05 1080p WEB-DL x264-GRP",
            2_243_033_000,
        ),
        (
            "repost",
            "Copied.Show.S01E05.1080p.WEB-DL.x264-GRP",
            2_100_000_000,
        ),
        (
            "much-smaller",
            "Copied.Show.S01E05.1080p.WEB-DL.x264-GRP",
            900_000_000,
        ),
        (
            "other-group",
            "Copied.Show.S01E05.1080p.WEB-DL.x264-OTHER",
            2_243_033_315,
        ),
        ("no-group", "Copied.Show.S01E05.1080p.x264", 2_243_033_315),
        ("no-group-2", "Copied.Show.S01E05.1080p.x264", 2_243_033_315),
    ];
    let releases = listings
        .iter()
        .map(|(guid, title, size)| {
            let mut release = rig.nzb(guid, title);
            release.size = *size;
            release
        })
        .collect();
    rig.tv.indexer.set_search_results(releases);

    let options = rig.options(SHOW, "5").await;

    assert_eq!(options.len(), listings.len(), "{options:#?}");
    let same = |size: i64, title: &str| size > 1_000_000_000 && title.ends_with("-GRP");
    let (copies, others): (Vec<_>, Vec<_>) =
        options.iter().partition(|o| same(o.size, &o.release_title));
    assert_eq!(copies.len(), 3);
    assert_eq!(copies[0].copy_of, None);
    for copy in &copies[1..] {
        assert_eq!(copy.copy_of.as_ref(), Some(&copies[0].id));
    }
    assert!(others.iter().all(|o| o.copy_of.is_none()), "{others:#?}");
    rig.tv.server.cleanup().await;
}
