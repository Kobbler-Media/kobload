//! Fakes are a few minutes of padding where a whole episode or film is listed. A video is
//! turned away only for playing a fraction of what it should: never for its size, and never
//! when its length cannot be read.

use nats_jobs::{MediaWant, StreamEpisode};

use crate::parsing::ParsedRelease;

/// Double episodes, split films and loose listings all play well over this share.
const SHORTEST_SHARE: f64 = 1.0 / 6.0;

/// Below these, a file claiming the resolution is small enough to be worth opening.
const SMALL_1080P_MBPS: f64 = 1.3;
const SMALL_720P_MBPS: f64 = 0.65;
/// Under this share of those, even the thriftiest whole rip is unlikely.
const IMPLAUSIBLE_SHARE: f64 = 0.5;
/// Only decides which files get opened when no length is listed.
const ASSUMED_MINUTES: u32 = 45;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expected {
    /// Specials run to any length, and other media has no listed one.
    Exempt,
    Minutes(u32),
    Unlisted,
}

impl Expected {
    fn listed(minutes: Option<u32>) -> Self {
        minutes
            .filter(|m| *m > 0)
            .map_or(Self::Unlisted, Self::Minutes)
    }

    pub fn for_stream(episode: Option<StreamEpisode>, runtime_minutes: Option<u32>) -> Self {
        if episode.is_some_and(|e| e.season == 0 || e.episode == 0) {
            return Self::Exempt;
        }
        Self::listed(runtime_minutes)
    }

    pub fn for_want(want: &MediaWant) -> Self {
        match want {
            MediaWant::Movie {
                runtime_minutes, ..
            } => Self::listed(*runtime_minutes),
            MediaWant::TvEpisode {
                season,
                episode,
                runtime_minutes,
                ..
            } => {
                if is_special(season) || is_zero(episode) {
                    Self::Exempt
                } else {
                    Self::listed(*runtime_minutes)
                }
            }
            MediaWant::TvSeason {
                season,
                episodes_needed,
                ..
            } => {
                if is_special(season) {
                    return Self::Exempt;
                }
                Self::listed(
                    episodes_needed
                        .iter()
                        .flatten()
                        .filter(|e| !is_zero(&e.episode))
                        .filter_map(|e| e.runtime_minutes)
                        .min(),
                )
            }
            _ => Self::Exempt,
        }
    }

    /// What a grabbed release should play, from the want it was grabbed for and the
    /// episodes its name gives.
    pub fn for_release(want: &MediaWant, release: &ParsedRelease) -> Self {
        let Some(tv) = release.media.as_tv() else {
            return Self::for_want(want);
        };
        if tv.season == Some(0) || tv.episodes.contains(&0) {
            return Self::Exempt;
        }
        let of_want = Self::for_want(want);
        let MediaWant::TvSeason {
            episodes_needed: Some(needed),
            ..
        } = want
        else {
            return of_want;
        };
        if of_want == Self::Exempt {
            return of_want;
        }
        needed
            .iter()
            .filter(|e| {
                e.episode
                    .trim()
                    .parse()
                    .is_ok_and(|n| tv.episodes.contains(&n))
            })
            .filter_map(|e| e.runtime_minutes.filter(|m| *m > 0))
            .min()
            .map_or(of_want, Self::Minutes)
    }

    /// The shortest this may play, in seconds. `unlisted_minutes` stands in when no length
    /// is listed.
    pub fn shortest_seconds(self, unlisted_minutes: u32) -> Option<f64> {
        match self {
            Self::Exempt => None,
            Self::Minutes(m) => Some(f64::from(m) * 60.0 * SHORTEST_SHARE),
            Self::Unlisted => Some(f64::from(unlisted_minutes) * 60.0),
        }
    }

    /// Why a video this long is not what was asked for, or `None` when it may be.
    pub fn too_short(self, seconds: f64, unlisted_minutes: u32) -> Option<String> {
        if seconds <= 0.0 || seconds >= self.shortest_seconds(unlisted_minutes)? {
            return None;
        }
        let plays = format!("{:.1} min", seconds / 60.0);
        Some(match self {
            Self::Minutes(m) => format!("it plays {plays} where {m} min is listed"),
            _ => format!("it plays {plays}, under the {unlisted_minutes} min minimum"),
        })
    }

    /// Whether a file is so small for what it claims to be that its length is worth
    /// reading. Good small rips land here too, and then pass on length.
    pub fn worth_opening(self, bytes: i64, height: Option<i32>) -> bool {
        let minutes = match self {
            Self::Exempt => return false,
            Self::Minutes(m) => m,
            Self::Unlisted => ASSUMED_MINUTES,
        };
        share_of_small(bytes, minutes, height).is_some_and(|share| share < 1.0)
    }

    /// Whether a release is too small to hold its listed length at the resolution it claims.
    /// Only good for ranking it lower: the length it plays is what proves a fake.
    pub fn implausibly_small(self, bytes: i64, height: Option<i32>) -> bool {
        let Self::Minutes(minutes) = self else {
            return false;
        };
        share_of_small(bytes, minutes, height).is_some_and(|share| share < IMPLAUSIBLE_SHARE)
    }
}

/// A file's bitrate against the one below which its resolution counts as small.
fn share_of_small(bytes: i64, minutes: u32, height: Option<i32>) -> Option<f64> {
    let small = match height? {
        h if h >= 1080 => SMALL_1080P_MBPS,
        h if h >= 720 => SMALL_720P_MBPS,
        _ => return None,
    };
    let mbps = bytes as f64 * 8.0 / (f64::from(minutes) * 60.0) / 1e6;
    (bytes > 0).then_some(mbps / small)
}

fn is_zero(identifier: &str) -> bool {
    identifier.trim().parse() == Ok(0)
}

fn is_special(season: &str) -> bool {
    is_zero(season) || season.trim().eq_ignore_ascii_case("specials")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parsing::parse_release;
    use serde_json::json;

    const MIN: f64 = 60.0;

    fn want(value: serde_json::Value) -> MediaWant {
        serde_json::from_value(value).unwrap()
    }

    fn season(season: &str, episodes: &[(&str, Option<u32>)]) -> MediaWant {
        let episodes: Vec<_> = episodes
            .iter()
            .map(|(n, runtime)| json!({"season": season, "episode": n, "runtime_minutes": runtime}))
            .collect();
        want(
            json!({"kind": "tv_season", "show_name": "Show", "season": season, "episodes_needed": episodes}),
        )
    }

    #[test]
    fn test_only_a_fraction_of_the_listed_length_is_too_short() {
        for (expected, minutes, short) in [
            (Expected::Minutes(48), 3.6, true),
            (Expected::Minutes(42), 2.8, true),
            (Expected::Minutes(165), 25.0, true),
            (Expected::Minutes(120), 60.0, false),
            (Expected::Minutes(30), 5.5, false),
            (Expected::Minutes(3), 3.0, false),
            (Expected::Unlisted, 4.9, true),
            (Expected::Unlisted, 5.0, false),
            (Expected::Exempt, 0.5, false),
            (Expected::Minutes(48), 0.0, false),
        ] {
            assert_eq!(
                expected.too_short(minutes * MIN, 5).is_some(),
                short,
                "{expected:?} {minutes}"
            );
        }
        assert_eq!(Expected::Unlisted.too_short(MIN, 0), None, "0 turns it off");
    }

    #[test]
    fn test_wants_give_their_listed_length_and_specials_none() {
        let episode = |s: &str, e: &str| {
            want(
                json!({"kind": "tv_episode", "show_name": "Show", "season": s, "episode": e, "runtime_minutes": 45}),
            )
        };
        for (want, expected) in [
            (episode("1", "5"), Expected::Minutes(45)),
            (episode("0", "5"), Expected::Exempt),
            (episode("Specials", "5"), Expected::Exempt),
            (episode("3", "0"), Expected::Exempt),
            (
                season("1", &[("0", Some(4)), ("1", Some(60)), ("2", Some(45))]),
                Expected::Minutes(45),
            ),
            (season("1", &[("1", None)]), Expected::Unlisted),
            (season("0", &[("1", Some(45))]), Expected::Exempt),
            (
                want(json!({"kind": "movie", "title": "Film", "runtime_minutes": 120})),
                Expected::Minutes(120),
            ),
            (
                want(json!({"kind": "movie", "title": "Film", "runtime_minutes": 0})),
                Expected::Unlisted,
            ),
            (
                want(json!({"kind": "book", "title": "Book"})),
                Expected::Exempt,
            ),
        ] {
            assert_eq!(Expected::for_want(&want), expected, "{want:?}");
        }
    }

    #[test]
    fn test_a_grab_is_held_to_the_episode_it_names() {
        let want = season("1", &[("0", Some(60)), ("1", Some(90)), ("2", Some(30))]);
        for (name, expected) in [
            ("Show.S01E01.1080p.WEB-DL.x264-GRP", Expected::Minutes(90)),
            ("Show.S01E02.1080p.WEB-DL.x264-GRP", Expected::Minutes(30)),
            ("Show.S01E00.1080p.WEB-DL.x264-GRP", Expected::Exempt),
            ("Show.S00E02.1080p.WEB-DL.x264-GRP", Expected::Exempt),
            ("Show.S01.1080p.WEB-DL.x264-GRP", Expected::Minutes(30)),
        ] {
            let release = parse_release(name, "tv");
            assert_eq!(Expected::for_release(&want, &release), expected, "{name}");
        }
    }

    #[test]
    fn test_only_small_hd_files_are_worth_opening() {
        const MB: i64 = 1_000_000;
        for (expected, size, height, opened) in [
            (Expected::Minutes(48), 289 * MB, Some(1080), true),
            (Expected::Minutes(165), 1514 * MB, Some(1080), true),
            (Expected::Minutes(45), 160 * MB, Some(720), true),
            (Expected::Minutes(45), 160 * MB, Some(480), false),
            (Expected::Minutes(45), 160 * MB, None, false),
            (Expected::Minutes(45), 900 * MB, Some(1080), false),
            (Expected::Unlisted, 213 * MB, Some(1080), true),
            (Expected::Exempt, 10 * MB, Some(1080), false),
        ] {
            assert_eq!(
                expected.worth_opening(size, height),
                opened,
                "{expected:?} {size} {height:?}"
            );
        }
    }
}
