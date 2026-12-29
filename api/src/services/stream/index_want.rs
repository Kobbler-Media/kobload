//! What to look for in the hash index: an IMDb id, and the names for rows that carry none.

use nats_jobs::MediaWant;

use super::service::media_want_title;
use crate::media::strip_diacritics;
use crate::repositories::hash_index::IndexWant;
use crate::scene_titles::alternate_titles_of;

pub fn index_want(imdb_id: &str, media_want: &MediaWant) -> IndexWant {
    let (season, episode, year) = match media_want {
        MediaWant::TvEpisode {
            season,
            episode,
            year,
            ..
        } => (season.parse().ok(), episode.parse().ok(), *year),
        MediaWant::TvSeason { season, year, .. } => (season.parse().ok(), None, *year),
        MediaWant::Movie { year, .. } => (None, None, *year),
        _ => (None, None, None),
    };
    let own = media_want_title(media_want);
    let names = std::iter::once(&own).chain(alternate_titles_of(media_want));
    let mut titles: Vec<String> = names.flat_map(|name| spellings(name, year)).collect();
    titles.sort_unstable();
    titles.dedup();
    IndexWant {
        imdb_id: imdb_id.to_string(),
        titles,
        year: year.and_then(|y| i16::try_from(y).ok()),
        season,
        episode,
    }
}

/// Case and punctuation don't matter to the index.
fn spellings(name: &str, year: Option<u32>) -> Vec<String> {
    let plain = strip_diacritics(name);
    let mut all = vec![name.to_string(), name.replace('&', " and "), plain.clone()];
    all.push(plain.replace('&', " and "));
    if let Some(year) = year {
        let dated: Vec<String> = all.iter().map(|name| format!("{name} {year}")).collect();
        all.extend(dated);
    }
    all
}
