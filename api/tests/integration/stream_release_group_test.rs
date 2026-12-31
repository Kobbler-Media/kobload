//! Usenet and live site results are ranked by the same release group lists as indexed torrents.

use crate::common::TestServer;
use crate::common::tv_watch::{TvWatch, episode_want, torrent_release};
use crate::common::usenet::UsenetRig;
use kobload_api::repositories::trash_filters::{self, TrashFilterRow};
use nats_jobs::types::StreamOption;

async fn load_group_lists(server: &TestServer) {
    let row = |category: &str, group: &str, tier_bonus| TrashFilterRow {
        category: category.to_string(),
        spec_name: group.to_string(),
        filter_type: "release_group".to_string(),
        pattern: format!("^({group})$"),
        negate: false,
        required: false,
        tier_bonus,
    };
    let rows = [
        row("lq", "POOR", None),
        row("web_tier", "GOOD", Some(0.06)),
        row("obfuscated", "SCRAMBLED", None),
    ];
    trash_filters::replace_all(&server.pool, &rows)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO trash_filter_meta (key, value_at) VALUES ('last_fetched', NOW())
         ON CONFLICT (key) DO UPDATE SET value_at = NOW()",
    )
    .execute(&server.pool)
    .await
    .unwrap();
    let state = &server.app_state;
    state
        .trash_filters
        .ensure_loaded(&state.http_client, &server.pool)
        .await;
}

fn titles(show: &str) -> [String; 4] {
    let show = show.replace(' ', ".");
    [
        format!("{show}.S01E05.REPACK.1080p.WEB-DL.H.264-POOR"),
        format!("{show}.S01E05.1080p.WEB-DL.H.264-SCRAMBLED"),
        format!("{show}.S01E05.1080p.WEB-DL.H.264-PLAIN"),
        format!("{show}.S01E05.1080p.WEB-DL.H.264-GOOD"),
    ]
}

fn groups(options: &[StreamOption]) -> Vec<&str> {
    options
        .iter()
        .map(|o| o.release_title.rsplit('-').next().unwrap())
        .collect()
}

const BEST_FIRST: [&str; 4] = ["GOOD", "PLAIN", "SCRAMBLED", "POOR"];

#[tokio::test]
async fn usenet_releases_rank_by_group_and_none_is_hidden() {
    let rig = UsenetRig::start().await;
    load_group_lists(&rig.tv.server).await;
    let show = "Grouped Usenet Show";
    let releases = titles(show).iter().map(|t| rig.nzb(t, t)).collect();
    rig.tv.indexer.set_search_results(releases);

    let options = rig.options(show, "5").await;

    assert_eq!(groups(&options), BEST_FIRST, "{options:#?}");
    rig.tv.server.cleanup().await;
}

#[tokio::test]
async fn live_site_torrents_rank_by_group_and_none_is_hidden() {
    let tv = TvWatch::start().await;
    load_group_lists(&tv.server).await;
    let show = "Grouped Torrent Show";
    let releases = titles(show)
        .iter()
        .zip('a'..)
        .map(|(t, c)| torrent_release(t, t, c))
        .collect();
    tv.indexer.set_search_results(releases);

    let options = tv.stream_options(&episode_want(show, "1", "5", None)).await;

    assert_eq!(groups(&options), BEST_FIRST, "{options:#?}");
    tv.server.cleanup().await;
}
