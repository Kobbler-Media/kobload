//! Every path that chooses between releases must choose the same one: one score, then the
//! preferred protocol.

use serde_json::{Value, json};
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::common::entry_points::{Grabber, grab_among, searched_in_order, torrent};
use crate::common::tv_watch::{TvWatch, episode_want, usenet_release};

const SHOW: &str = "Kitsune Days";

async fn default_to_english(tv: &TvWatch) {
    sqlx::query(
        "INSERT INTO quality_profiles (id, name, media_kind, preferred_languages, rejected_sources,
                                       is_default)
         VALUES (gen_random_uuid(), 'English only', 'tv', ARRAY['english'], ARRAY['cam'], TRUE)",
    )
    .execute(&tv.server.pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn every_path_prefers_an_untagged_release_to_a_mixed_language_one() {
    // A show each: stream searches share an in-process result cache.
    for (show, tag) in [
        ("Kitsune Nights", "iTA.ENG"),
        ("Kitsune Mornings", "NORDiC.ENG"),
    ] {
        let tv = TvWatch::start().await;
        default_to_english(&tv).await;
        let want = episode_want(show, "1", "13", None);
        let name = show.replace(' ', ".");
        let mixed = format!("{name}.S01E13.{tag}.1080p.WEB.x264-AAA");
        let untagged = format!("{name}.S01E13.1080p.WEB.x264-BBB");
        let releases = [&mixed, &untagged].map(|t| usenet_release(t, t));
        for grabber in Grabber::ALL {
            assert_eq!(
                grab_among(&tv, grabber, &want, &releases).await,
                [untagged.as_str()],
                "{} offered {mixed}",
                grabber.name()
            );
        }
        // No provider here takes usenet, so a stream option has to be a torrent.
        tv.indexer
            .set_search_results(vec![torrent(&mixed, 'a'), torrent(&untagged, 'b')]);
        for (path, titles) in searched_in_order(&tv, &want).await {
            assert_eq!(titles, [untagged.as_str(), mixed.as_str()], "{path}");
        }
        tv.server.cleanup().await;
    }
}

#[tokio::test]
async fn every_download_path_prefers_the_preferred_protocol() {
    let tv = TvWatch::start().await;
    let want = episode_want(SHOW, "1", "13", None);
    let usenet = "Kitsune.Days.S01E13.720p.WEB.x264-NZB";
    let better_torrent = "Kitsune.Days.S01E13.1080p.BluRay.x265-TOR";
    let releases = [torrent(better_torrent, 'a'), usenet_release(usenet, usenet)];
    for grabber in Grabber::ALL {
        assert_eq!(
            grab_among(&tv, grabber, &want, &releases).await,
            [usenet],
            "{}",
            grabber.name()
        );
    }

    tv.indexer.set_search_results(releases.to_vec());
    for (path, titles) in searched_in_order(&tv, &want).await {
        if path != "stream" {
            assert_eq!(titles, [usenet, better_torrent], "{path}");
        }
    }
    for request in [
        json!({ "patterns": [], "media_want": want }),
        json!({ "patterns": ["Kitsune Days S01E13"] }),
    ] {
        let mut request = request;
        for (key, value) in [
            ("media_type", json!("tv")),
            ("min_score", json!(0.5)),
            ("auto_download", json!(true)),
            ("callback_url", json!("http://localhost:1111/callback")),
        ] {
            request[key] = value;
        }
        let response = tv
            .server
            .admin_client()
            .post_json("/api/v1/search-and-download", &request)
            .await;
        response.assert_ok();
        let body: Value = response.json();
        assert_eq!(body["selected_release"]["title"], usenet, "{request}");
    }
    tv.server.cleanup().await;
}

/// The wanted name is the wanted name: nothing in it says what language, source or edition a
/// release is.
#[tokio::test]
async fn every_path_reads_quality_outside_the_wanted_name() {
    let cases: [(&str, Option<&str>, &str, bool); 7] = [
        (
            "The French Dispatch",
            None,
            "The.French.Dispatch.S01E13.1080p.WEB.x264-AAA",
            true,
        ),
        (
            "The Italian Job",
            None,
            "The Italian Job 2026 S01E13 1080p WEB x264-AAA",
            true,
        ),
        (
            "Kitsune Days",
            Some("The German Doctor"),
            "Kitsune.Days.S01E13.The.German.Doctor.1080p.WEB.x264-AAA",
            true,
        ),
        (
            "Kitsune Cam",
            None,
            "Kitsune.Cam.S01E13.1080p.WEB.x264-AAA",
            true,
        ),
        (
            "The French Exit",
            None,
            "The.French.Exit.S01E13.FRENCH.1080p.WEB.x264-AAA",
            false,
        ),
        (
            "The French Connection",
            None,
            "The.French.Connection.FRENCH.S01E13.1080p.WEB.x264-AAA",
            false,
        ),
        (
            "Kitsune Night Cam",
            None,
            "Kitsune.Night.Cam.S01E13.1080p.CAM.x264-AAA",
            false,
        ),
    ];
    // A show each: stream searches share an in-process result cache.
    for (show, episode, title, accepted) in cases {
        let tv = TvWatch::start().await;
        default_to_english(&tv).await;
        let mut want = episode_want(show, "1", "13", None);
        if let nats_jobs::MediaWant::TvEpisode { episode_title, .. } = &mut want {
            *episode_title = episode.map(str::to_string);
        }
        let want_titles: &[&str] = if accepted { &[title] } else { &[] };
        for grabber in Grabber::ALL {
            let grabbed = grab_among(&tv, grabber, &want, &[usenet_release(title, title)]).await;
            assert_eq!(grabbed, want_titles, "{}: {title}", grabber.name());
        }
        tv.indexer.set_search_results(vec![torrent(title, 'a')]);
        for (path, titles) in searched_in_order(&tv, &want).await {
            assert_eq!(titles, want_titles, "{path}: {title}");
        }
        tv.server.cleanup().await;
    }
}

#[tokio::test]
async fn every_path_uses_the_wants_own_profile_and_overrides() {
    let tv = TvWatch::start().await;
    default_to_english(&tv).await;
    let italian: Uuid = sqlx::query_scalar(
        "INSERT INTO quality_profiles (id, name, media_kind, preferred_languages)
         VALUES (gen_random_uuid(), 'Italian', 'tv', ARRAY['italian']) RETURNING id",
    )
    .fetch_one(&tv.server.pool)
    .await
    .unwrap();
    let with = |profile: Option<Uuid>, overrides: Option<nats_jobs::QualityOverrides>| {
        let mut want = episode_want("Kitsune Evenings", "1", "13", None);
        if let nats_jobs::MediaWant::TvEpisode {
            quality_profile_id,
            quality_overrides,
            ..
        } = &mut want
        {
            *quality_profile_id = profile;
            *quality_overrides = overrides;
        }
        want
    };
    let any_language = nats_jobs::QualityOverrides {
        preferred_languages: Some(vec![]),
        ..Default::default()
    };
    let release = "Kitsune.Evenings.S01E13.iTA.1080p.WEB.x264-AAA";
    for (want, accepted) in [
        (with(None, None), false),
        (with(Some(italian), None), true),
        (with(None, Some(any_language)), true),
    ] {
        let want_titles: &[&str] = if accepted { &[release] } else { &[] };
        for grabber in Grabber::ALL {
            assert_eq!(
                grab_among(&tv, grabber, &want, &[usenet_release(release, release)]).await,
                want_titles,
                "{} with {want:?}",
                grabber.name()
            );
        }
        tv.indexer.set_search_results(vec![torrent(release, 'a')]);
        for (path, titles) in searched_in_order(&tv, &want).await {
            assert_eq!(titles, want_titles, "{path} with {want:?}");
        }
    }
    tv.server.cleanup().await;
}

#[tokio::test]
async fn a_season_episode_below_target_waits_an_hour() {
    let tv = TvWatch::start().await;
    sqlx::query(
        "INSERT INTO quality_profiles (id, name, media_kind, max_resolution, is_default)
         VALUES (gen_random_uuid(), '1080p', 'tv', '1080p', TRUE)",
    )
    .execute(&tv.server.pool)
    .await
    .unwrap();
    let want: nats_jobs::MediaWant = serde_json::from_value(json!({
        "kind": "tv_season",
        "show_name": "Kitsune Afternoons",
        "season": "1",
        "episodes_needed": [{ "episode": "13", "season": "1" }],
    }))
    .unwrap();
    for (title, age_minutes, grabbed) in [
        ("Kitsune.Afternoons.S01E13.720p.WEB.x264-AAA", 45, false),
        ("Kitsune.Afternoons.S01E13.720p.WEB.x264-AAA", 75, true),
        ("Kitsune.Afternoons.S01E13.1080p.WEB.x264-AAA", 1, true),
    ] {
        let mut release = usenet_release(title, title);
        release.publish_date = (OffsetDateTime::now_utc() - Duration::minutes(age_minutes))
            .format(&Rfc3339)
            .unwrap();
        for grabber in [Grabber::Rss, Grabber::Backlog, Grabber::WantRoute] {
            let want_titles: &[&str] = if grabbed { &[title] } else { &[] };
            assert_eq!(
                grab_among(&tv, grabber, &want, std::slice::from_ref(&release)).await,
                want_titles,
                "{}: {title} published {age_minutes} minutes ago",
                grabber.name()
            );
        }
    }
    tv.server.cleanup().await;
}
