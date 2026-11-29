use super::MULTI;
use super::table::{LANGUAGES, Language, REGIONS};

const SUBTITLE_WORDS: &[&str] = &[
    "sub",
    "subs",
    "subbed",
    "subtitle",
    "subtitles",
    "subtitled",
];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ReleaseLanguages {
    /// Audio languages in release order, as ISO 639-1 codes.
    pub listed: Vec<&'static str>,
    /// The same by English name, which tells apart what shares a code (Cantonese, Chinese).
    pub names: Vec<&'static str>,
    /// Names of the languages it is subtitled in or otherwise marked for.
    pub audience: Vec<&'static str>,
    pub multi: bool,
    /// The languages of the region it is cut for, by name; empty when it names none.
    pub region: &'static [&'static str],
}

pub(crate) fn is_anchor(token: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let year =
        token.len() == 4 && digits(token) && (token.starts_with("19") || token.starts_with("20"));
    let resolution = token.len() >= 4
        && (token.ends_with('p') || token.ends_with('i'))
        && digits(&token[..token.len() - 1]);
    let season = token
        .strip_prefix('s')
        .map(|rest| {
            let (s, e) = rest.split_once('e').unwrap_or((rest, "0"));
            digits(s) && s.len() <= 2 && digits(e)
        })
        .unwrap_or(false);
    let numbered = token
        .split_once('x')
        .is_some_and(|(s, e)| digits(s) && s.len() <= 2 && digits(e));
    year || resolution || season || numbered || token == "4k"
}

fn names_audio(l: &Language, token: &str) -> bool {
    l.name == token || l.tags.contains(&token) || l.stream_tags.contains(&token)
}

/// Languages are read only after the first year, episode or resolution token, so a title
/// like "The.Italian.Job" is not taken for a language tag.
pub fn parse_audio(title: &str) -> ReleaseLanguages {
    let lower = title.to_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let Some(anchor) = tokens.iter().position(|t| is_anchor(t)) else {
        return ReleaseLanguages::default();
    };
    let subtitle = |i: usize| {
        let near = |j: Option<usize>| {
            j.and_then(|j| tokens.get(j))
                .is_some_and(|t| SUBTITLE_WORDS.contains(t))
        };
        near(i.checked_sub(1)) || near(Some(i + 1))
    };
    let mut out = ReleaseLanguages::default();
    for (i, token) in tokens.iter().enumerate().skip(anchor + 1) {
        if MULTI.contains(token) {
            out.multi |= !subtitle(i);
            continue;
        }
        if let Some(r) = REGIONS.iter().find(|r| r.token == *token) {
            if !subtitle(i) {
                out.region = r.languages;
            }
            continue;
        }
        let Some(l) = LANGUAGES.iter().find(|l| names_audio(l, token)) else {
            if let Some(l) = LANGUAGES.iter().find(|l| l.profile_tags.contains(token)) {
                push_new(&mut out.audience, l.name);
            }
            continue;
        };
        if subtitle(i) {
            push_new(&mut out.audience, l.name);
        } else {
            push_new(&mut out.listed, l.code);
            push_new(&mut out.names, l.name);
        }
    }
    out
}

fn push_new(list: &mut Vec<&'static str>, item: &'static str) {
    if !list.contains(&item) {
        list.push(item);
    }
}

/// Like [`parse_audio`], but a name that says nothing where languages are normally listed is
/// read whole: "Show.FRENCH.S01E01" and names without a year, episode or resolution.
pub fn parse_for_profile(title: &str) -> ReleaseLanguages {
    let mut out = parse_audio(title);
    if out.names.is_empty() && out.audience.is_empty() && !out.multi && out.region.is_empty() {
        let lower = title.to_lowercase();
        let words: Vec<&str> = lower
            .split(|c: char| c.is_whitespace() || matches!(c, '.' | '-' | '[' | ']' | '(' | ')'))
            .collect();
        match super::title_language(|w| words.contains(&w)) {
            Some("multi") => out.multi = true,
            Some(name) => out.audience.push(name),
            None => {}
        }
    }
    out
}

/// How a release stands against a quality profile's languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Names a wanted language as its main one.
    Confirmed,
    /// Says nothing against it. An untagged release is in its original language, and a bare
    /// MULTI or DUAL nearly always includes it.
    Untagged,
    /// The wanted language is likely there, beside others the release is cut for.
    Mixed,
    Other,
}

/// `wanted` takes the names [`super::profile_name`] gives, "multi" among them.
pub fn standing(release: &ReleaseLanguages, wanted: impl Fn(&str) -> bool) -> Standing {
    let any = |names: &[&str]| names.iter().any(|n| wanted(n));
    if release.multi && wanted("multi") {
        return Standing::Confirmed;
    }
    let home = any(release.region) || any(&release.audience);
    let abroad = !home && !(release.region.is_empty() && release.audience.is_empty());
    match release.names.first() {
        Some(first) if wanted(first) && abroad => Standing::Mixed,
        Some(first) if wanted(first) => Standing::Confirmed,
        Some(_) if any(&release.names) || release.multi || any(release.region) => Standing::Mixed,
        Some(_) => Standing::Other,
        None if !abroad => Standing::Untagged,
        None if release.multi || !release.region.is_empty() => Standing::Mixed,
        None => Standing::Other,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LanguageFit {
    /// The preferred language is the default track, or nothing says otherwise. An untagged
    /// release is in its original language, which is what most people want.
    Default,
    /// The preferred language leads, but the release is cut for another region, whose
    /// subtitles may be on by default or in the picture.
    Regional,
    /// The preferred language is likely there, but not as the default track.
    Secondary,
    Missing,
}

pub fn fit(release: &ReleaseLanguages, preferred: &[&str]) -> LanguageFit {
    let wanted = |code: &&str| preferred.contains(code);
    let home = release
        .region
        .iter()
        .any(|name| super::resolve(name).is_some_and(|l| wanted(&l.code)));
    let abroad = !release.region.is_empty() && !home;
    match release.listed.first() {
        _ if preferred.is_empty() => LanguageFit::Default,
        None if abroad => LanguageFit::Regional,
        Some(first) if abroad && wanted(first) => LanguageFit::Regional,
        None => LanguageFit::Default,
        Some(first) if wanted(first) => LanguageFit::Default,
        _ if release.listed.iter().any(wanted) || release.multi || home => LanguageFit::Secondary,
        _ => LanguageFit::Missing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_language_tags_in_release_order() {
        let cases: &[(&str, &[&str], bool)] = &[
            (
                "Altered.Carbon.1x01.Le.Catene.Della.Colpa.ITA.ENG.1080p.NFRip.AAC.x265-Pir8",
                &["it", "en"],
                false,
            ),
            (
                "Movie.2020.iTA.ENG.AC3.1080p.BluRay-G",
                &["it", "en"],
                false,
            ),
            ("The.Italian.Job.2003.1080p.BluRay.x264-G", &[], false),
            ("Show.S01E01.1080p.VOSTFR.WEB-G", &[], false),
            ("Movie.2019.FRENCH.1080p.WEB-G", &["fr"], false),
            ("Movie.2019.TRUEFRENCH.1080p.WEB-G", &["fr"], false),
            ("Movie.2020.LATINO.1080p.WEB-G", &["es"], false),
            ("Movie.2020.German.DL.1080p.BluRay-G", &["de"], false),
            ("Movie.2020.1080p.MULTI.WEB-G", &[], true),
            ("Movie.2020.FRENCH.DUAL.1080p.WEB-G", &["fr"], true),
            ("Movie.2020.1080p.WEB.ENG.SUBS-G", &[], false),
            ("Movie.2020.1080p.WEB.SUB.ITA-G", &[], false),
            ("Movie.2020.1080p.CANTONESE.WEB-G", &["zh"], false),
            ("Show.S01E01.Per.Fin.1080p.WEB-G", &[], false),
            ("Movie.ITA", &[], false),
            ("Movie.2026.NORDiC.ENG.1080p.BluRay-G", &["en"], false),
        ];
        for (title, listed, multi) in cases {
            let parsed = parse_audio(title);
            assert_eq!(parsed.listed, *listed, "{title}");
            assert_eq!(parsed.multi, *multi, "{title}");
        }
    }

    #[test]
    fn regional_cut_ranks_below_default_except_for_its_own_region() {
        let cases = [
            (
                "Movie.2026.NORDiC.ENG.1080p-G",
                &["en"][..],
                LanguageFit::Regional,
            ),
            (
                "Movie.2026.NORDiC.1080p-G",
                &["en"][..],
                LanguageFit::Regional,
            ),
            (
                "Movie.2026.NORDiC.ENG.1080p-G",
                &[][..],
                LanguageFit::Default,
            ),
            (
                "Movie.2026.NORDiC.1080p-G",
                &["sv"][..],
                LanguageFit::Default,
            ),
            (
                "Movie.2026.NORDiC.ENG.1080p-G",
                &["da"][..],
                LanguageFit::Secondary,
            ),
            (
                "Movie.2026.NORDiC.ENG.1080p-G",
                &["en", "fi"][..],
                LanguageFit::Default,
            ),
            (
                "Movie.2026.NORDiC.iTA.1080p-G",
                &["en"][..],
                LanguageFit::Missing,
            ),
            (
                "Movie.2026.1080p.NORDiC.SUBS-G",
                &["en"][..],
                LanguageFit::Default,
            ),
            (
                "The.Nordic.Job.2026.1080p-G",
                &["en"][..],
                LanguageFit::Default,
            ),
        ];
        for (title, preferred, want) in cases {
            assert_eq!(
                fit(&parse_audio(title), preferred),
                want,
                "{title} {preferred:?}"
            );
        }
    }

    #[test]
    fn fit_ranks_default_track_over_secondary_over_missing() {
        let release = |listed: &[&'static str], multi| ReleaseLanguages {
            listed: listed.to_vec(),
            multi,
            ..Default::default()
        };
        let cases = [
            (
                release(&["it", "en"], false),
                &["en"][..],
                LanguageFit::Secondary,
            ),
            (
                release(&["en", "it"], false),
                &["en"][..],
                LanguageFit::Default,
            ),
            (release(&["it"], false), &["en"][..], LanguageFit::Missing),
            (release(&["it"], false), &[][..], LanguageFit::Default),
            (release(&[], false), &["en"][..], LanguageFit::Default),
            (release(&[], true), &["en"][..], LanguageFit::Default),
            (release(&["fr"], true), &["en"][..], LanguageFit::Secondary),
            (
                release(&["it"], false),
                &["de", "it"][..],
                LanguageFit::Default,
            ),
        ];
        for (release, preferred, want) in cases {
            assert_eq!(fit(&release, preferred), want, "{release:?} {preferred:?}");
        }
    }
}
