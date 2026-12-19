//! Groups on the TRaSH low-quality list rank last and stay available, as many are listed
//! over nitpicks. Until a film is out at home they are refused: some upload cams as WEB.

use super::{ScoringConfig, score_batch};
use crate::repositories::trash_filters::TrashFilterRow;
use crate::trash_filters::TrashFilterSet;
use nats_jobs::{MediaWant, ScoringDecision, StructuralRejectReason};
use serde_json::json;
use time::{Duration, OffsetDateTime};

use crate::watch::Release;

const LISTED: &str = "avengers.doomsday.2026.1080p.web.h264-jff";
const OTHER: &str = "Avengers.Doomsday.2026.1080p.WEB.H264-EARLY";

fn filters() -> TrashFilterSet {
    TrashFilterSet::from_rows(&[TrashFilterRow {
        category: "lq".to_owned(),
        spec_name: "JFF".to_owned(),
        filter_type: "release_group".to_owned(),
        pattern: "^(JFF)$".to_owned(),
        negate: false,
        required: false,
        tier_bonus: None,
    }])
}

fn day(offset: i64) -> String {
    (OffsetDateTime::now_utc().date() + Duration::days(offset)).to_string()
}

fn scored(want: &MediaWant, titles: &[&str]) -> Vec<crate::watch::ProcessedRelease> {
    let filters = filters();
    let patterns = crate::media::search_terms_from_media_want(want);
    let mut config = ScoringConfig::new(&[], &patterns, 0.5, None, Some(&filters));
    config.media_want = Some(want);
    let releases: Vec<_> = titles
        .iter()
        .map(|t| {
            serde_json::from_value::<Release>(json!({
                "guid": t, "title": t, "size": 4_000_000_000_i64, "indexer": "test",
                "protocol": "usenet", "publish_date": format!("{}T00:00:00Z", day(0)),
                "category_ids": [], "raw_data": {}, "external_ids": [],
            }))
            .unwrap()
        })
        .collect();
    score_batch(&releases, &config)
}

#[test]
fn test_a_listed_group_is_refused_only_until_the_film_is_out_at_home() {
    let year = OffsetDateTime::now_utc().year();
    for (case, released, home, refused) in [
        ("in cinemas, home date ahead", Some(-20), Some(40), true),
        ("out at home", Some(-60), Some(-1), false),
        ("straight to streaming", Some(0), Some(0), false),
        ("no home date, 20 days in", Some(-20), None, true),
        ("no home date, 100 days in", Some(-100), None, false),
        ("only a year known", None, None, true),
    ] {
        let want: MediaWant = serde_json::from_value(json!({
            "kind": "movie", "title": "Avengers: Doomsday", "year": year,
            "release_date": released.map(day), "home_release_date": home.map(day),
        }))
        .unwrap();
        let listed = LISTED.replace("2026", &year.to_string());
        let other = OTHER.replace("2026", &year.to_string());
        let out = scored(&want, &[&listed, &other]);
        let by = |t: &str| out.iter().find(|r| r.release.title == t).unwrap();
        assert_eq!(
            by(&listed).structural_reject_reason,
            refused.then_some(StructuralRejectReason::LowQualityGroupBeforeHomeRelease),
            "{case}"
        );
        assert_eq!(
            by(&listed).decision == ScoringDecision::Candidate,
            !refused,
            "{case}: {:?}",
            by(&listed).reject_reasons
        );
        assert_eq!(
            by(&other).decision,
            ScoringDecision::Candidate,
            "{case}: an early copy from anyone else is welcome: {:?}",
            by(&other).reject_reasons
        );
    }
}

#[test]
fn test_a_listed_group_ranks_behind_every_other_tv_release() {
    let want: MediaWant = serde_json::from_value(json!({
        "kind": "tv_episode", "show_name": "Some Show", "season": "1", "episode": "5",
    }))
    .unwrap();
    let listed = "Some.Show.S01E05.2160p.WEB-DL.DDP5.1.Atmos.H.265-JFF";
    let worst = "Some.Show.S01E05.480p.HDTV.x264-GRP";
    let out = scored(&want, &[listed, worst]);
    let by = |t: &str| out.iter().find(|r| r.release.title == t).unwrap();
    assert_eq!(by(listed).decision, ScoringDecision::Candidate);
    assert!(by(listed).total_score < by(worst).total_score);
}
