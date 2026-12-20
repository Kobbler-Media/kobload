//! Telling the tags of a release name from the words of its title.

use regex::{Captures, Regex};
use std::sync::LazyLock;

/// Tags that are never title words.
const TECHNICAL: &str = r"
    # Resolutions
    (?:4320p|2160p|1080[pi]|720p|576[pi]|480[pi])(?:\sweb(?:-dl|rip)?\b)?|4k|uhd|
    # Sources
    remux|bdmux|webmux|dlmux|bluray|blu-ray|bdrip|brrip|web-dl|webdl|webrip|hdtv|pdtv|dvdrip|dvd|
    camrip|hdcam|telesync|ts|hdts|telecine|tc|scr|r5|
    satrip|dsr|sdtv|tvrip|vod|ppv|
    # Streaming services
    amzn|nf|dsnp|atvp|appletv|hmax|hbo|hulu|pcok|crav|crunchyroll|funimation|
    # Codecs
    x265|h265|hevc|x264|h264|avc|av1|xvid|divx|
    # Audio
    truehd|dts-hd\.?ma|dts-x|dtsx|atmos|dts|ddp|dd\+|eac3|ac3|aac|flac|mp3|
    # HDR
    dv|dovi|dolby\.?vision|hdr10\+?|hdr|hlg|
    # 3D
    3d|hsbs|sbs|htab|hou|mvc|
    # Release flags
    rerip|nfofix|samplefix|syncfix|audiofix|dirfix|hc|korsub|
    # Language scene tags
    truefrench|vostfr|subfrench|fastsub|
    # Numbering
    season\s\d{1,2}|s\d{1,2}|ep?\d{1,3}|part\.?\d+|disc\.?\d+|cd\.?\d+";

/// Tags that titles use as words too ("The French Dispatch", "Stan & Ollie").
const ORDINARY: &str = r"
    cam|screener|satellite|
    amazon|netflix|disney|peacock|stan|criterion|
    proper|repack|real|internal|retail|limited|nuked|subbed|dubbed|hardcoded|
    complete|season|
    # Languages (full names)
    multi|dual|english|french|german|spanish|italian|russian|korean|
    japanese|chinese|hindi|arabic|portuguese|
    dutch|swedish|danish|norwegian|finnish|polish|czech|hungarian|turkish|
    thai|vietnamese|indonesian|malay|tagalog|hebrew|greek|romanian|
    bulgarian|ukrainian|mandarin|cantonese|latino|castellano|flemish|
    # Languages (ISO 639-2/B codes)
    ita|fre|fra|ger|deu|spa|rus|kor|jpn|chn|chi|hin|ara|por|nld|
    swe|dan|nor|fin|pol|ces|cze|hun|tur|tha|vie|ind|msa|tgl|heb|
    ell|ron|bul|ukr";

static MARK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?ix)\b(?:(?P<year>(?:19|20)\d{{2}})|(?P<episode>s\d{{1,2}}(?:e\d{{1,4}})+)|(?P<technical>{TECHNICAL})|{ORDINARY})\b"
    ))
    .unwrap()
});

static TRAILING_TAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"(?ix)\s(?:{TECHNICAL}|{ORDINARY})\s*$")).unwrap());

/// Words that only mean something next to a language or a flag: "GERMAN.DL", "iTA.ENG".
const COMPANION: &str = r"(?:dl|ml|eng|subs?|dubs?|audio|vf[fqi]?|web)";

static COMPANIONS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^(?:[^\p{{L}}\p{{N}}]*\b{COMPANION}\b)*[^\p{{L}}\p{{N}}]*$"
    ))
    .unwrap()
});

/// What is left of a bracket that opened with a tag: "]", " Dub]".
static BRACKET_END_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"(?i)^(?:\s{COMPANION})*[)\]]")).unwrap());

static COMPLETE_SET_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s+(?:series|seasons|collection|pack)\b").unwrap());

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Year,
    Episode,
    Technical,
    Ordinary,
}

struct Mark {
    start: usize,
    end: usize,
    kind: Kind,
}

impl Mark {
    fn new(caps: &Captures) -> Option<Self> {
        let whole = caps.get(0)?;
        let kind = if caps.name("year").is_some() {
            Kind::Year
        } else if caps.name("episode").is_some() {
            Kind::Episode
        } else if caps.name("technical").is_some() {
            Kind::Technical
        } else {
            Kind::Ordinary
        };
        Some(Self {
            start: whole.start(),
            end: whole.end(),
            kind,
        })
    }

    /// Where the brackets around the tag alone end.
    fn bracket_end(&self, name: &str) -> Option<usize> {
        if !name[..self.start].ends_with(['(', '[']) {
            return None;
        }
        let rest = BRACKET_END_RE.find(&name[self.end..])?;
        Some(self.end + rest.end())
    }

    /// "Seasons 1-9 Complete" and "Complete Series".
    fn is_complete_set(&self, name: &str) -> bool {
        name[self.start..self.end].eq_ignore_ascii_case("complete")
            && (name[..self.start]
                .trim_end()
                .ends_with(|c: char| c.is_ascii_digit())
                || COMPLETE_SET_RE.is_match(&name[self.end..]))
    }
}

/// Replace the tags in a release name, already spaced out, by spaces.
///
/// An ordinary word is a tag after the year or a technical tag, at the end, in brackets of
/// its own, or when only other tags stand between it and one of those.
pub fn strip_tags(name: &str) -> String {
    let marks: Vec<Mark> = MARK_RE
        .captures_iter(name)
        .filter_map(|caps| Mark::new(&caps))
        .collect();
    let leads_to_tags = leads_to_tags(name, &marks);

    let mut kept = String::with_capacity(name.len());
    let mut from = 0;
    let mut past_title = false;
    for (i, mark) in marks.iter().enumerate() {
        kept.push_str(&name[from..mark.start]);
        from = mark.end;
        let after_title = kept.contains(char::is_alphanumeric);
        let is_tag = match mark.kind {
            Kind::Year | Kind::Episode => false,
            Kind::Technical => true,
            Kind::Ordinary => {
                past_title
                    || mark.bracket_end(name).is_some()
                    || (leads_to_tags[i] || mark.is_complete_set(name)) && !is_unfinished(&kept)
            }
        };
        past_title |= after_title && matches!(mark.kind, Kind::Year | Kind::Technical);
        if !is_tag {
            kept.push_str(&name[mark.start..mark.end]);
            continue;
        }
        if mark.kind == Kind::Ordinary {
            let next = marks.get(i + 1).map_or(name.len(), |next| next.start);
            let gap = &name[mark.end..next];
            if let Some(end) = mark.bracket_end(name) {
                kept.pop();
                from = end;
            } else if gap.contains(char::is_alphanumeric) && COMPANIONS_RE.is_match(gap) {
                from = next;
            }
        }
        kept.push(' ');
    }
    kept.push_str(&name[from..]);
    kept
}

/// Cut the tags off the end of a title.
pub fn strip_trailing_tags(title: &mut String) {
    while let Some(start) = TRAILING_TAG_RE.find(title).map(|m| m.start()) {
        if is_unfinished(&title[..start]) {
            break;
        }
        title.truncate(start);
    }
}

/// For each mark, whether only tags stand between it and a year, an episode, a technical tag
/// or the end.
fn leads_to_tags(name: &str, marks: &[Mark]) -> Vec<bool> {
    let mut leads = vec![false; marks.len()];
    for (i, mark) in marks.iter().enumerate().rev() {
        let (next_start, next_is_tag) = match marks.get(i + 1) {
            Some(next) => (next.start, next.kind != Kind::Ordinary || leads[i + 1]),
            None => (name.len(), true),
        };
        leads[i] = next_is_tag && COMPANIONS_RE.is_match(&name[mark.end..next_start]);
    }
    leads
}

/// Nothing, or only an article: the next word belongs to the title ("The Italian").
fn is_unfinished(title: &str) -> bool {
    let title = title.trim();
    !title.contains(char::is_alphanumeric)
        || ["the", "a", "an"]
            .iter()
            .any(|article| title.eq_ignore_ascii_case(article))
}

#[cfg(test)]
mod tests {
    use super::super::parse_release;

    fn check(cases: &[(&str, &str, &str)]) {
        for (kind, name, want) in cases {
            assert_eq!(parse_release(name, kind).title, *want, "{name}");
        }
    }

    #[test]
    fn title_words_that_are_also_tags_stay() {
        check(&[
            ("movies", "The French Dispatch.mkv", "The French Dispatch"),
            (
                "movies",
                "The.French.Dispatch.1080p.WEB.h264-GRP",
                "The French Dispatch",
            ),
            ("movies", "The Italian Job.mkv", "The Italian Job"),
            ("movies", "Proper Manors.mkv", "Proper Manors"),
            (
                "movies",
                "Internal.Affairs.1080p.BluRay.x264-GRP",
                "Internal Affairs",
            ),
            ("movies", "Repack Mule.mkv", "Repack Mule"),
            (
                "movies",
                "My Big Fat Greek Wedding 720p.mkv",
                "My Big Fat Greek Wedding",
            ),
            ("movies", "Dan in Real Life.mkv", "Dan in Real Life"),
            ("movies", "Stan & Ollie.mkv", "Stan & Ollie"),
            ("movies", "Season of the Witch.mkv", "Season of the Witch"),
            ("movies", "The.Italian.1080p.WEB.h264-GRP", "The Italian"),
            (
                "movies",
                "The.Italian.2005.1080p.WEB.h264-GRP",
                "The Italian",
            ),
            (
                "tv",
                "The.Real.Housewives.of.Miami.S01E02.1080p.WEB",
                "The Real Housewives of Miami",
            ),
            (
                "tv",
                "The.French.Connection.FRENCH.S01E13.1080p.WEB",
                "The French Connection",
            ),
            (
                "tv",
                "The Real Housewives - 1x02.mkv",
                "The Real Housewives",
            ),
        ]);
    }

    #[test]
    fn tags_of_a_release_go() {
        check(&[
            ("movies", "Amelie.FRENCH.1080p.BluRay.x264-GRP", "Amelie"),
            ("movies", "Amelie FRENCH.mkv", "Amelie"),
            ("movies", "Amelie (French).mkv", "Amelie"),
            ("movies", "Amelie [English Dub].mkv", "Amelie"),
            ("movies", "Amelie [English Dub] Extra.mkv", "Amelie Extra"),
            ("movies", "Amelie.FRENCH.WEB-GRP", "Amelie"),
            ("movies", "Amelie.ITA.BDMux.x264-GRP", "Amelie"),
            ("movies", "Show.FRENCH.S01E01.1080p.WEB-GRP", "Show S01E01"),
            ("movies", "Amelie.1080p.FRENCH.SomeSite", "Amelie SomeSite"),
            (
                "movies",
                "Movie.Name.REAL.PROPER.1080p.WEB-DL-GRP",
                "Movie Name",
            ),
            (
                "movies",
                "Movie.Name.GERMAN.DL.1080p.BluRay-GRP",
                "Movie Name",
            ),
            (
                "movies",
                "Movie.Name.iTA.ENG.1080p.BluRay-GRP",
                "Movie Name",
            ),
            (
                "movies",
                "Movie.Name.MULTi.TRUEFRENCH.1080p-GRP",
                "Movie Name",
            ),
            (
                "movies",
                "The.Italian.Job.iTALiAN.1080p.BluRay-GRP",
                "The Italian Job",
            ),
            ("movies", "Movie.Name.INTERNAL.Season.1.1080p", "Movie Name"),
            ("tv", "Show.S01.GERMAN.DL.720p.WEB.h264-GRP", "Show"),
            ("tv", "Show.GERMAN.S01E02.720p.WEB.h264-GRP", "Show"),
            (
                "tv",
                "Show.2019.FRENCH.Extra.720p.WEB.h264-GRP",
                "Show 2019 Extra",
            ),
        ]);
    }
}
