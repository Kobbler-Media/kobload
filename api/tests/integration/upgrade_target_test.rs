//! An upgrade window only closes once what Kobload imported reaches the want's
//! target: the profile's resolution ceiling, its cutoff score, and never a
//! pre-release (cam/telesync) source. Below target the window renews, so the
//! pattern keeps upgrading.

use crate::common::TestServer;

use serde_json::json;
use time::{Duration, OffsetDateTime};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use kobload_api::jobs::handlers::{UpgradeCleanupHandler, expire_upgrade_windows};
use kobload_api::jobs::worker::JobHandler;
use kobload_api::repositories::quality_profiles::{self, QualityProfileInput};
use kobload_api::repositories::watch as watch_repo;

struct Case {
    name: &'static str,
    max_resolution: Option<&'static str>,
    cutoff: Option<f64>,
    imports: &'static [(Option<&'static str>, &'static str, f64)],
    closes: bool,
}

const MOVIE_1080: &str = "Film.2026.1080p.WEB-DL.DDP5.1.H.264-GRP";
const MOVIE_720: &str = "Film.2026.720p.WEB-DL.DDP5.1.H.264-GRP";
const MOVIE_HDTS: &str = "Film_2026_1080p_HDTS_DD2_0_x264-GRP";

const CASES: &[Case] = &[
    Case {
        name: "at target",
        max_resolution: Some("1080p"),
        cutoff: None,
        imports: &[(None, MOVIE_1080, 1.0)],
        closes: true,
    },
    Case {
        name: "720p on a 1080p want",
        max_resolution: Some("1080p"),
        cutoff: None,
        imports: &[(None, MOVIE_720, 0.8)],
        closes: false,
    },
    Case {
        name: "telesync",
        max_resolution: Some("1080p"),
        cutoff: None,
        imports: &[(None, MOVIE_HDTS, 0.9)],
        closes: false,
    },
    Case {
        name: "telesync without a profile ceiling",
        max_resolution: None,
        cutoff: None,
        imports: &[(None, MOVIE_HDTS, 0.9)],
        closes: false,
    },
    Case {
        name: "no ceiling",
        max_resolution: None,
        cutoff: None,
        imports: &[(None, MOVIE_720, 0.8)],
        closes: true,
    },
    Case {
        name: "below cutoff",
        max_resolution: Some("1080p"),
        cutoff: Some(1.2),
        imports: &[(None, MOVIE_1080, 1.0)],
        closes: false,
    },
    Case {
        name: "above cutoff",
        max_resolution: Some("1080p"),
        cutoff: Some(1.2),
        imports: &[(None, MOVIE_1080, 1.25)],
        closes: true,
    },
    Case {
        name: "season with one episode short",
        max_resolution: Some("1080p"),
        cutoff: None,
        imports: &[
            (Some("1"), "Show.S01E01.1080p.WEB-DL-GRP", 1.0),
            (Some("2"), "Show.S01E02.720p.WEB-DL-GRP", 0.8),
        ],
        closes: false,
    },
    Case {
        name: "season fully at target",
        max_resolution: Some("1080p"),
        cutoff: None,
        imports: &[
            (Some("1"), "Show.S01E01.1080p.WEB-DL-GRP", 1.0),
            (Some("2"), "Show.S01E02.1080p.WEB-DL-GRP", 1.0),
        ],
        closes: true,
    },
    Case {
        name: "an upgrade replaced the 720p",
        max_resolution: Some("1080p"),
        cutoff: None,
        imports: &[(None, MOVIE_720, 0.8), (None, MOVIE_1080, 1.0)],
        closes: true,
    },
];

async fn profile(server: &TestServer, case: &Case) -> Uuid {
    quality_profiles::create_quality_profile(
        &server.pool,
        QualityProfileInput {
            name: format!("{} {}", case.name, Uuid::now_v7()),
            media_kind: "movie".to_string(),
            max_resolution: case.max_resolution.map(str::to_string),
            rejected_sources: vec!["cam".to_string(), "ts".to_string()],
            upgrade_cutoff_score: case.cutoff,
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

async fn expired_pattern(server: &TestServer, case: &Case) -> Uuid {
    let profile_id = profile(server, case).await;
    let media_want = json!({
        "kind": "movie", "title": "Film", "year": 2026, "quality_profile_id": profile_id,
    });
    let pattern_id = watch_repo::create_pattern(
        &server.pool,
        "kobbler",
        &Uuid::now_v7().to_string(),
        watch_repo::WatchPatternInput {
            callback_url: "http://localhost:1111/callback".to_string(),
            patterns: vec!["Film".to_string()],
            media_want: Some(media_want),
            match_targets: None,
            match_mode: Some("fuzzy".to_string()),
            min_score: Some(0.5),
            media_type_id: None,
            auto_download: true,
            metadata: None,
            enabled: true,
            upgrade_allowed: true,
            search_not_before: None,
        },
    )
    .await
    .unwrap();
    for (i, (episode, title, score)) in case.imports.iter().enumerate() {
        let match_id = watch_repo::create_match(
            &server.pool,
            &watch_repo::WatchMatchInput {
                pattern_id,
                indexer_source_id: None,
                release_guid: &format!("{pattern_id}-{i}"),
                release_title: title,
                release_data: Some(&json!({})),
                match_score: 0.9,
                matched_pattern: "Film",
                action: "downloaded",
                download_id: None,
                hold_until: None,
                held: false,
                quality_score: Some(*score),
                rejected: false,
                rejected_at: None,
                rejected_reason: None,
                episode_key: *episode,
            },
        )
        .await
        .unwrap();
        sqlx::query("UPDATE watch_matches SET import_confirmed_at = NOW() WHERE id = $1")
            .bind(match_id)
            .execute(&server.pool)
            .await
            .unwrap();
    }
    if case.imports.len() == 2 && case.imports[0].0.is_none() {
        sqlx::query(
            "UPDATE watch_matches SET action = 'replaced' WHERE watch_pattern_id = $1 AND release_title = $2",
        )
        .bind(pattern_id)
        .bind(case.imports[0].1)
        .execute(&server.pool)
        .await
        .unwrap();
    }
    watch_repo::set_upgrade_until(
        &server.pool,
        pattern_id,
        OffsetDateTime::now_utc() - Duration::hours(1),
    )
    .await
    .unwrap();
    pattern_id
}

#[tokio::test]
async fn a_window_closes_only_at_target() {
    let server = TestServer::start().await;
    let mut patterns = Vec::new();
    for case in CASES {
        patterns.push((case, expired_pattern(&server, case).await));
    }

    UpgradeCleanupHandler::new(server.app_state.clone())
        .execute(Uuid::now_v7(), json!({}), CancellationToken::new())
        .await
        .unwrap();

    let mut failures = Vec::new();
    for (case, id) in patterns {
        let pattern = watch_repo::get_pattern_by_id(&server.pool, id)
            .await
            .unwrap();
        let outcome = match pattern {
            None => "closed".to_string(),
            Some(p)
                if p.upgrade_until
                    .is_some_and(|u| u > OffsetDateTime::now_utc()) =>
            {
                "renewed".to_string()
            }
            Some(p) => format!("left expired ({:?})", p.upgrade_until),
        };
        let expected = if case.closes { "closed" } else { "renewed" };
        if outcome != expected {
            failures.push(format!("{}: {outcome}, expected {expected}", case.name));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    server.cleanup().await;
}

#[tokio::test]
async fn the_watch_loop_renews_a_below_target_window_too() {
    let server = TestServer::start().await;
    let below = expired_pattern(&server, &CASES[1]).await;

    let closed = expire_upgrade_windows(&server.app_state).await.unwrap();

    assert!(closed.is_empty());
    let pattern = watch_repo::get_pattern_by_id(&server.pool, below)
        .await
        .unwrap()
        .unwrap();
    assert!(
        pattern
            .upgrade_until
            .is_some_and(|u| u > OffsetDateTime::now_utc())
    );
    server.cleanup().await;
}
