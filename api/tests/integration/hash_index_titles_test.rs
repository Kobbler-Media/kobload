//! Most of the hash index has no IMDb id, so those rows are found by name.

use kobload_api::repositories::hash_index::{self, HashIndexEntry, IndexWant};

use crate::common::TestServer;
use crate::common::stream_fixtures::hash;
use crate::common::tv_watch::{TvWatch, episode_want};

async fn seed(pool: &sqlx::PgPool, titles: &[&str]) {
    let entries: Vec<HashIndexEntry> = titles
        .iter()
        .zip('g'..)
        .map(|(title, c)| HashIndexEntry {
            size: Some(2_000_000_000),
            seeders: Some(50),
            ..HashIndexEntry::named(&hash(c), title, "dht")
        })
        .collect();
    hash_index::upsert_batch(pool, &entries).await.unwrap();
}

#[tokio::test]
async fn rows_without_an_imdb_id_are_found_by_any_of_the_names() {
    let server = TestServer::start().await;
    seed(
        &server.pool,
        &[
            "Law & Order S02E03 1080p WEB-DL x264-A",
            "[ www.Site.com ] - Law.and.Order.S02E03.720p.HDTV.x264-B",
            "Law and Order 1990 S02E03 1080p WEB-DL x264-C",
            "Law and Order S02 1080p WEB-DL x264-PACK",
            "Law and Order S02E04 1080p WEB-DL x264-D",
            "Law and Order Special Unit S02E03 1080p WEB-DL x264-E",
            "Amelie 2001 1080p BluRay x264-F",
            "Amelie 2015 1080p BluRay x264-G",
            "Amelie 1080p BluRay x264-H",
        ],
    )
    .await;
    let film = ["Amélie", "Amelie"];
    let show = ["Law & Order", "Law and Order", "Law and Order 1990"];
    for (name, titles, year, season, episode, found) in [
        ("episode", &show[..], Some(1990), Some(2), Some(3), "ABC"),
        ("season", &show[..], None, Some(2), None, "ABCDPACK"),
        ("film", &film[..], Some(2001), None, None, "F"),
        (
            "a name of only symbols",
            &["???"][..],
            None,
            Some(2),
            Some(3),
            "",
        ),
    ] {
        let want = IndexWant {
            imdb_id: "tt0000001".to_string(),
            titles: titles.iter().map(|t| t.to_string()).collect(),
            year,
            season,
            episode,
        };
        let rows = hash_index::search_with_files(&server.pool, &want)
            .await
            .unwrap();
        let mut groups: Vec<&str> = rows
            .iter()
            .filter_map(|r| r.original_title.rsplit('-').next())
            .collect();
        groups.sort_unstable();
        assert_eq!(groups.concat(), found, "{name}");
    }
    server.cleanup().await;
}

#[tokio::test]
async fn a_stream_search_offers_rows_that_have_no_imdb_id() {
    let tv = TvWatch::start().await;
    let title = "Pokémon Tales S01E05 1080p WEB-DL x264-GRP";
    seed(
        &tv.server.pool,
        &["Pokemon Tales S01E05 1080p WEB-DL x264-GRP"],
    )
    .await;
    let mut want = episode_want("Pokémon Tales", "1", "5", None);
    if let nats_jobs::MediaWant::TvEpisode { identifiers, .. } = &mut want {
        *identifiers = Some(nats_jobs::TvIdentifiers {
            imdb_id: Some("tt7654321".to_string()),
            tmdb_id: None,
            tvdb_id: None,
            tvmaze_id: None,
        });
    }
    let offered = tv.stream_titles(&want).await;
    assert_eq!(offered, [title.replace('é', "e")]);
    assert_eq!(tv.indexer.searches(), 0, "the index was enough");
    tv.server.cleanup().await;
}
