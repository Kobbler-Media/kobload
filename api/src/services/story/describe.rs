//! Parsed, human words for one download: title, kind, meta line, pill and note.

use time::OffsetDateTime;

use super::format;
use super::types::{Kind, Note, Pill, Tone};
use crate::parsing::{ParsedMedia, ParsedRelease};
use crate::repositories::downloads::story::Facts;

pub fn parsed(f: &Facts) -> ParsedRelease {
    if let Some(parsed) = f
        .release_interpretation_json
        .as_ref()
        .and_then(|v| serde_json::from_value::<ParsedRelease>(v.clone()).ok())
    {
        return parsed;
    }
    let parser_kind = match f.media_kind.as_deref() {
        Some(k) => Kind::from_media_kind(k).parser_kind(),
        None => crate::parsing::guess_media_kind(&f.name),
    };
    crate::parsing::parse_release(&f.name, parser_kind)
}

pub fn kind(f: &Facts, parsed: &ParsedRelease) -> Kind {
    if let Some(k) = f.media_kind.as_deref() {
        return Kind::from_media_kind(k);
    }
    match parsed.media {
        ParsedMedia::Tv(_) => Kind::Tv,
        ParsedMedia::Movie(_) => Kind::Movie,
        ParsedMedia::Book(_) => Kind::Book,
        ParsedMedia::Audiobook(_) => Kind::Audiobook,
        ParsedMedia::Music(_) => Kind::Music,
        ParsedMedia::Game(_) => Kind::Game,
        ParsedMedia::Software(_) => Kind::Software,
        ParsedMedia::Sport(_) => Kind::Sport,
        ParsedMedia::Xxx(_) | ParsedMedia::Unknown { .. } => Kind::Other,
    }
}

fn episodes(season: Option<u32>, eps: &[u32]) -> Option<String> {
    let season = season?;
    match eps {
        [] => Some(format!("Season {season}")),
        [one] => Some(format!("S{season:02}E{one:02}")),
        [first, .., last] if eps.len() == 2 => {
            Some(format!("S{season:02}E{first:02} and E{last:02}"))
        }
        [first, .., last] => Some(format!("S{season:02}E{first:02} to E{last:02}")),
    }
}

pub fn title(parsed: &ParsedRelease) -> String {
    match &parsed.media {
        ParsedMedia::Tv(tv) => {
            let mut title = match episodes(tv.season, &tv.episodes) {
                Some(eps) => format!("{} · {eps}", tv.show_name),
                None => match &tv.air_date {
                    Some(date) => format!("{} · {date}", tv.show_name),
                    None => tv.show_name.clone(),
                },
            };
            if tv.episodes.len() == 1
                && let Some(name) = tv.episode_title.as_deref().filter(|n| !n.is_empty())
            {
                title.push_str(&format!(" \"{name}\""));
            }
            title
        }
        ParsedMedia::Movie(m) => match m.year {
            Some(year) => format!("{} ({year})", m.title),
            None => m.title.clone(),
        },
        ParsedMedia::Music(m) => match &m.album {
            Some(album) => format!("{} · {album}", m.artist),
            None => m.artist.clone(),
        },
        ParsedMedia::Sport(s) => match s.event_title.as_deref().or(s.location.as_deref()) {
            Some(event) => format!("{} · {event}", s.league_name),
            None => s.league_name.clone(),
        },
        ParsedMedia::Book(b) => b.title.clone(),
        ParsedMedia::Audiobook(a) => a.title.clone(),
        _ => parsed.title.clone(),
    }
}

fn what(kind: Kind, parsed: &ParsedRelease) -> &'static str {
    match (&parsed.media, kind) {
        (ParsedMedia::Tv(tv), _)
            if tv.is_pack || (tv.episodes.is_empty() && tv.season.is_some()) =>
        {
            "Season pack"
        }
        (ParsedMedia::Tv(tv), _) if tv.episodes.len() > 1 => "Episodes",
        (ParsedMedia::Tv(_), _) | (_, Kind::Tv) => "Episode",
        (_, Kind::Movie) => "Movie",
        (_, Kind::Sport) => "Sports",
        (_, Kind::Book) => "Book",
        (_, Kind::Audiobook) => "Audiobook",
        (_, Kind::Music) => "Music",
        (_, Kind::Game) => "Game",
        (_, Kind::Software) => "Software",
        (_, Kind::Other) => "Download",
    }
}

pub fn what_label(kind: Kind, parsed: &ParsedRelease) -> String {
    if let ParsedMedia::Tv(tv) = &parsed.media
        && tv.episodes.len() > 1
    {
        return format!("{} episodes", tv.episodes.len());
    }
    what(kind, parsed).to_string()
}

pub fn service_name(code: &str) -> String {
    match code.to_ascii_lowercase().as_str() {
        "amazon" | "amzn" => "Amazon".into(),
        "netflix" | "nf" => "Netflix".into(),
        "disney+" | "dsnp" => "Disney+".into(),
        "appletv" | "atvp" => "Apple TV+".into(),
        "hbomax" | "hmax" | "max" => "Max".into(),
        "hulu" => "Hulu".into(),
        "peacock" | "pcok" => "Peacock".into(),
        "paramount+" | "pmtp" => "Paramount+".into(),
        "ma" | "moviesanywhere" => "Movies Anywhere".into(),
        "itunes" | "it" => "iTunes".into(),
        _ => code.to_string(),
    }
}

pub fn source_name(source: &str) -> String {
    match source
        .to_ascii_lowercase()
        .replace(['_', ' '], "-")
        .as_str()
    {
        "web-dl" | "webdl" => "WEB-DL".into(),
        "webrip" | "web-rip" => "WEBRip".into(),
        "web" => "WEB".into(),
        "bluray" | "blu-ray" | "bdrip" | "brrip" => "Blu-ray".into(),
        "remux" => "Remux".into(),
        "hdtv" => "HDTV".into(),
        "dvd" | "dvdrip" => "DVD".into(),
        "cam" | "ts" | "telesync" | "hdcam" => "Cam".into(),
        other => other.to_uppercase(),
    }
}

pub fn audio_name(audio: &str) -> String {
    match audio.to_ascii_lowercase().as_str() {
        "ddp" | "dd+" | "eac3" | "ddp5.1" => "Dolby Digital Plus".into(),
        "dd" | "ac3" => "Dolby Digital".into(),
        "truehd" => "Dolby TrueHD".into(),
        "dts-hd.ma" | "dts-hd" => "DTS-HD MA".into(),
        "dts" => "DTS".into(),
        "aac" => "AAC".into(),
        "flac" => "FLAC".into(),
        "opus" => "Opus".into(),
        "mp3" => "MP3".into(),
        other => other.to_uppercase(),
    }
}

pub fn codec_name(codec: &str) -> String {
    match codec.to_ascii_lowercase().as_str() {
        "x264" | "h264" | "h.264" | "avc" => "H.264".into(),
        "x265" | "h265" | "h.265" | "hevc" => "H.265".into(),
        "av1" => "AV1".into(),
        "xvid" => "XviD".into(),
        other => other.to_uppercase(),
    }
}

/// "1080p Apple TV+ WEB-DL, Atmos".
pub fn quality_words(parsed: &ParsedRelease) -> Option<String> {
    let q = &parsed.quality;
    let mut words: Vec<String> = Vec::new();
    if let Some(r) = &q.resolution {
        words.push(r.clone());
    }
    if let Some(s) = &q.streaming_service {
        words.push(service_name(s));
    }
    if let Some(s) = &q.source {
        words.push(source_name(s));
    } else if q.is_remux {
        words.push("Remux".into());
    }
    if words.is_empty()
        && let Some(a) = &q.audio
    {
        words.push(audio_name(a));
    }
    let mut out = words.join(" ");
    if parsed.flags.is_atmos {
        out = if out.is_empty() {
            "Atmos".into()
        } else {
            format!("{out}, Atmos")
        };
    }
    (!out.is_empty()).then_some(out)
}

pub fn size(f: &Facts) -> Option<i64> {
    f.bytes_total
        .or_else(|| {
            f.client_data
                .as_ref()
                .and_then(|d| d.get("total_size"))
                .and_then(|v| v.as_i64())
        })
        .or_else(|| {
            f.release_payload
                .as_ref()
                .and_then(|p| p.get("size"))
                .and_then(|v| v.as_i64())
        })
        .filter(|s| *s > 0)
}

pub fn indexer(f: &Facts) -> Option<String> {
    let payload = f.release_payload.as_ref()?;
    ["indexer", "indexer_name", "indexerName"]
        .iter()
        .find_map(|k| payload.get(*k).and_then(|v| v.as_str()))
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn published(f: &Facts) -> Option<OffsetDateTime> {
    let payload = f.release_payload.as_ref()?;
    let raw = ["publish_date", "publishDate", "pubDate"]
        .iter()
        .find_map(|k| payload.get(*k).and_then(|v| v.as_str()))?;
    OffsetDateTime::parse(raw, &time::format_description::well_known::Rfc3339)
        .or_else(|_| OffsetDateTime::parse(raw, &time::format_description::well_known::Rfc2822))
        .ok()
}

pub fn meta(f: &Facts, kind: Kind, parsed: &ParsedRelease) -> String {
    let mut parts = vec![what_label(kind, parsed)];
    parts.extend(quality_words(parsed));
    parts.extend(size(f).map(format::bytes));
    parts.extend(indexer(f));
    parts.join(" · ")
}

pub fn is_active(status: &str) -> bool {
    matches!(
        status,
        "submitting" | "queued" | "downloading" | "pending_retry"
    )
}

/// paused_at is what the poller applied, which covers a global pause (no pause_state of its
/// own); 'running' is a download kept going through one, shown as running before the poller
/// gets to it.
pub fn is_paused(f: &Facts) -> bool {
    let paused = match f.pause_state.as_deref() {
        Some("paused") => true,
        Some(_) => false,
        None => f.paused_at.is_some(),
    };
    paused && is_active(&f.status)
}

/// Repeats collapse into the newest copy; older copies point at it.
pub fn repeat_of(f: &Facts) -> Option<uuid::Uuid> {
    f.repeat_latest
        .filter(|latest| f.repeat_count > 1 && *latest != f.id)
}

pub fn repeats(f: &Facts) -> Option<i64> {
    (f.repeat_count > 1 && f.repeat_latest == Some(f.id)).then_some(f.repeat_count)
}

pub fn pill(f: &Facts, live: bool) -> Pill {
    if let Some(n) = repeats(f) {
        return Pill::new(format!("Downloaded {n} times"), Tone::Warn);
    }
    if is_paused(f) {
        return Pill::new("Paused", Tone::Warn);
    }
    match f.status.as_str() {
        "downloading" if live || f.progress.is_some_and(|p| p > 0.0) => {
            let pct = (f.progress.unwrap_or(0.0).clamp(0.0, 1.0) * 100.0).floor();
            Pill::new(format!("Downloading {pct:.0}%"), Tone::Live)
        }
        "downloading" | "queued" | "submitting" => Pill::new("Next in line", Tone::Neutral),
        "pending_retry" => Pill::new("Retrying", Tone::Warn),
        "cancelled" => Pill::new("Cancelled", Tone::Neutral),
        "failed" if f.turned_down => Pill::new("Turned down", Tone::Err),
        "failed" => Pill::new("Failed", Tone::Err),
        "completed" if f.replaced_by.is_some() => Pill::new("Replaced", Tone::Neutral),
        "completed" if f.import_confirmed_at.is_some() && f.upgrade_of.is_some() => {
            Pill::new("Upgraded", Tone::Ok)
        }
        "completed" if f.import_confirmed_at.is_some() => Pill::new("In Kobbler", Tone::Ok),
        "completed" if f.callback_url.is_empty() => Pill::new("Downloaded", Tone::Ok),
        "completed" if f.callback_error.is_some() && f.callback_sent_at.is_none() => {
            Pill::new("Kobbler didn't answer", Tone::Warn)
        }
        "completed" => Pill::new("With Kobbler", Tone::Live),
        other => Pill::new(other.replace('_', " "), Tone::Neutral),
    }
}

/// The first sentence of an error, without HTTP bodies or stack noise.
pub fn short_reason(error: &str) -> String {
    let first = error
        .split(['\n', '{'])
        .next()
        .unwrap_or(error)
        .trim()
        .trim_end_matches([':', '.', ' ']);
    let mut out: String = first.chars().take(140).collect();
    if out.is_empty() {
        out = "no reason given".into();
    }
    out
}

pub struct Replaced {
    pub quality: Option<String>,
    pub at: OffsetDateTime,
}

pub fn note(f: &Facts, replaced: Option<&Replaced>) -> Option<Note> {
    if let Some(n) = repeats(f) {
        return Some(Note {
            text: format!("The same release was grabbed {n} times for one want. Open to see why."),
            tone: Tone::Warn,
        });
    }
    if f.status == "failed" {
        let reason = f.error.as_deref().map(short_reason);
        let did = if f.researched {
            " We searched again."
        } else {
            ""
        };
        let text = match (f.turned_down, reason) {
            (true, Some(r)) => format!("Kobbler couldn't use it: {r}.{did}"),
            (true, None) => format!("Kobbler couldn't use it.{did}"),
            (false, Some(r)) => format!("{r}.{did}"),
            (false, None) => format!("It didn't finish.{did}"),
        };
        return Some(Note {
            text,
            tone: Tone::Err,
        });
    }
    if let Some(old) = replaced
        && f.upgrade_of.is_some()
    {
        let copy = old
            .quality
            .as_deref()
            .map_or("the older copy".to_string(), |q| format!("the {q} copy"));
        return Some(Note {
            text: format!(
                "Replaced {copy} from {}",
                format::apart(old.at, f.created_at)
            ),
            tone: Tone::Neutral,
        });
    }
    if f.status == "completed"
        && f.import_confirmed_at.is_some()
        && let Some(until) = f.upgrade_until.filter(|u| *u > OffsetDateTime::now_utc())
    {
        return Some(Note {
            text: format!("Watching for a better copy until {}", format::day(until)),
            tone: Tone::Neutral,
        });
    }
    None
}
