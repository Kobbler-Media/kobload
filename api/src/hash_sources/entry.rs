//! What a release name says about a torrent, ready for the hash index.

use crate::parsing::{ParsedMedia, parse_release};
use crate::repositories::hash_index::{HashIndexEntry, derive_season_episodes_from_media};
use crate::watch::{ExternalIdSource, Release};

impl HashIndexEntry {
    pub fn named(info_hash: &str, title: &str, source: &str) -> Self {
        let as_tv = parse_release(title, "tv");
        let (season, episodes) = derive_season_episodes_from_media(&as_tv.media);
        let parsed = if season.is_some() {
            as_tv
        } else {
            parse_release(title, "movies")
        };
        let year = match &parsed.media {
            ParsedMedia::Movie(movie) => movie.year.and_then(|y| i16::try_from(y).ok()),
            _ => None,
        };
        Self {
            info_hash: info_hash.to_lowercase(),
            imdb_id: None,
            tmdb_id: None,
            original_title: title.to_string(),
            parsed_title: Some(parsed.title),
            year,
            quality: serde_json::to_value(&parsed.quality).ok(),
            size: None,
            magnet_url: None,
            source: source.to_string(),
            seeders: None,
            season,
            episodes,
        }
    }

    /// `None` for a release that isn't a torrent, or doesn't say which.
    pub fn of_release(release: &Release, source: &str) -> Option<Self> {
        let hash = match release.info_hash.as_deref() {
            Some(hash) if !hash.is_empty() => crate::info_hash::valid(hash)?,
            _ => crate::info_hash::from_magnet(release.magnet_url.as_deref()?)?,
        };
        let imdb = |id: &&crate::watch::ExternalId| matches!(id.source, ExternalIdSource::Imdb);
        Some(Self {
            imdb_id: release
                .external_ids
                .iter()
                .find(imdb)
                .and_then(|id| imdb_id(&id.id)),
            size: (release.size > 0).then_some(release.size),
            magnet_url: release.magnet_url.clone(),
            seeders: release.seeders,
            ..Self::named(&hash, &release.title, source)
        })
    }
}

/// Sites write them with and without the `tt`, and use zero for none.
pub fn imdb_id(raw: &str) -> Option<String> {
    let digits = raw.trim().trim_start_matches("tt");
    let real = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && digits.bytes().any(|b| b != b'0');
    real.then(|| format!("tt{digits:0>7}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_read_as_shows_or_films() {
        let hash = "A".repeat(40);
        let show = HashIndexEntry::named(&hash, "Night.Train.S02E03.1080p.WEB.x264-GRP", "t");
        assert_eq!(show.parsed_title.as_deref(), Some("Night Train"));
        assert_eq!((show.season, show.episodes), (Some(2), Some(vec![3])));
        assert_eq!(show.info_hash, "a".repeat(40));
        let film = HashIndexEntry::named(&hash, "Night Train (1998) [1080p] BluRay x265 -YTS", "t");
        assert_eq!(film.parsed_title.as_deref(), Some("Night Train"));
        assert_eq!((film.season, film.year), (None, Some(1998)));
    }

    #[test]
    fn imdb_ids_come_in_one_form() {
        for (raw, id) in [
            ("tt0944947", Some("tt0944947")),
            ("944947", Some("tt0944947")),
            ("13918446", Some("tt13918446")),
            ("0", None),
            ("", None),
            ("tt", None),
            ("x1", None),
        ] {
            assert_eq!(imdb_id(raw).as_deref(), id, "{raw}");
        }
    }
}
