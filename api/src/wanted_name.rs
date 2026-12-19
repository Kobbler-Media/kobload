//! A wanted title is not release metadata: "The French Dispatch" is not a French release and
//! "Cam" is not a cam. Quality, language and filter words are read outside it.

use std::borrow::Cow;
use std::ops::Range;

use nats_jobs::MediaWant;

use crate::language::is_anchor;
use crate::media::{media_quality_overrides, strip_diacritics};
use crate::quality::{QualityScore, parse_quality, score_quality_parsed};
use crate::repositories::quality_profiles::QualityProfileRow;
use crate::trash_filters::TrashFilterSet;

const PLACEHOLDER: &str = "Title";
const ARTICLES: &[&str] = &["the", "a", "an"];

/// `title` with the wanted name (and episode title) replaced by a placeholder word, or as it
/// was when it does not carry them. `aliases` are names beyond the want's own.
pub fn outside_wanted_name<'t>(
    title: &'t str,
    want: Option<&MediaWant>,
    aliases: &[String],
) -> Cow<'t, str> {
    let Some((name, alternates, episode_title)) = want.and_then(names) else {
        return Cow::Borrowed(title);
    };
    let tokens = tokens(title);
    // The main name first: an alias may be it with a language behind ("Show French"), and
    // that is how a dub is named.
    let found = find_name(&tokens, name).or_else(|| {
        alternates
            .iter()
            .chain(aliases)
            .filter_map(|alias| find_name(&tokens, alias))
            .max_by_key(|span| span.len())
    });
    // A lone word ("French") is as likely to be the tag as the episode.
    let episode = episode_title
        .filter(|t| words(t).len() > 1)
        .and_then(|t| find(&tokens, &words(t)))
        .filter(|e| found.as_ref().is_none_or(|n| n.end <= e.start));
    let mut out = Cow::Borrowed(title);
    for span in [episode, found].into_iter().flatten() {
        out.to_mut().replace_range(span, PLACEHOLDER);
    }
    out
}

/// [`crate::quality::score_quality`] for a release of `want`: read outside its name, with its
/// overrides.
pub fn score_quality_for_want(
    title: &str,
    want: Option<&MediaWant>,
    aliases: &[String],
    profile: Option<&QualityProfileRow>,
    trash_filters: Option<&TrashFilterSet>,
) -> QualityScore {
    let title = outside_wanted_name(title, want, aliases);
    score_quality_parsed(
        &title,
        parse_quality(&title),
        profile,
        want.and_then(media_quality_overrides),
        trash_filters,
        |filters, group| filters.check_blocklist(&title, group).map(String::from),
    )
}

type Names<'w> = (&'w str, &'w [String], Option<&'w str>);

fn names(want: &MediaWant) -> Option<Names<'_>> {
    match want {
        MediaWant::Movie {
            title,
            alternate_titles,
            ..
        } => Some((title, alternate_titles.as_deref().unwrap_or_default(), None)),
        MediaWant::TvSeason {
            show_name,
            alternate_titles,
            ..
        } => Some((
            show_name,
            alternate_titles.as_deref().unwrap_or_default(),
            None,
        )),
        MediaWant::TvEpisode {
            show_name,
            alternate_titles,
            episode_title,
            ..
        } => Some((
            show_name,
            alternate_titles.as_deref().unwrap_or_default(),
            episode_title.as_deref(),
        )),
        _ => None,
    }
}

struct Token {
    text: String,
    span: Range<usize>,
}

fn tokens(title: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in title.char_indices().chain([(title.len(), ' ')]) {
        match (c.is_alphanumeric(), start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push(Token {
                    text: fold(&title[s..i]),
                    span: s..i,
                });
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// Releases write "&" as "and", as nothing, or as itself.
fn fold(word: &str) -> String {
    let word = strip_diacritics(word).to_lowercase();
    if word == "and" { String::new() } else { word }
}

fn words(name: &str) -> Vec<String> {
    tokens(name)
        .into_iter()
        .map(|t| t.text)
        .filter(|w| !w.is_empty())
        .collect()
}

fn find_name(tokens: &[Token], name: &str) -> Option<Range<usize>> {
    let end = tokens
        .iter()
        .position(|t| is_anchor(&t.text))
        .unwrap_or(tokens.len());
    let words = words(name);
    // The name may itself hold what looks like a year, so only its start is bounded.
    let leads = |span: &Range<usize>| {
        tokens
            .iter()
            .position(|t| t.span.start == span.start)
            .is_some_and(|i| i <= end)
    };
    let bare = match words.split_first() {
        Some((first, rest)) if ARTICLES.contains(&first.as_str()) && !rest.is_empty() => rest,
        _ => &[],
    };
    [words.as_slice(), bare]
        .into_iter()
        .filter_map(|w| find(tokens, w))
        .find(leads)
}

/// The first run of tokens spelling `words`, wherever the breaks fall: "Ocean's", "Ocean.s"
/// and "Oceans" are one name.
fn find(tokens: &[Token], words: &[String]) -> Option<Range<usize>> {
    let wanted = words.concat();
    if wanted.is_empty() {
        return None;
    }
    (0..tokens.len())
        .filter(|&i| !tokens[i].text.is_empty())
        .find_map(|i| {
            let mut rest = wanted.as_str();
            for token in &tokens[i..] {
                rest = rest.strip_prefix(token.text.as_str())?;
                if rest.is_empty() {
                    return Some(tokens[i].span.start..token.span.end);
                }
            }
            None
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movie(title: &str, alternates: &[&str]) -> MediaWant {
        MediaWant::Movie {
            home_release_date: None,
            runtime_minutes: None,
            title: title.to_string(),
            year: None,
            release_date: None,
            identifiers: None,
            alternate_titles: Some(alternates.iter().map(|t| t.to_string()).collect()),
            quality_profile_id: None,
            quality_overrides: None,
            in_library: None,
            library_video_height: None,
        }
    }

    #[test]
    fn replaces_only_the_wanted_name() {
        let cases: &[(&str, &[&str], &str, &str)] = &[
            (
                "The French Dispatch",
                &[],
                "The.French.Dispatch.2021.FRENCH.1080p-G",
                "Title.2021.FRENCH.1080p-G",
            ),
            (
                "The French Dispatch",
                &[],
                "www.Site.org - French Dispatch 2021 1080p-G",
                "www.Site.org - Title 2021 1080p-G",
            ),
            ("Cam", &[], "Cam.2018.CAM.x264-G", "Title.2018.CAM.x264-G"),
            (
                "Dual",
                &[],
                "Dual.2022.DUAL.1080p-G",
                "Title.2022.DUAL.1080p-G",
            ),
            (
                "Dual",
                &[],
                "Other.2022.DUAL.1080p-G",
                "Other.2022.DUAL.1080p-G",
            ),
            (
                "Blade Runner 2049",
                &[],
                "Blade.Runner.2049.2017.1080p-G",
                "Title.2017.1080p-G",
            ),
            ("2012", &[], "2012.2009.1080p-G", "Title.2009.1080p-G"),
            (
                "Ocean's Eleven",
                &[],
                "Oceans.Eleven.2001.1080p-G",
                "Title.2001.1080p-G",
            ),
            (
                "Minions & Monsters",
                &[],
                "Minions.and.Monsters.2026.1080p-G",
                "Title.2026.1080p-G",
            ),
            (
                "Amélie",
                &["Le Fabuleux Destin"],
                "Le.Fabuleux.Destin.2001.1080p-G",
                "Title.2001.1080p-G",
            ),
            (
                "Show",
                &["Show French"],
                "Show.French.2020.1080p-G",
                "Title.French.2020.1080p-G",
            ),
            ("Cam", &[], "Camera.2018.CAM-G", "Camera.2018.CAM-G"),
        ];
        for (name, alternates, title, want) in cases {
            assert_eq!(
                outside_wanted_name(title, Some(&movie(name, alternates)), &[]),
                *want,
                "{title}"
            );
        }
        assert_eq!(outside_wanted_name("Any.Title-G", None, &[]), "Any.Title-G");
    }

    #[test]
    fn a_name_carries_no_flags() {
        let flags = |name: &str, title: &str| {
            let q = score_quality_for_want(title, Some(&movie(name, &[])), &[], None, None).parsed;
            (q.is_real, q.is_hardcoded_subs, q.source, q.language)
        };
        let clean = |source: &str| (false, false, Some(source.to_string()), None);
        for (name, title, source) in [
            (
                "Real Steel",
                "Real.Steel.2011.1080p.BluRay.x264-G",
                "bluray",
            ),
            ("Cam", "Cam.2018.1080p.WEB-DL.x264-G", "web-dl"),
            ("Dual", "Dual.2022.1080p.BluRay.x264-G", "bluray"),
            (
                "The Danish Girl",
                "The.Danish.Girl.2015.1080p.BluRay.x264-G",
                "bluray",
            ),
        ] {
            assert_eq!(flags(name, title), clean(source), "{title}");
        }
    }
}
