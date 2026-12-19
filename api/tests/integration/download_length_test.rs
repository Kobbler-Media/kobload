//! A grab that plays a fraction of its listed length is failed and another one searched for,
//! whatever its size. A release a person picked is theirs to judge.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::common::sab::{SabFixture, snapshot};
use crate::common::video_host::{FULL, SHORT, fixture};
use kobload_api::jobs::handlers::MetadataExtractionHandler;
use kobload_api::jobs::worker::JobHandler;
use kobload_api::repositories::watch as watch_repo;

struct Case {
    case: &'static str,
    want: Value,
    name: &'static str,
    file: &'static str,
    picked_by: &'static str,
    kept: bool,
}

fn episodes(season: &str, runtime: Option<u32>) -> Value {
    json!({
        "kind": "tv_season", "show_name": "Show", "season": season,
        "episodes_needed": [{"season": season, "episode": "5", "runtime_minutes": runtime}],
    })
}

fn film(runtime: Option<u32>) -> Value {
    json!({"kind": "movie", "title": "Film", "year": 2024, "runtime_minutes": runtime})
}

async fn extract(fx: &SabFixture, n: usize, c: &Case) -> Value {
    let pool = &fx.server.pool;
    let path = fixture(c.file);
    let id = fx
        .download(
            &format!("nzo{n}"),
            "completed",
            snapshot(&path.to_string_lossy()),
        )
        .await;
    let movie = c.want["kind"] == "movie";
    let files = json!([{
        "id": Uuid::now_v7(),
        "absolute_path": path.to_string_lossy(),
        "relative_path": format!("{}.mkv", c.name),
        "size": 2_000_000_000_i64,
        "extension": "mkv",
    }]);
    sqlx::query("UPDATE downloads SET files_json = $1, name = $2, media_kind = $3 WHERE id = $4")
        .bind(files)
        .bind(c.name)
        .bind(if movie { "movies" } else { "tv" })
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    let pattern_id = watch_repo::create_pattern(
        pool,
        "test",
        &Uuid::now_v7().to_string(),
        watch_repo::WatchPatternInput {
            callback_url: String::new(),
            patterns: vec![],
            media_want: Some(c.want.clone()),
            match_targets: None,
            match_mode: Some("fuzzy".to_string()),
            min_score: Some(0.5),
            media_type_id: None,
            auto_download: true,
            metadata: None,
            enabled: true,
            upgrade_allowed: false,
            search_not_before: None,
        },
    )
    .await
    .unwrap();
    watch_repo::create_match_if_not_exists(
        pool,
        &watch_repo::WatchMatchInput {
            pattern_id,
            indexer_source_id: None,
            release_guid: c.case,
            release_title: c.name,
            release_data: Some(&json!({})),
            match_score: 1.0,
            matched_pattern: c.picked_by,
            action: "downloaded",
            download_id: Some(id),
            hold_until: None,
            held: false,
            quality_score: None,
            rejected: false,
            rejected_at: None,
            rejected_reason: None,
            episode_key: None,
        },
    )
    .await
    .unwrap();
    let state = &fx.server.app_state;
    let out = MetadataExtractionHandler::new(
        pool.clone(),
        state.nats.clone(),
        state.http_client.clone(),
        state.download_events.clone(),
        state.download_clients.clone(),
    )
    .execute(
        Uuid::now_v7(),
        json!({ "download_id": id.to_string() }),
        tokio_util::sync::CancellationToken::new(),
    )
    .await
    .unwrap();
    let status: String = sqlx::query_scalar("SELECT status FROM downloads WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(status == "failed", out["status"] == "failed_no_content");
    out
}

#[tokio::test]
async fn test_a_grab_is_failed_only_for_playing_far_too_little() {
    const EPISODE: &str = "Show.S01E05.1080p.WEB-DL.x264-GRP";
    const FILM: &str = "Film.2024.1080p.WEB-DL.x264-GRP";
    let case = |case, want, name, file, picked_by, kept| Case {
        case,
        want,
        name,
        file,
        picked_by,
        kept,
    };
    let cases = [
        case(
            "fake episode",
            episodes("1", Some(48)),
            EPISODE,
            SHORT,
            "Show",
            false,
        ),
        case(
            "fake episode, unlisted",
            episodes("1", None),
            EPISODE,
            SHORT,
            "Show",
            false,
        ),
        case("fake film", film(Some(165)), FILM, SHORT, "Film", false),
        case(
            "whole episode",
            episodes("1", Some(48)),
            EPISODE,
            FULL,
            "Show",
            true,
        ),
        case(
            "first half of a film",
            film(Some(120)),
            FILM,
            FULL,
            "Film",
            true,
        ),
        case(
            "special",
            episodes("0", Some(48)),
            "Show.S00E05.1080p.WEB-DL.x264-GRP",
            SHORT,
            "Show",
            true,
        ),
        case(
            "picked by hand",
            episodes("1", Some(48)),
            EPISODE,
            SHORT,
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
