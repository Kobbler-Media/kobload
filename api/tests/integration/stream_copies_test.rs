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
            "counted-differently",
            "Copied.Show.S01E05.1080p.WEB-DL.x264-GRP",
            1_400_000_000,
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
    assert_eq!(copies.len(), 4);
    assert_eq!(copies[0].copy_of, None);
    for copy in &copies[1..] {
        assert_eq!(copy.copy_of.as_ref(), Some(&copies[0].id));
    }
    assert!(others.iter().all(|o| o.copy_of.is_none()), "{others:#?}");
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn the_copy_that_costs_the_least_leads() {
    let rig = UsenetRig::start().await;
    let last = rig.add_indexer("A Last", 10).await;
    let first = rig.add_indexer("Z First", 90).await;
    let title = "Costly.Show.S01E05.1080p.WEB-DL.x264-GRP";
    let other = "Costly.Show.S01E05.720p.WEB-DL.x264-OTHER";
    rig.tv.indexer.set_search_results(vec![
        rig.nzb_from(last, "from-last", title),
        rig.nzb("unranked", title),
        rig.nzb_from(first, "from-first", title),
        rig.nzb_from(first, "other-release", other),
    ]);
    let order = |options: &[nats_jobs::types::StreamOption]| -> Vec<String> {
        // The mock lists everything again for each indexer asked.
        let mut seen = std::collections::HashSet::new();
        options
            .iter()
            .filter(|o| seen.insert(o.id.clone()))
            .map(|o| {
                format!(
                    "{} {}",
                    o.release_title,
                    o.nzb_ref.as_ref().unwrap().indexer_id
                )
            })
            .collect()
    };
    let line = |title: &str, indexer: uuid::Uuid| format!("{title} {indexer}");

    let options = rig.options("Costly Show", "5").await;
    assert_eq!(
        order(&options),
        [
            line(title, first),
            line(title, last),
            line(title, rig.tv.source.id),
            line(other, first),
        ]
    );

    let held = options
        .iter()
        .find(|o| o.nzb_ref.as_ref().unwrap().indexer_id == last.to_string())
        .unwrap();
    rig.resolve_option(held).await;
    let options = rig.options("Costly Show", "5").await;
    assert_eq!(
        order(&options)[..2],
        [line(title, last), line(title, first)],
        "an NZB we hold costs no grab"
    );
    let first_ranked = options
        .iter()
        .find(|o| o.nzb_ref.as_ref().unwrap().indexer_id == first.to_string())
        .unwrap();
    assert_eq!(first_ranked.copy_of.as_ref(), Some(&options[0].id));
    rig.tv.server.cleanup().await;
}
