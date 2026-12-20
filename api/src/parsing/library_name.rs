//! Reading the names people and devices give files in a library: bare numbers, old scene
//! numbering, camera and rip names, and folders that only hold things.
//!
//! Release names never go through here. A release called "Show.501" is compared with a want
//! by its absolute number, while these rules lean on the folders around a file.

use regex::{Captures, Regex};
use std::sync::LazyLock;

use super::common::{clean_title, normalize_spaces};
use super::path::FolderContext;
use super::tv::extract_episode_title;

static CONTAINER_FOLDER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)^(?:
        downloads?|downloaded|incoming|incomplete|completed?|torrents?|usenet|nzb|
        tv|tv\ ?(?:shows?|series)|shows|series|anime|
        movies?|films?|videos?|home\ (?:movies|videos)|media|library|
        misc|unsorted|to\ ?sort|sort|new|old|other|stuff|dump|archives?|temp|tmp|
        backups?(?:\ .*)?|new\ folder(?:\ \(?\d+\)?)?|camera\ roll|dcim|
        (?:disc|disk|cd|dvd)\ ?\d+|video\ ts|bdmv|stream
    )$",
    )
    .unwrap()
});

static CAMERA_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?:(?:vid|img|dsc[nf]?|mvi|mov|pxl|gopr|gh\d\d|gx\d\d|screen ?recording|whatsapp video)[ _-]?\d{3,}|(?:19|20)\d{6}[ _-]\d{6})",
    )
    .unwrap()
});

/// "disc2_t00", "title_t03", "VTS_01_1": what ripping tools call the tracks of a disc.
static RIP_TRACK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?:(?:disc|disk|dvd|cd|d)[ ._-]*\d+[ ._-]*)?(?:(?:title|vts)[ ._-]*)?(?:t?\d{2,}(?:[ ._-]\d+)*)$",
    )
    .unwrap()
});

static LEADING_NUMBER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<start>\d{1,3})(?:-(?P<end>\d{1,3}))?(?:[\s._-]|$)").unwrap()
});

static MARKED_EPISODE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:^|[\s._-])(?:(?:episode|ep)[\s._-]*|e)(?P<start>\d{1,3})(?:-e?(?P<end>\d{1,3}))?(?:[\s._-]|$)",
    )
    .unwrap()
});

/// Sources from when scene groups numbered episodes "501".
const OLD_SCENE_SOURCES: &[&str] = &[
    "hdtv", "pdtv", "dsr", "dvdrip", "dvdscr", "tvrip", "xvid", "divx",
];
const BEFORE_SOURCE: &[&str] = &["ws", "fs", "proper", "repack", "real", "internal", "720p"];

#[derive(Debug)]
pub struct Numbered {
    pub show: String,
    pub season: Option<u32>,
    pub episodes: Vec<u32>,
    pub episode_title: Option<String>,
}

/// Whether a folder is named for holding files rather than for what they are.
pub fn is_container_folder(folder: &str) -> bool {
    CONTAINER_FOLDER_RE.is_match(&normalize_spaces(&folder.replace(['.', '_'], " ")))
        || is_random(folder)
}

/// Whether a device or a tool made up the name.
pub fn names_nothing(stem: &str) -> bool {
    CAMERA_RE.is_match(stem) || is_rip_track(stem) || is_random(stem)
}

fn is_rip_track(stem: &str) -> bool {
    stem.contains(|c: char| c.is_ascii_alphabetic()) && RIP_TRACK_RE.is_match(stem)
}

/// "0335b4001412" or "x7Gq2Lp9Zt4".
fn is_random(name: &str) -> bool {
    let has_digit = name.contains(|c: char| c.is_ascii_digit());
    if name.len() >= 8 && has_digit && name.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return name.contains(|c: char| c.is_ascii_alphabetic());
    }
    let switches = name
        .as_bytes()
        .windows(2)
        .filter(|w| w[0].is_ascii_digit() != w[1].is_ascii_digit())
        .count();
    name.len() >= 10 && switches >= 5 && name.chars().all(|c| c.is_ascii_alphanumeric())
}

/// The episode a file name gives without a "S01E02" or "1x02".
pub fn read_episode(stem: &str, folder: &FolderContext) -> Option<Numbered> {
    old_scene_number(stem, folder.season)
        .or_else(|| leading_number(stem, folder))
        .or_else(|| marked_episode(stem))
}

/// "peep.show.501.hdtv": season 5, episode 1. An absolute number looks the same, so the
/// season folder has to agree or an old source has to follow.
fn old_scene_number(stem: &str, folder_season: Option<u32>) -> Option<Numbered> {
    if stem.contains(|c: char| c.is_whitespace() || "[]()".contains(c)) {
        return None;
    }
    let tokens: Vec<&str> = stem.split(['.', '_']).collect();
    let words = tokens.iter().take_while(|t| !t.contains('-')).count();
    (1..tokens.len().min(words + 1)).find_map(|at| {
        let token = tokens[at].split('-').next()?;
        if token.len() != 3 {
            return None;
        }
        let number: u32 = token.parse().ok()?;
        let (season, episode) = (number / 100, number % 100);
        if season == 0 || episode == 0 {
            return None;
        }
        let trusted = match folder_season {
            Some(folder_season) => folder_season == season,
            None => !matches!(number, 480 | 576 | 720) && old_source_follows(&tokens[at + 1..]),
        };
        trusted.then(|| Numbered {
            show: clean_title(&tokens[..at].join(" ")),
            season: Some(season),
            episodes: vec![episode],
            episode_title: None,
        })
    })
}

fn old_source_follows(tokens: &[&str]) -> bool {
    tokens
        .iter()
        .map(|t| t.split('-').next().unwrap_or(t).to_lowercase())
        .find(|t| !BEFORE_SOURCE.contains(&t.as_str()))
        .is_some_and(|t| OLD_SCENE_SOURCES.contains(&t.as_str()))
}

/// "01 - Pilot" counts from the start of its season only inside a season folder.
fn leading_number(stem: &str, folder: &FolderContext) -> Option<Numbered> {
    let season = folder.season?;
    let caps = LEADING_NUMBER_RE.captures(stem)?;
    // "24/Season 5/24 - 07": the number is the show.
    if folder
        .title
        .as_ref()
        .is_some_and(|title| title.starts_with(&caps["start"]))
    {
        return None;
    }
    let mut episodes = episodes(&caps);
    let first = episodes[0];
    if first > 99 {
        if first / 100 != season {
            return None;
        }
        episodes = vec![first % 100];
    }
    (episodes[0] > 0).then(|| Numbered {
        show: String::new(),
        season: None,
        episodes,
        episode_title: title_after(stem, &caps),
    })
}

fn marked_episode(stem: &str) -> Option<Numbered> {
    let caps = MARKED_EPISODE_RE.captures(stem)?;
    Some(Numbered {
        show: clean_title(&stem[..caps.get(0)?.start()]),
        season: None,
        episodes: episodes(&caps),
        episode_title: title_after(stem, &caps),
    })
}

fn episodes(caps: &Captures) -> Vec<u32> {
    let number = |group| {
        caps.name(group)
            .and_then(|m| m.as_str().parse::<u32>().ok())
    };
    let start = number("start").unwrap_or_default();
    match number("end") {
        Some(end) if end > start && end - start < 10 => (start..=end).collect(),
        _ => vec![start],
    }
}

fn title_after(stem: &str, caps: &Captures) -> Option<String> {
    let last = caps.name("end").or_else(|| caps.name("start"))?;
    extract_episode_title(stem, last.end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn made_up_names() {
        for (stem, want) in [
            ("0335b4001412", true),
            ("x7Gq2Lp9Zt4", true),
            ("IMG-20190108-WA0001", true),
            ("GH010123", true),
            ("title_t00", true),
            ("title00", true),
            ("VTS_01_1", true),
            ("disc2_t00", true),
            ("fargo", false),
            ("Terminator 2", false),
            ("T2", false),
            ("01", false),
            ("ep3", false),
            ("2019-01-08", false),
            ("1917", false),
        ] {
            assert_eq!(names_nothing(stem), want, "{stem}");
        }
    }

    #[test]
    fn a_show_named_by_a_number_is_not_its_episode() {
        let folder = FolderContext {
            title: Some("24".into()),
            season: Some(5),
            ..Default::default()
        };
        assert!(read_episode("24 - 07", &folder).is_none());
    }

    #[test]
    fn container_folders() {
        for (folder, want) in [
            ("Downloads", true),
            ("TV Shows", true),
            ("tv_series", true),
            ("Backup 2014", true),
            ("New folder (2)", true),
            ("VIDEO_TS", true),
            ("a8f3c2d1b09e", true),
            ("Show", false),
            ("Old (2021)", false),
            ("Media Empire", false),
            ("The Series", false),
        ] {
            assert_eq!(is_container_folder(folder), want, "{folder}");
        }
    }
}
