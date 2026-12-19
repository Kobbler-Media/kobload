//! Anime releases count episodes from the show's first ("Kitsune Days - 13"),
//! while a season want names its episodes by season and number. Every path that
//! grabs for a season want must place an absolute-numbered release on the episode
//! it is, and leave alone one that is another season's episode.

use std::collections::BTreeSet;

use crate::common::entry_points::{Grabber, grab_alone};
use crate::common::tv_watch::{TvWatch, usenet_release};

const IN_SEASON: &str = "[SubsPlease] Kitsune Days - 13 (1080p) [ABCD1234]";
const OTHER_SEASON: &str = "[SubsPlease] Kitsune Days - 30 (1080p) [ABCD5678]";

fn season_want() -> nats_jobs::MediaWant {
    let episode = |n: u32| nats_jobs::EpisodeRef {
        runtime_minutes: None,
        season: "2".into(),
        episode: n.to_string(),
        sort_order: Some(n as i32),
        air_date: Some("2026-01-05".into()),
        in_library: Some(false),
        library_video_height: None,
        title: None,
        absolute: Some(12 + n),
    };
    nats_jobs::MediaWant::TvSeason {
        show_name: "Kitsune Days".into(),
        season: "2".into(),
        year: None,
        episodes_needed: Some(vec![episode(1), episode(2)]),
        total_episodes: Some(12),
        pack_preference: "never".into(),
        last_air_date: Some("2026-01-12".into()),
        identifiers: None,
        alternate_titles: None,
        quality_profile_id: None,
        quality_overrides: None,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_grab_path_places_an_absolute_numbered_release_in_its_season() {
    let tv = TvWatch::start().await;
    let mut accepted = Vec::new();
    for grabber in Grabber::ALL {
        let mut grabbed = BTreeSet::new();
        for title in [IN_SEASON, OTHER_SEASON] {
            grabbed.extend(
                grab_alone(&tv, grabber, &season_want(), &usenet_release(title, title)).await,
            );
        }
        accepted.push((grabber.name(), grabbed));
    }
    tv.server.cleanup().await;

    let expected: Vec<_> = accepted
        .iter()
        .map(|(name, _)| (*name, BTreeSet::from([IN_SEASON.to_string()])))
        .collect();
    assert_eq!(accepted, expected);
}
