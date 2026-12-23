//! A profile's preferred size: a release near it wins, and when none is, the smallest does.

use nats_jobs::{MediaWant, ParsedQuality, QualityOverrides};
use serde::Serialize;

use crate::media::media_quality_overrides;
use crate::parsing::{ParsedMedia, ParsedRelease, parse_release};
use crate::quality::{parse_resolution, resolution_tier};
use crate::repositories::quality_profiles::QualityProfileRow;

const DEFAULT_MOVIE_MINUTES: u32 = 120;
const DEFAULT_EPISODE_MINUTES: u32 = 45;

/// Sizes are rounded and carry extras, so this much over still counts as fitting.
const SLACK: f64 = 1.1;
/// The same when the length is a guess.
const UNSURE_SLACK: f64 = 1.5;
/// More than any mix of source, codec and audio preferences adds up to in practice.
const OVER_PENALTY: f64 = 0.5;
/// Worth about 2.2 times the target: up to there the wanted resolution beats a lower one
/// that fits, past it the lower one wins.
const LOWER_PICTURE_PENALTY: f64 = 1.5;
/// One more doubling: a double-length finale listed at the usual length makes every copy
/// look twice too big, which must not cost it the wanted resolution.
const UNSURE_LOWER_PICTURE_PENALTY: f64 = LOWER_PICTURE_PENALTY + 1.0;

/// How much video a release or file holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Length {
    minutes: u32,
    /// Films are listed one by one. Episodes often carry the show's usual length, and a file
    /// can hold more than its name says.
    sure: bool,
}

impl Length {
    fn guess(minutes: u32) -> Self {
        Self {
            minutes,
            sure: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct SizeFit {
    pub score: f64,
    pub over: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct SizeTarget {
    gb_per_hour: f64,
    wanted_tier: Option<u8>,
}

impl SizeTarget {
    pub fn new(
        profile: Option<&QualityProfileRow>,
        overrides: Option<&QualityOverrides>,
    ) -> Option<Self> {
        let profile = profile?;
        Some(Self {
            gb_per_hour: profile.target_gb_per_hour?,
            wanted_tier: overrides
                .and_then(|o| o.max_resolution.as_deref())
                .or(profile.max_resolution.as_deref())
                .and_then(parse_resolution)
                .map(resolution_tier),
        })
    }

    pub fn for_want(profile: Option<&QualityProfileRow>, want: Option<&MediaWant>) -> Option<Self> {
        Self::new(profile, want.and_then(media_quality_overrides))
    }

    pub fn fit(&self, quality: &ParsedQuality, size: i64, length: Option<Length>) -> SizeFit {
        let mut fit = length.map_or_else(SizeFit::default, |l| self.fit_size(size, l));
        let tier = quality
            .resolution
            .as_deref()
            .and_then(parse_resolution)
            .map(resolution_tier);
        if let (Some(wanted), Some(tier)) = (self.wanted_tier, tier)
            && tier < wanted
        {
            fit.score -= if length.is_some_and(|l| l.sure) {
                LOWER_PICTURE_PENALTY
            } else {
                UNSURE_LOWER_PICTURE_PENALTY
            };
        }
        fit
    }

    pub fn fit_size(&self, size: i64, length: Length) -> SizeFit {
        if size <= 0 || length.minutes == 0 {
            return SizeFit::default();
        }
        let target = self.gb_per_hour * 1e9 * f64::from(length.minutes) / 60.0;
        let ratio = size as f64 / target;
        let slack = if length.sure { SLACK } else { UNSURE_SLACK };
        if ratio > slack {
            SizeFit {
                score: -(OVER_PENALTY + ratio.log2()),
                over: true,
            }
        } else {
            SizeFit {
                score: -(0.1 * ratio.log2().abs()).min(0.3),
                over: false,
            }
        }
    }
}

/// None when the name doesn't say how much of a season the release covers.
pub fn release_length(want: &MediaWant, parsed: &ParsedRelease) -> Option<Length> {
    match (want, &parsed.media) {
        (
            MediaWant::Movie {
                runtime_minutes, ..
            },
            _,
        ) => Some(match listed(*runtime_minutes) {
            Some(minutes) => Length {
                minutes,
                sure: true,
            },
            None => Length::guess(DEFAULT_MOVIE_MINUTES),
        }),
        (MediaWant::TvEpisode { .. }, ParsedMedia::Tv(tv)) if !tv.is_pack => {
            episodes_length(want, tv.episodes.len())
        }
        (
            MediaWant::TvSeason {
                episodes_needed,
                total_episodes,
                ..
            },
            ParsedMedia::Tv(tv),
        ) => {
            let known: Vec<u32> = episodes_needed
                .iter()
                .flatten()
                .filter_map(|e| listed(e.runtime_minutes))
                .collect();
            let average = match u32::try_from(known.len()) {
                Ok(n) if n > 0 => known.iter().sum::<u32>() / n,
                _ => DEFAULT_EPISODE_MINUTES,
            };
            if tv.is_pack {
                return Some(Length::guess((*total_episodes)? * average));
            }
            let minutes_of = |number: &u32| {
                episodes_needed
                    .iter()
                    .flatten()
                    .find(|e| e.episode.parse() == Ok(*number))
                    .and_then(|e| listed(e.runtime_minutes))
                    .unwrap_or(average)
            };
            (!tv.episodes.is_empty())
                .then(|| Length::guess(tv.episodes.iter().map(minutes_of).sum()))
        }
        _ => None,
    }
}

/// Length of the file holding a wanted episode, which can hold its neighbours too.
pub fn episode_file_length(want: &MediaWant, path: &str) -> Option<Length> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let episodes = match parse_release(name, "tv").media {
        ParsedMedia::Tv(tv) => tv.episodes.len(),
        _ => 1,
    };
    episodes_length(want, episodes)
}

fn episodes_length(want: &MediaWant, episodes: usize) -> Option<Length> {
    let MediaWant::TvEpisode {
        runtime_minutes, ..
    } = want
    else {
        return None;
    };
    let each = listed(*runtime_minutes).unwrap_or(DEFAULT_EPISODE_MINUTES);
    Some(Length::guess(each * u32::try_from(episodes.max(1)).ok()?))
}

/// Metadata sources write an unknown length as zero.
fn listed(minutes: Option<u32>) -> Option<u32> {
    minutes.filter(|m| *m > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quality::parse_quality;
    use serde_json::json;

    const GB: f64 = 1e9;

    fn target() -> SizeTarget {
        SizeTarget {
            gb_per_hour: 3.0,
            wanted_tier: Some(2),
        }
    }

    /// Two hours at 3 GB an hour, so 6 GB.
    fn score(resolution: &str, gb: f64, sure: bool) -> f64 {
        let quality = parse_quality(&format!("Film.2026.{resolution}.WEB.x264-AAA"));
        let length = Length { minutes: 120, sure };
        target().fit(&quality, (gb * GB) as i64, Some(length)).score
    }

    #[test]
    fn prefers_what_fits_then_the_smallest() {
        let better_to_worse = [
            (true, ("1080p", 6.0), ("1080p", 3.0)),
            (true, ("1080p", 2.0), ("1080p", 7.0)),
            (true, ("1080p", 8.0), ("1080p", 13.0)),
            (true, ("1080p", 6.0), ("720p", 6.0)),
            (true, ("1080p", 11.0), ("720p", 3.0)),
            (true, ("720p", 5.0), ("1080p", 20.0)),
            (false, ("1080p", 6.0), ("1080p", 8.5)),
            (false, ("1080p", 12.0), ("1080p", 20.0)),
            (false, ("1080p", 20.0), ("720p", 5.0)),
            (false, ("720p", 5.0), ("1080p", 40.0)),
        ];
        for (sure, better, worse) in better_to_worse {
            assert!(
                score(better.0, better.1, sure) > score(worse.0, worse.1, sure),
                "{better:?} over {worse:?}, sure {sure}"
            );
        }
        for (sure, gb, over) in [
            (true, 6.5, false),
            (true, 6.7, true),
            (false, 8.5, false),
            (false, 9.5, true),
        ] {
            let length = Length { minutes: 120, sure };
            let fit = target().fit_size((gb * GB) as i64, length);
            assert_eq!(fit.over, over, "{gb} GB, sure {sure}");
        }
    }

    #[test]
    fn a_file_in_a_pack_counts_every_episode_it_holds() {
        let want: MediaWant = serde_json::from_value(json!({
            "kind": "tv_episode", "show_name": "Show", "season": "1", "episode": "1",
            "runtime_minutes": 30,
        }))
        .unwrap();
        for (path, minutes) in [
            ("Show.S01/Show.S01E01.mkv", 30),
            ("Show.S01/Show.S01E01E02.mkv", 60),
            ("Show.S01/01.mkv", 30),
        ] {
            let length = episode_file_length(&want, path);
            assert_eq!(length, Some(Length::guess(minutes)), "{path}");
        }
    }

    #[test]
    fn knows_how_long_a_release_runs() {
        let movie = json!({ "kind": "movie", "title": "Film", "runtime_minutes": 95 });
        let unlisted = json!({ "kind": "movie", "title": "Film", "runtime_minutes": 0 });
        let episode = json!({
            "kind": "tv_episode", "show_name": "Show", "season": "1", "episode": "1",
            "runtime_minutes": 30,
        });
        let season = json!({
            "kind": "tv_season", "show_name": "Show", "season": "1", "total_episodes": 10,
            "episodes_needed": [
                { "season": "1", "episode": "1", "runtime_minutes": 60 },
                { "season": "1", "episode": "2", "runtime_minutes": 40 },
                { "season": "1", "episode": "3" },
            ],
        });
        let cases = [
            (&movie, "Film.2026.1080p.WEB-AAA", Some(95)),
            (&unlisted, "Film.2026.1080p.WEB-AAA", Some(120)),
            (&episode, "Show.S01E01.1080p.WEB-AAA", Some(30)),
            (&episode, "Show.S01E01E02.1080p.WEB-AAA", Some(60)),
            (&episode, "Show.S01.1080p.WEB-AAA", None),
            (&season, "Show.S01E01.1080p.WEB-AAA", Some(60)),
            (&season, "Show.S01E03.1080p.WEB-AAA", Some(50)),
            (&season, "Show.S01E01E02.1080p.WEB-AAA", Some(100)),
            (&season, "Show.S01.1080p.WEB-AAA", Some(500)),
        ];
        for (want, title, expected) in cases {
            let want: MediaWant = serde_json::from_value(want.clone()).unwrap();
            let parsed = parse_release(title, crate::media::parse_media_kind(&want));
            let minutes = release_length(&want, &parsed).map(|l| l.minutes);
            assert_eq!(minutes, expected, "{title}");
        }
    }
}
