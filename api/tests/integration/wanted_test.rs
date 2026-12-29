//! The Wanted list says in words what each want is and where it stands; a want can be loaded
//! by id, its check interval and improve window changed, and a blocked release unblocked.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::common::sport::motogp_race_want;
use crate::common::tv_watch::{TvWatch, episode_want};

async fn listed(tv: &TvWatch, id: Uuid) -> Value {
    let resp = tv.server.admin_client().get("/api/v1/watch?limit=50").await;
    resp.assert_ok();
    let body: Value = resp.json();
    body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id.to_string())
        .cloned()
        .unwrap_or_else(|| panic!("{id} not listed: {body}"))
}

async fn sql(tv: &TvWatch, query: &str, id: Uuid) {
    sqlx::query(sqlx::AssertSqlSafe(query.to_string()))
        .bind(id)
        .execute(&tv.server.pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn each_want_has_a_state_a_sentence_and_its_next_check() {
    let tv = TvWatch::start().await;
    let episode = tv.pattern(&episode_want("Stick", "2", "8", Some(1))).await;
    let race = tv.pattern(&motogp_race_want()).await;
    let future = tv
        .pattern(&episode_want("Later Show", "1", "1", None))
        .await;
    let paused = tv
        .pattern(&episode_want("Paused Show", "1", "1", None))
        .await;
    let have = tv.pattern(&episode_want("Held Show", "1", "2", None)).await;

    sql(&tv, "UPDATE watch_patterns SET last_backlog_search_at = NOW() - INTERVAL '1 hour', backlog_search_interval_hours = 6 WHERE id = $1", episode.id).await;
    sql(
        &tv,
        "UPDATE watch_patterns SET search_not_before = NOW() + INTERVAL '3 days' WHERE id = $1",
        future.id,
    )
    .await;
    sql(
        &tv,
        "UPDATE watch_patterns SET enabled = false WHERE id = $1",
        paused.id,
    )
    .await;
    sql(&tv, "INSERT INTO watch_matches (watch_pattern_id, release_guid, release_title, release_data, match_score, quality_score, matched_pattern, action, import_confirmed_at)
              VALUES ($1, 'g', 'Held.Show.S01E02.1080p.WEB-DL.x264-GRP', '{}', 0.9, 0.7, 'auto', 'downloaded', NOW())", have.id).await;
    sql(&tv, "UPDATE watch_patterns SET upgrade_allowed = true, upgrade_until = NOW() + INTERVAL '10 days' WHERE id = $1", have.id).await;

    let ep = listed(&tv, episode.id).await;
    assert_eq!(ep["title"], "Stick · S02E08");
    assert_eq!(ep["kind"], "tv");
    assert_eq!(ep["what"], "Episode");
    assert_eq!(ep["state"], "looking");
    assert_eq!(ep["pill"], json!({ "label": "Looking", "tone": "neutral" }));
    assert_eq!(ep["search_interval_hours"], 6);
    assert!(ep["last_checked_at"].is_string(), "{ep}");
    let next = time::OffsetDateTime::parse(
        ep["next_check_at"].as_str().unwrap(),
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap();
    let hours = (next - time::OffsetDateTime::now_utc()).whole_minutes();
    assert!(
        (290..=301).contains(&hours),
        "next check about 5 hours away: {ep}"
    );
    assert_eq!(
        ep["state_sentence"],
        "Looking. Next check in about 5 hours."
    );

    assert_eq!(listed(&tv, race.id).await["kind"], "sport");
    assert_eq!(listed(&tv, race.id).await["what"], "Race");
    let not_out = listed(&tv, future.id).await;
    assert_eq!(not_out["state"], "not_out", "{not_out}");
    assert!(
        not_out["state_sentence"]
            .as_str()
            .unwrap()
            .starts_with("Not out until")
    );
    assert_eq!(listed(&tv, paused.id).await["state"], "paused");
    let improving = listed(&tv, have.id).await;
    assert_eq!(improving["state"], "improving", "{improving}");
    assert_eq!(improving["have"], "1080p WEB-DL");
    assert!(
        improving["state_sentence"]
            .as_str()
            .unwrap()
            .starts_with("Have 1080p WEB-DL. Swapping it"),
        "{improving}"
    );
    tv.server.cleanup().await;
}

#[tokio::test]
async fn a_want_holding_a_release_says_what_it_waits_for() {
    let tv = TvWatch::start().await;
    let cases = [
        (
            "40 minutes",
            "Found one. Giving usenet about 40 minutes to turn up a copy before we take it.",
        ),
        (
            "3 hours",
            "Found one. Giving usenet about 3 hours to turn up a copy before we take it.",
        ),
        ("-1 minutes", "Found one. Taking it any minute."),
    ];
    for (wait, sentence) in cases {
        let held = tv.pattern(&episode_want("Held Show", "1", "3", None)).await;
        sql(&tv, &format!("INSERT INTO watch_matches (watch_pattern_id, release_guid, release_title, release_data, match_score, matched_pattern, action, held, hold_until)
                  VALUES ($1, 'h', 'Held.Show.S01E03.1080p.WEB-DL.x264-TOR', '{{}}', 0.9, 'auto', 'held', TRUE, NOW() + INTERVAL '{wait}')"), held.id).await;

        let item = listed(&tv, held.id).await;
        assert_eq!(item["state"], "holding", "{item}");
        assert_eq!(
            item["pill"],
            json!({ "label": "Found, waiting", "tone": "live" })
        );
        assert_eq!(item["state_sentence"], sentence);
    }
    tv.server.cleanup().await;
}

#[tokio::test]
async fn matches_across_wants_name_the_want_they_are_for() {
    let tv = TvWatch::start().await;
    let episode = tv.pattern(&episode_want("Stick", "2", "8", Some(1))).await;
    let race = tv.pattern(&motogp_race_want()).await;
    for id in [episode.id, race.id] {
        sql(&tv, "INSERT INTO watch_matches (watch_pattern_id, release_guid, release_title, release_data, match_score, matched_pattern, action)
                  VALUES ($1, 'g', 'Some.Release', '{}', 0.9, 'auto', 'downloaded')", id).await;
    }
    let resp = tv.server.admin_client().get("/api/v1/watch-matches").await;
    resp.assert_ok();
    let body: Value = resp.json();
    let title_for = |id: Uuid| {
        body["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["watch_pattern_id"] == id.to_string())
            .map(|m| m["want_title"].clone())
    };
    assert_eq!(
        title_for(episode.id),
        Some(json!("Stick · S02E08")),
        "{body}"
    );
    assert_eq!(
        title_for(race.id),
        Some(listed(&tv, race.id).await["title"].clone())
    );
    tv.server.cleanup().await;
}

#[tokio::test]
async fn a_want_loads_by_id_takes_new_timing_and_unblocks_a_release() {
    let tv = TvWatch::start().await;
    let pattern = tv.pattern(&episode_want("Stick", "2", "8", Some(1))).await;
    sql(&tv, r#"UPDATE watch_patterns SET excluded_releases = '[{"release_title": "Stick.S02E08.CAM-BAD"}, {"release_title": "Stick.S02E08.720p-OK"}]' WHERE id = $1"#, pattern.id).await;
    let client = tv.server.admin_client();

    let detail = client.get(&format!("/api/v1/watch/{}", pattern.id)).await;
    detail.assert_ok();
    let detail: Value = detail.json();
    assert_eq!(detail["pattern"]["title"], "Stick · S02E08");
    assert!(detail["matches"].is_array());
    assert_eq!(
        detail["pattern"]["excluded_releases"][0]["key"],
        "Stick.S02E08.CAM-BAD"
    );
    let missing = client
        .get(&format!("/api/v1/watch/{}", Uuid::new_v4()))
        .await;
    assert_eq!(missing.status, reqwest::StatusCode::NOT_FOUND);

    let resp = client
        .patch_json(
            &format!("/api/v1/watch/{}", pattern.id),
            &json!({ "upgrade_until": "2027-01-16T00:00:00Z", "search_interval_hours": 12 }),
        )
        .await;
    resp.assert_ok();
    let patched: Value = resp.json();
    assert_eq!(patched["search_interval_hours"], 12, "{patched}");
    assert_eq!(
        patched["upgrade_until"], "2027-01-16T00:00:00Z",
        "{patched}"
    );
    assert_eq!(patched["enabled"], true, "fields not sent are left alone");

    let resp = client
        .patch_json(
            &format!("/api/v1/watch/{}", pattern.id),
            &json!({ "upgrade_until": null, "search_interval_hours": null }),
        )
        .await;
    let cleared: Value = resp.json();
    assert_eq!(cleared["upgrade_until"], Value::Null, "{cleared}");
    assert_eq!(cleared["search_interval_hours"], Value::Null, "{cleared}");
    let bad = client
        .patch_json(
            &format!("/api/v1/watch/{}", pattern.id),
            &json!({ "search_interval_hours": 0 }),
        )
        .await;
    assert_eq!(bad.status, reqwest::StatusCode::BAD_REQUEST);

    let resp = client
        .post_json(
            &format!("/api/v1/watch/{}/unblock", pattern.id),
            &json!({ "key": "Stick.S02E08.CAM-BAD" }),
        )
        .await;
    resp.assert_ok();
    let unblocked: Value = resp.json();
    let left: Vec<&str> = unblocked["excluded_releases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["key"].as_str().unwrap())
        .collect();
    assert_eq!(left, ["Stick.S02E08.720p-OK"]);
    let again = client
        .post_json(
            &format!("/api/v1/watch/{}/unblock", pattern.id),
            &json!({ "key": "Stick.S02E08.CAM-BAD" }),
        )
        .await;
    assert_eq!(again.status, reqwest::StatusCode::NOT_FOUND);
    tv.server.cleanup().await;
}
