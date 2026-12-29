use serde_json::{Value, json};
use uuid::Uuid;

use super::sab::{SabFixture, snapshot};
use super::video_host::fixture;
use kobload_api::jobs::handlers::MetadataExtractionHandler;
use kobload_api::jobs::worker::JobHandler;
use kobload_api::repositories::watch as watch_repo;

pub struct Case {
    pub case: &'static str,
    pub want: Value,
    pub name: &'static str,
    pub files: &'static [&'static str],
    pub picked_by: &'static str,
    pub kept: bool,
}

pub fn episodes(season: &str, runtime: Option<u32>) -> Value {
    json!({
        "kind": "tv_season", "show_name": "Show", "season": season,
        "episodes_needed": [{"season": season, "episode": "5", "runtime_minutes": runtime}],
    })
}

pub fn film(runtime: Option<u32>) -> Value {
    json!({"kind": "movie", "title": "Film", "year": 2024, "runtime_minutes": runtime})
}

/// Runs metadata extraction on a finished grab of the case's fixtures, and returns its outcome.
pub async fn extract(fx: &SabFixture, n: usize, c: &Case) -> Value {
    let pool = &fx.server.pool;
    let id = fx
        .download(
            &format!("nzo{n}"),
            "completed",
            snapshot(&fixture(c.files[0]).to_string_lossy()),
        )
        .await;
    let movie = c.want["kind"] == "movie";
    let files: Vec<Value> = c
        .files
        .iter()
        .enumerate()
        .map(|(i, file)| {
            json!({
                "id": Uuid::now_v7(),
                "absolute_path": fixture(file).to_string_lossy(),
                "relative_path": format!("{}{}.mkv", c.name, if i == 0 { String::new() } else { format!(".{i}") }),
                "size": 2_000_000_000_i64,
                "extension": "mkv",
            })
        })
        .collect();
    sqlx::query("UPDATE downloads SET files_json = $1, name = $2, media_kind = $3 WHERE id = $4")
        .bind(json!(files))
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
