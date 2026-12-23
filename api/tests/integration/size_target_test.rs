//! A profile's target size: near it wins, over it the smallest does, and it never costs the
//! wanted resolution unless that is far bigger than asked for.

use nats_jobs::MediaWant;
use nats_jobs::types::StreamFile;
use serde_json::json;
use uuid::Uuid;

use crate::common::entry_points::{Grabber, grab_among, searched_in_order, torrent};
use crate::common::stream_fixtures::{create_provider, hash, option};
use crate::common::tv_watch::{TvWatch, episode_want, usenet_release};
use kobload_api::jobs::handlers::{SearchGates, backlog_search_pattern};
use kobload_api::repositories::quality_profiles as profiles;
use kobload_api::repositories::watch as watch_repo;
use kobload_api::services::stream::{
    KnownAvailability, RankCandidate, RankPreferences, RankProvider, rank_options,
};
use kobload_api::size_target::SizeTarget;
use kobload_api::watch::process_releases;

const BIG: &str = "1080p.BluRay.x264-AAA";
const SMALL: &str = "1080p.WEB.x264-BBB";
const LOWER: &str = "720p.WEB.x264-CCC";

async fn profile(tv: &TvWatch, gb_per_hour: Option<f64>) -> profiles::QualityProfileRow {
    sqlx::query("DELETE FROM quality_profiles")
        .execute(&tv.server.pool)
        .await
        .unwrap();
    let id = profiles::create_quality_profile(
        &tv.server.pool,
        profiles::QualityProfileInput {
            name: "1080p".to_string(),
            media_kind: "tv".to_string(),
            max_resolution: Some("1080p".to_string()),
            preferred_sources: vec!["bluray".to_string()],
            is_default: true,
            target_gb_per_hour: gb_per_hour,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    profiles::get_quality_profile_by_id(&tv.server.pool, id)
        .await
        .unwrap()
        .unwrap()
}

fn hour_long(show: &str) -> MediaWant {
    let mut want = episode_want(show, "1", "13", None);
    if let MediaWant::TvEpisode {
        runtime_minutes, ..
    } = &mut want
    {
        *runtime_minutes = Some(60);
    }
    want
}

#[tokio::test]
async fn every_path_aims_for_the_target_size() {
    type Offered = [(&'static str, f64); 2];
    let cases: [(&str, Option<f64>, Offered); 4] = [
        ("Kitsune Anysize", None, [(BIG, 6.5), (SMALL, 2.8)]),
        ("Kitsune Fits", Some(3.0), [(SMALL, 2.8), (BIG, 6.5)]),
        ("Kitsune Smallest", Some(1.0), [(SMALL, 4.0), (BIG, 6.5)]),
        ("Kitsune Sharper", Some(3.0), [(SMALL, 5.0), (LOWER, 2.0)]),
    ];
    // A show each: stream searches share an in-process result cache.
    for (show, target, best_first) in cases {
        let tv = TvWatch::start().await;
        profile(&tv, target).await;
        let want = hour_long(show);
        let title = |tail: &str| format!("{}.S01E13.{tail}", show.replace(' ', "."));
        let expected: Vec<String> = best_first.iter().map(|(t, _)| title(t)).collect();
        // Offered worst first, so order alone can't pass this.
        let releases: Vec<_> = best_first
            .iter()
            .rev()
            .map(|(tail, gb)| {
                let mut release = usenet_release(&title(tail), &title(tail));
                release.size = (gb * 1e9) as i64;
                release
            })
            .collect();
        for grabber in Grabber::ALL {
            assert_eq!(
                grab_among(&tv, grabber, &want, &releases).await,
                expected[..1],
                "{}: {show}",
                grabber.name()
            );
        }
        tv.indexer.set_search_results(
            releases
                .iter()
                .zip('a'..)
                .map(|(r, c)| {
                    let mut torrent = torrent(&r.title, c);
                    torrent.size = r.size;
                    torrent
                })
                .collect(),
        );
        for (path, titles) in searched_in_order(&tv, &want).await {
            assert_eq!(titles, expected, "{path}: {show}");
        }
        tv.server.cleanup().await;
    }
}

#[tokio::test]
async fn an_upgrade_over_the_target_needs_a_higher_resolution() {
    let tv = TvWatch::start().await;
    let episode = hour_long("Kitsune Upgrades");
    let season: MediaWant = serde_json::from_value(json!({
        "kind": "tv_season",
        "show_name": "Kitsune Upgrades",
        "season": "1",
        "episodes_needed": [
            { "episode": "13", "season": "1", "runtime_minutes": 60 },
            { "episode": "14", "season": "1", "runtime_minutes": 60 },
        ],
    }))
    .unwrap();
    let cases = [
        (None, "1080p.HDTV.x264-OLD", 6.5, true),
        (Some(3.0), "1080p.HDTV.x264-OLD", 6.5, false),
        (Some(3.0), "1080p.HDTV.x264-OLD", 2.5, true),
        (Some(3.0), "720p.HDTV.x264-OLD", 6.5, true),
    ];
    for (target, held, gb, upgrades) in cases {
        profile(&tv, target).await;
        for (want, key) in [(&episode, None), (&season, Some("S01E13"))] {
            for backlog in [false, true] {
                let pattern = tv.pattern(want).await;
                hold_imported(&tv, pattern.id, held, key).await;
                let guid = Uuid::now_v7().to_string();
                let mut release =
                    usenet_release(&guid, "Kitsune.Upgrades.S01E13.1080p.WEB.x264-NEW");
                release.size = (gb * 1e9) as i64;
                tv.indexer.set_search_results(vec![release.clone()]);
                let state = &tv.server.app_state;
                if backlog {
                    backlog_search_pattern(state, &pattern, SearchGates::AUTOMATIC).await;
                } else {
                    process_releases(
                        state,
                        &tv.source,
                        &[release],
                        std::slice::from_ref(&pattern),
                    )
                    .await;
                }
                assert_eq!(
                    downloaded(&tv, &guid).await,
                    upgrades,
                    "target {target:?}, {gb} GB over {held}, season {}, backlog {backlog}",
                    key.is_some()
                );
                sqlx::query("DELETE FROM search_cache")
                    .execute(&tv.server.pool)
                    .await
                    .unwrap();
            }
        }
    }
    tv.server.cleanup().await;
}

async fn downloaded(tv: &TvWatch, guid: &str) -> bool {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM watch_matches
                       WHERE release_guid = $1 AND download_id IS NOT NULL)",
    )
    .bind(guid)
    .fetch_one(&tv.server.pool)
    .await
    .unwrap()
}

async fn hold_imported(tv: &TvWatch, pattern_id: Uuid, tail: &str, episode_key: Option<&str>) {
    let match_id = watch_repo::create_match(
        &tv.server.pool,
        &watch_repo::WatchMatchInput {
            pattern_id,
            indexer_source_id: Some(tv.source.id),
            release_guid: &format!("held-{pattern_id}"),
            release_title: &format!("Kitsune.Upgrades.S01E13.{tail}"),
            release_data: Some(&json!({})),
            match_score: 0.9,
            matched_pattern: "Kitsune Upgrades S01E13",
            action: "downloaded",
            download_id: None,
            hold_until: None,
            held: false,
            quality_score: Some(0.05),
            rejected: false,
            rejected_at: None,
            rejected_reason: None,
            episode_key,
        },
    )
    .await
    .unwrap();
    sqlx::query("UPDATE watch_matches SET import_confirmed_at = NOW() WHERE id = $1")
        .bind(match_id)
        .execute(&tv.server.pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn an_episode_inside_a_pack_is_judged_by_its_own_file() {
    let tv = TvWatch::start().await;
    let provider = create_provider(&tv.server.pool, "real_debrid").await;
    let row = profile(&tv, Some(3.0)).await;
    let want = hour_long("Show");
    let pack = |c: char, group: &str, gb: f64, score: f64| {
        let mut option = option(
            &provider,
            &hash(c),
            &format!("Show.S01.1080p.WEB.x264-{group}"),
            score,
        );
        option.files = vec![StreamFile {
            id: 13,
            path: "Show.S01E13.mkv".to_string(),
            size: (gb * 1e9) as i64,
        }];
        RankCandidate {
            option,
            availability: KnownAvailability::Available,
        }
    };
    let ranked = rank_options(
        &tv.server.pool,
        &RankProvider { id: provider.id },
        vec![pack('a', "BIG", 8.0, 2.4), pack('b', "FITS", 2.9, 2.0)],
        &RankPreferences {
            wanted: Some(&want),
            size_target: SizeTarget::for_want(Some(&row), Some(&want)),
            ..Default::default()
        },
    )
    .await;
    assert_eq!(ranked[0].release_title, "Show.S01.1080p.WEB.x264-FITS");
    tv.server.cleanup().await;
}
