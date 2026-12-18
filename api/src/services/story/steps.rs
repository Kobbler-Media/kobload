//! The story of one download: every logged event folded into a few plain steps, with the
//! wording written here so every screen says the same thing.

use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

use super::describe;
use super::format;
use super::types::{Kind, Link, Pill, Tone, total_score_100};
use super::view::ProviderShare;
use crate::download_clients::ScannedFile;
use crate::parsing::ParsedRelease;
use crate::repositories::downloads::story::{Facts, Pick};
use crate::types::DownloadEvent;

#[derive(Debug, Clone, Serialize)]
pub struct Chip {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
}

fn chip(label: impl Into<String>) -> Chip {
    Chip {
        label: label.into(),
        tone: None,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub kind: &'static str,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    #[serde(
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    pub until: Option<OffsetDateTime>,
    pub tone: Tone,
    pub title: String,
    pub body: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chips: Vec<Chip>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
    pub event_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Action {
    pub label: String,
    pub action: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Problem {
    pub what: String,
    pub did: String,
    pub you_can: String,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReleaseCard {
    pub name: String,
    pub fields: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileRow {
    pub name: String,
    pub size: i64,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SameTitle {
    pub id: Uuid,
    pub title: String,
    pub pill: Pill,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize)]
pub struct Story {
    pub steps: Vec<Step>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<Problem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release: Option<ReleaseCard>,
    pub files: Vec<FileRow>,
    pub same_title: Vec<SameTitle>,
}

/// What the story needs besides the download's own facts.
pub struct Context<'a> {
    pub facts: &'a Facts,
    pub events: &'a [DownloadEvent],
    pub pick: Option<&'a Pick>,
    pub providers: Option<&'a [ProviderShare]>,
    pub same_title: Vec<SameTitle>,
    /// A later download for the same want that made it into Kobbler.
    pub worked: Option<(Uuid, String)>,
    pub now: OffsetDateTime,
}

fn of_type<'a>(events: &'a [DownloadEvent], types: &[&str]) -> Vec<&'a DownloadEvent> {
    events
        .iter()
        .filter(|e| types.contains(&e.event_type.as_str()))
        .collect()
}

fn detail<'a>(e: &'a DownloadEvent, key: &str) -> Option<&'a Value> {
    e.details.as_ref().and_then(|d| d.get(key))
}

fn detail_str<'a>(e: &'a DownloadEvent, key: &str) -> Option<&'a str> {
    detail(e, key).and_then(|v| v.as_str())
}

fn ids(events: &[&DownloadEvent]) -> Vec<Uuid> {
    events.iter().map(|e| e.id).collect()
}

fn sentence_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

fn counted(n: u64, one: &str, many: &str) -> String {
    let words = [
        "No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten",
    ];
    let number = words
        .get(usize::try_from(n).unwrap_or(usize::MAX))
        .map_or_else(|| n.to_string(), |w| (*w).to_string());
    if n == 1 {
        format!("{number} {one}")
    } else {
        format!("{number} {many}")
    }
}

struct Ctx<'a> {
    c: &'a Context<'a>,
    f: &'a Facts,
    parsed: ParsedRelease,
    kind: Kind,
    title: String,
}

impl Ctx<'_> {
    fn want_name(&self) -> String {
        self.f
            .want_title
            .clone()
            .unwrap_or_else(|| self.title.clone())
    }

    fn client(&self) -> String {
        match self.f.client_type.as_deref() {
            Some("usenet") => "the usenet engine".into(),
            Some("debrid") => "the debrid service".into(),
            _ => self
                .f
                .client_name
                .clone()
                .unwrap_or_else(|| "the download app".into()),
        }
    }

    fn files_checked(&self) -> Option<&DownloadEvent> {
        of_type(self.c.events, &[super::events::FILES_CHECKED])
            .last()
            .copied()
    }

    fn kind_count(&self, kind: &str) -> u64 {
        self.files_checked()
            .and_then(|e| detail(e, "kinds"))
            .and_then(|k| k.get(kind))
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
    }

    fn wanted_video(&self) -> bool {
        matches!(self.kind, Kind::Movie | Kind::Tv | Kind::Sport)
    }

    fn music_not_video(&self) -> bool {
        self.wanted_video()
            && self.files_checked().is_some()
            && self.kind_count("video") == 0
            && self.kind_count("audio") > 0
    }
}

fn asked(x: &Ctx) -> Step {
    let f = x.f;
    let events = of_type(
        x.c.events,
        &["created", "duplicate_suppressed", "search_match"],
    );
    let picked_by = of_type(x.c.events, &[super::events::PICKED])
        .first()
        .and_then(|e| detail_str(e, "by"))
        .map(str::to_string);
    let rules = f
        .quality_profile_name
        .as_deref()
        .map(|p| format!(" It's using your {p} rules."))
        .unwrap_or_default();
    let (title, body) = if f.watch_pattern_id.is_some() {
        let who = match f.want_source.as_deref() {
            Some("kobbler") | None => "Kobbler".to_string(),
            Some(other) => other.to_string(),
        };
        let want = x.want_name();
        let title = if x.title.starts_with(&want) || picked_by.as_deref() == Some("review") {
            format!("{who} asked for it")
        } else {
            format!("{who} asked for {want}")
        };
        let body = format!(
            "{want} is a {} {who} is watching for.{rules}",
            x.kind.noun()
        );
        (title, body)
    } else if f.source == "watch_directory" || f.source == "watch-directory" {
        (
            "A watch folder picked it up".to_string(),
            format!("The release file landed in a watch folder.{rules}"),
        )
    } else if f.callback_url.is_empty() || picked_by.as_deref() == Some("manual") {
        (
            "You grabbed it from search".to_string(),
            format!("You picked this release yourself.{rules}"),
        )
    } else {
        (
            format!("{} asked for it", f.source),
            format!("{} sent kobload this release to fetch.{rules}", f.source),
        )
    };
    Step {
        kind: "asked",
        at: f.created_at,
        until: None,
        tone: Tone::Ok,
        title,
        body,
        chips: Vec::new(),
        links: Vec::new(),
        event_ids: ids(&events),
    }
}

fn picked(x: &Ctx) -> Option<Step> {
    let f = x.f;
    let events = of_type(x.c.events, &[super::events::PICKED, "search_match"]);
    let event = events.first().copied();
    if event.is_none() && x.c.pick.is_none() && f.match_score.is_none() {
        return None;
    }
    let pick = x.c.pick;
    let of = event
        .and_then(|e| detail(e, "of"))
        .and_then(|v| v.as_i64())
        .or(pick.map(|p| p.considered))
        .filter(|n| *n > 0);
    let rank = event
        .and_then(|e| detail(e, "rank"))
        .and_then(|v| v.as_i64())
        .or(pick.map(|p| p.rank));
    let score = event
        .and_then(|e| detail(e, "score"))
        .and_then(|v| v.as_u64())
        .map(|s| s.min(100) as u8)
        .or_else(|| super::types::score_100(f.match_score, f.quality_score))
        .or_else(|| pick.and_then(|p| p.best_total).map(total_score_100));
    let session = event
        .and_then(|e| detail_str(e, "session_id"))
        .and_then(|s| s.parse::<Uuid>().ok())
        .or(pick.map(|p| p.session_id));

    let title = match (rank, of) {
        (Some(1), Some(n)) if n > 1 => format!("Picked the best release out of {n}"),
        (Some(r), Some(n)) if n > 1 => format!("Picked release {r} of {n}"),
        _ if f.watch_pattern_id.is_some() => "Picked a release that looked right".to_string(),
        _ => "Picked this release".to_string(),
    };
    let mut name = x.title.clone();
    if x.parsed.flags.is_repack {
        name.push_str(" REPACK");
    } else if x.parsed.flags.is_proper {
        name.push_str(" PROPER");
    }
    let body = match describe::indexer(f) {
        Some(site) => format!("{name}, from {site}."),
        None => format!("{name}."),
    };

    let q = &x.parsed.quality;
    let mut chips: Vec<Chip> = Vec::new();
    chips.extend(q.resolution.clone().map(chip));
    chips.extend(q.source.as_deref().map(describe::source_name).map(chip));
    if x.parsed.flags.is_atmos {
        chips.push(chip("Dolby Atmos"));
    } else if let Some(audio) = &q.audio {
        chips.push(chip(describe::audio_name(audio)));
    }
    if x.parsed.flags.is_repack {
        chips.push(chip("Repack"));
    } else if x.parsed.flags.is_proper {
        chips.push(chip("Proper"));
    }
    if q.resolution.is_none() && x.wanted_video() {
        chips.push(Chip {
            label: "No video quality in the name".into(),
            tone: Some(Tone::Warn),
        });
    }
    if let Some(s) = score {
        chips.push(Chip {
            label: format!("Score {s} of 100"),
            tone: Some(if s >= 75 { Tone::Ok } else { Tone::Warn }),
        });
    }
    let links = session
        .map(|id| {
            let label = match of {
                Some(n) if n > 1 => format!("Why this one? Compare all {n}"),
                _ => "Why this one?".to_string(),
            };
            vec![Link::new(label, format!("/troubleshoot/searches/{id}"))]
        })
        .unwrap_or_default();
    Some(Step {
        kind: "picked",
        at: event.map_or(f.created_at, |e| e.created_at),
        until: None,
        tone: if x.music_not_video() || score.is_some_and(|s| s < 50) {
            Tone::Warn
        } else {
            Tone::Ok
        },
        title,
        body,
        chips,
        links,
        event_ids: ids(&events),
    })
}

fn providers_sentence(shares: &[ProviderShare]) -> Option<String> {
    let parts: Vec<String> = shares
        .iter()
        .map(|p| format!("{} ({:.0}%)", p.name, p.share * 100.0))
        .collect();
    (!parts.is_empty()).then(|| format!("from {}", sentence_list(&parts)))
}

fn downloaded(x: &Ctx) -> Option<Step> {
    let f = x.f;
    let events = of_type(
        x.c.events,
        &[
            "client_add_success",
            "client_add_failed",
            "submission_pending_retry",
            "submission_retry_success",
            "submission_retry_exhausted",
            "requeued",
            "status_changed",
            "poll_error",
            "paused",
            "resumed",
        ],
    );
    if events.is_empty() && f.started_at.is_none() && !describe::is_active(&f.status) {
        return None;
    }
    let at = f
        .started_at
        .or_else(|| events.first().map(|e| e.created_at))
        .unwrap_or(f.created_at);
    let hiccups = events
        .iter()
        .filter(|e| {
            matches!(
                e.event_type.as_str(),
                "poll_error" | "requeued" | "submission_pending_retry"
            )
        })
        .count();
    let failed_here = f.status == "failed"
        && !f.turned_down
        && of_type(x.c.events, &["content_validation_failed"]).is_empty();
    let size = describe::size(f);
    let avg = f.avg_rate_bps.filter(|r| *r > 0);
    let mut sentences: Vec<String> = Vec::new();
    let (title, tone) = if describe::is_active(&f.status) {
        let pct = (f.progress.unwrap_or(0.0) * 100.0).floor();
        let title = if describe::is_paused(f) {
            "Paused".to_string()
        } else if f.started_at.is_some() {
            format!("Downloading, {pct:.0}% done")
        } else {
            "Waiting its turn".to_string()
        };
        (title, Tone::Live)
    } else if failed_here {
        sentences.push(
            f.error
                .as_deref()
                .map(describe::short_reason)
                .map(|r| format!("{r}."))
                .unwrap_or_else(|| "It stopped before it finished.".into()),
        );
        ("Couldn't download it".to_string(), Tone::Err)
    } else if let Some(took) = super::view::took(f) {
        (
            format!("Downloaded in {}", format::long_duration(took)),
            Tone::Ok,
        )
    } else {
        ("Downloaded".to_string(), Tone::Ok)
    };
    let with = format!("With {}", x.client());
    match (x.c.providers.and_then(providers_sentence), size, avg) {
        (Some(from), _, _) => sentences.insert(0, format!("{with}, {from}.")),
        (None, Some(s), Some(r)) if !describe::is_active(&f.status) => sentences.insert(
            0,
            format!(
                "{} at {} with {}.",
                format::bytes(s),
                format::rate(r),
                x.client()
            ),
        ),
        _ => sentences.insert(0, format!("{with}.")),
    }
    if hiccups > 0 {
        sentences.push(format!(
            "The download app stumbled {}; we kept checking and carried on.",
            if hiccups == 1 {
                "once".to_string()
            } else {
                format!("{hiccups} times")
            }
        ));
    }
    if let Some(paused) = of_type(x.c.events, &["paused"]).last()
        && !describe::is_paused(f)
        && let Some(resumed) = of_type(x.c.events, &["resumed"])
            .into_iter()
            .find(|r| r.created_at >= paused.created_at)
    {
        sentences.push(format!(
            "It was paused for {}.",
            format::long_duration(resumed.created_at - paused.created_at)
        ));
    }
    Some(Step {
        kind: "downloaded",
        at,
        until: f.finished_at,
        tone,
        title,
        body: sentences.join(" "),
        chips: Vec::new(),
        links: Vec::new(),
        event_ids: ids(&events),
    })
}

fn checked(x: &Ctx) -> Option<Step> {
    let events = of_type(
        x.c.events,
        &[
            super::events::FILES_CHECKED,
            "metadata_extracted",
            "content_validation_failed",
            "files_scan_recovered",
            "files_rescanned",
        ],
    );
    let first = events.first()?;
    let invalid = of_type(x.c.events, &["content_validation_failed"]);
    let mut sentences: Vec<String> = Vec::new();
    if let Some(e) = x.files_checked() {
        let videos = x.kind_count("video");
        let audio = x.kind_count("audio");
        let books = x.kind_count("book");
        let mut what: Vec<String> = Vec::new();
        if videos > 0 {
            let mut video = counted(videos, "video", "videos");
            if videos == 1 {
                if let Some(secs) = detail(e, "duration_seconds").and_then(|v| v.as_f64()) {
                    video.push_str(&format!(
                        ", {}",
                        format::long_duration(time::Duration::seconds(secs as i64))
                    ));
                }
                if let Some(h) = detail(e, "height").and_then(|v| v.as_u64()) {
                    video.push_str(&format!(", {h}p"));
                }
            }
            what.push(video);
        }
        if audio > 0 {
            what.push(counted(audio, "audio file", "audio files"));
        }
        if books > 0 {
            what.push(counted(books, "book file", "book files"));
        }
        if videos == 0 && x.wanted_video() {
            what.push("no video".into());
        }
        if what.is_empty() {
            what.push(counted(
                detail(e, "files").and_then(|v| v.as_u64()).unwrap_or(0),
                "file",
                "files",
            ));
        }
        sentences.push(format!("{}.", sentence_list(&what)));
        let skipped = detail(e, "skipped")
            .and_then(|v| v.as_array())
            .map_or(0, Vec::len);
        sentences.push(if skipped == 0 {
            "No samples or extras to leave out.".into()
        } else {
            format!(
                "Left out {} that Kobbler doesn't need.",
                counted(skipped as u64, "sample or extra", "samples and extras").to_lowercase()
            )
        });
    }
    let tone = if let Some(e) = invalid.first() {
        sentences.push(format!(
            "That isn't something Kobbler can use: {}.",
            describe::short_reason(e.message.as_deref().unwrap_or(""))
        ));
        Tone::Err
    } else if x.music_not_video() {
        sentences.push(
            "We passed it on anyway, because only Kobbler decides what it can import.".into(),
        );
        Tone::Warn
    } else {
        Tone::Ok
    };
    if sentences.is_empty() {
        sentences.push("Listed what's in it for Kobbler.".into());
    }
    Some(Step {
        kind: "checked",
        at: first.created_at,
        until: None,
        tone,
        title: "Checked the files".into(),
        body: sentences.join(" "),
        chips: Vec::new(),
        links: Vec::new(),
        event_ids: ids(&events),
    })
}

fn handed(x: &Ctx) -> Vec<Step> {
    let f = x.f;
    let mut steps = Vec::new();
    let tries = of_type(x.c.events, &["callback_sent", "callback_failed"]);
    let sent = of_type(x.c.events, &["callback_sent"]);
    let failed = of_type(x.c.events, &["callback_failed"]);
    let confirmed = of_type(x.c.events, &["import_confirmed"]);
    let deferred = of_type(x.c.events, &["import_deferred", "import_retry_scheduled"]);
    let refused = of_type(x.c.events, &["import_failed", "import_retry_exhausted"]);
    if let Some(first) = tries.first() {
        let mut sentences: Vec<String> = Vec::new();
        if !failed.is_empty() {
            let span = tries
                .last()
                .map_or(time::Duration::ZERO, |l| l.created_at - first.created_at);
            match sent.first() {
                Some(ok) => sentences.push(format!(
                    "Kobbler didn't answer at first; we tried {} times over {} and got through at {:02}:{:02}.",
                    failed.len() + 1,
                    format::long_duration(span),
                    ok.created_at.hour(),
                    ok.created_at.minute()
                )),
                None => sentences.push(format!(
                    "Kobbler didn't answer; we tried {} over {}.",
                    counted(failed.len() as u64, "time", "times").to_lowercase(),
                    format::long_duration(span)
                )),
            }
        }
        let (kind, tone, title) = if let Some(c) = confirmed.first() {
            let from = sent.first().copied().unwrap_or(*first);
            sentences.push(format!(
                "Kobbler had the file {} later and added it to your library.",
                format::long_duration(c.created_at - from.created_at)
            ));
            ("imported", Tone::Ok, "Handed it to Kobbler")
        } else if sent.is_empty() {
            ("handed", Tone::Warn, "Couldn't reach Kobbler")
        } else {
            if let Some(d) = deferred.last() {
                let reason = detail_str(d, "reason").or(detail_str(d, "error"));
                sentences.push(match reason {
                    Some(r) => format!(
                        "Kobbler will finish it later: {}.",
                        describe::short_reason(r)
                    ),
                    None => "Kobbler will finish it later.".into(),
                });
            } else if refused.is_empty() {
                sentences.push("Waiting for Kobbler to add it to your library.".into());
            } else {
                sentences.push("Kobbler took a look.".into());
            }
            ("handed", Tone::Live, "Handed it to Kobbler")
        };
        let mut event_ids = ids(&tries);
        event_ids.extend(ids(&confirmed));
        event_ids.extend(ids(&deferred));
        steps.push(Step {
            kind,
            at: first.created_at,
            until: confirmed.first().map(|c| c.created_at),
            tone,
            title: title.into(),
            body: sentences.join(" "),
            chips: Vec::new(),
            links: Vec::new(),
            event_ids,
        });
    } else if f.status == "completed"
        && !f.callback_url.is_empty()
        && f.import_confirmed_at.is_none()
    {
        steps.push(Step {
            kind: "handed",
            at: f.finished_at.unwrap_or(f.updated_at),
            until: None,
            tone: Tone::Live,
            title: "Getting it ready for Kobbler".into(),
            body: "Kobbler hears about it as soon as the files are checked.".into(),
            chips: Vec::new(),
            links: Vec::new(),
            event_ids: Vec::new(),
        });
    }
    if let Some(r) = refused.first() {
        let answer = detail_str(r, "error")
            .map(describe::short_reason)
            .or_else(|| f.error.as_deref().map(describe::short_reason));
        let body = match answer {
            Some(a) => format!("Kobbler answered \"{a}\"."),
            None => "Kobbler couldn't import it.".into(),
        };
        steps.push(Step {
            kind: "turned_down",
            at: r.created_at,
            until: None,
            tone: Tone::Err,
            title: "Kobbler turned it down".into(),
            body,
            chips: Vec::new(),
            links: Vec::new(),
            event_ids: ids(&refused),
        });
    }
    steps
}

fn retried(x: &Ctx) -> Vec<Step> {
    let mut steps = Vec::new();
    for e in of_type(x.c.events, &["research_triggered"]) {
        let mut body = format!(
            "This release won't be picked for {} again. The next search ran straight away",
            x.want_name()
        );
        let mut links = Vec::new();
        match &x.c.worked {
            Some((id, title)) => {
                body.push_str(&format!(" and later found {title}."));
                links.push(Link::download("See the download that worked", *id));
            }
            None => body.push('.'),
        }
        steps.push(Step {
            kind: "retried",
            at: e.created_at,
            until: None,
            tone: Tone::Ok,
            title: "Blocked it and searched again".into(),
            body,
            chips: Vec::new(),
            links,
            event_ids: vec![e.id],
        });
    }
    let resent = of_type(x.c.events, &["reingest_started", "reingest_queued"]);
    if let Some(first) = resent.first() {
        steps.push(Step {
            kind: "retried",
            at: first.created_at,
            until: None,
            tone: Tone::Ok,
            title: "Sent it to Kobbler again".into(),
            body: "Kobbler was told about the files once more.".into(),
            chips: Vec::new(),
            links: Vec::new(),
            event_ids: ids(&resent),
        });
    }
    steps
}

fn tidied(x: &Ctx) -> Vec<Step> {
    let f = x.f;
    let mut steps = Vec::new();
    if let Some(c) = of_type(x.c.events, &["cancelled"]).first() {
        steps.push(Step {
            kind: "cancelled",
            at: c.created_at,
            until: None,
            tone: Tone::Neutral,
            title: "Cancelled".into(),
            body: format!("Removed it from {} before it finished.", x.client()),
            chips: Vec::new(),
            links: Vec::new(),
            event_ids: vec![c.id],
        });
    }
    let events = of_type(
        x.c.events,
        &["removed", "remove_failed", super::events::UPGRADE_REPLACED],
    );
    let Some(first) = events.first() else {
        return steps;
    };
    let mut sentences: Vec<String> = Vec::new();
    let mut links = Vec::new();
    let mut tone = Tone::Ok;
    for e in &events {
        match e.event_type.as_str() {
            "removed" => sentences.push(format!("Removed the working copy from {}.", x.client())),
            "remove_failed" => {
                tone = Tone::Warn;
                sentences.push(format!(
                    "Couldn't remove it from {}: {}.",
                    x.client(),
                    detail_str(e, "error").map_or("no reason given".into(), describe::short_reason)
                ));
            }
            _ => {
                if let Some(newer) = detail_str(e, "replaced_by").and_then(|s| s.parse().ok()) {
                    sentences.push("A better copy replaced this one in Kobbler.".into());
                    links.push(Link::download("See the better copy", newer));
                } else if let Some(older) = detail_str(e, "replaced").and_then(|s| s.parse().ok()) {
                    sentences.push("It replaced the older copy in Kobbler.".into());
                    links.push(Link::download("See the older copy", older));
                }
            }
        }
    }
    if f.import_confirmed_at.is_some()
        && let Some(until) = f.upgrade_until.filter(|u| *u > x.c.now)
    {
        sentences.push(format!(
            "Kobbler keeps watching for a better version until {}.",
            format::day(until)
        ));
    }
    steps.push(Step {
        kind: "tidied",
        at: first.created_at,
        until: None,
        tone,
        title: "Tidied up".into(),
        body: sentences.join(" "),
        chips: Vec::new(),
        links,
        event_ids: ids(&events),
    });
    steps
}

fn problem(x: &Ctx) -> Option<Problem> {
    let f = x.f;
    if f.status != "failed" {
        return None;
    }
    let reason = f.error.as_deref().map(describe::short_reason);
    let invalid = !of_type(x.c.events, &["content_validation_failed"]).is_empty();
    let soundtrack = x.music_not_video();
    let what = if soundtrack {
        let audio = x.kind_count("audio");
        format!(
            "We picked a soundtrack instead of the {}. The release name has the title in it, so it scored as a match. It's {}, and Kobbler can't put music into a {}.",
            if x.kind == Kind::Movie {
                "film"
            } else {
                "video"
            },
            counted(audio, "music file", "music files").to_lowercase(),
            x.kind.noun()
        )
    } else if f.turned_down {
        match &reason {
            Some(r) => format!("Kobbler couldn't import it: {r}."),
            None => "Kobbler couldn't import it.".into(),
        }
    } else if invalid {
        format!(
            "There was nothing usable in it{}.",
            reason
                .as_deref()
                .map(|r| format!(": {r}"))
                .unwrap_or_default()
        )
    } else {
        format!(
            "The download didn't finish{}.",
            reason
                .as_deref()
                .map(|r| format!(": {r}"))
                .unwrap_or_default()
        )
    };
    let did = if f.researched {
        let mut did = format!(
            "Blocked this release for {} and searched again straight away.",
            x.want_name()
        );
        if let Some((_, title)) = &x.c.worked {
            did.push_str(&format!(" Later we got {title}."));
        }
        did
    } else if f.watch_pattern_id.is_some() {
        "Kobbler is still watching for it, so the next search will try another release.".into()
    } else {
        "Nothing yet: this was a one-off grab.".into()
    };
    let mut actions = Vec::new();
    let you_can = if x.c.worked.is_some() {
        let mut s = "Nothing, this one sorted itself out.".to_string();
        if soundtrack {
            s.push_str(
                " If soundtracks keep slipping through, tell kobload to skip them for movies.",
            );
        }
        s
    } else if f.turned_down && !soundtrack {
        actions.push(Action {
            label: "Send to Kobbler again".into(),
            action: "reingest".into(),
        });
        "Send it to Kobbler again if you fixed something on its side, or pick another release."
            .into()
    } else {
        "Pick another release.".into()
    };
    if soundtrack {
        actions.push(Action {
            label: "Skip soundtracks for movies".into(),
            action: "skip_soundtracks".into(),
        });
    }
    if x.c.worked.is_none() {
        actions.push(Action {
            label: "Pick another release".into(),
            action: "pick_another".into(),
        });
    }
    Some(Problem {
        what,
        did,
        you_can,
        actions,
    })
}

fn release_card(x: &Ctx) -> ReleaseCard {
    let q = &x.parsed.quality;
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut push = |k: &str, v: Option<String>| {
        if let Some(v) = v.filter(|v| !v.is_empty()) {
            fields.push((k.to_string(), v));
        }
    };
    push("Picture", q.resolution.clone());
    let source = q
        .source
        .as_deref()
        .map(|s| match describe::source_name(s).as_str() {
            "WEB-DL" | "WEB" => "Web download".to_string(),
            "WEBRip" => "Web capture".to_string(),
            other => other.to_string(),
        });
    let service = q.streaming_service.as_deref().map(describe::service_name);
    push(
        "Source",
        match (source, service) {
            (Some(s), Some(svc)) => Some(format!("{s} ({svc})")),
            (s, svc) => s.or(svc),
        },
    );
    let mut sound = q.audio.as_deref().map(describe::audio_name);
    if x.parsed.flags.is_atmos {
        sound = Some(match sound {
            Some(s) => format!("{s}, Atmos"),
            None => "Atmos".into(),
        });
    }
    push("Sound", sound);
    push("Video", q.codec.as_deref().map(describe::codec_name));
    push("Released by", x.parsed.release_group.clone());
    let site = describe::indexer(x.f);
    let age = describe::published(x.f).map(|p| {
        format::apart(p, x.f.created_at)
            .replace(" earlier", " old")
            .replace(" later", " old")
    });
    push(
        "Found on",
        match (site, age) {
            (Some(s), Some(a)) => Some(format!("{s}, {a}")),
            (s, _) => s,
        },
    );
    ReleaseCard {
        name: x.f.name.clone(),
        fields,
    }
}

fn files(f: &Facts) -> Vec<FileRow> {
    let files: Vec<ScannedFile> = f
        .files_json
        .as_ref()
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    files
        .into_iter()
        .map(|file| {
            let role = file
                .classification
                .as_ref()
                .and_then(|c| serde_json::to_value(&c.role).ok())
                .and_then(|v| v.as_str().map(str::to_string));
            let kind = match role.as_deref() {
                Some("main_content" | "alternate_format" | "unknown") | None => {
                    super::events::file_kind(&file.extension).to_string()
                }
                Some(other) => other.replace('_', " "),
            };
            let name = file
                .relative_path
                .rsplit(['/', '!'])
                .next()
                .unwrap_or(&file.relative_path)
                .to_string();
            FileRow {
                name,
                size: file.size,
                kind,
            }
        })
        .collect()
}

pub fn build(c: &Context) -> Story {
    let f = c.facts;
    let parsed = describe::parsed(f);
    let kind = describe::kind(f, &parsed);
    let x = Ctx {
        c,
        f,
        title: describe::title(&parsed),
        parsed,
        kind,
    };
    let mut steps = vec![asked(&x)];
    steps.extend(picked(&x));
    steps.extend(downloaded(&x));
    steps.extend(checked(&x));
    steps.extend(handed(&x));
    steps.extend(retried(&x));
    steps.extend(tidied(&x));
    if describe::is_paused(f)
        && let Some(p) = of_type(c.events, &["paused"]).last()
        && !steps.iter().any(|s| s.kind == "downloaded")
    {
        steps.push(Step {
            kind: "paused",
            at: p.created_at,
            until: None,
            tone: Tone::Warn,
            title: "Paused".into(),
            body: p
                .message
                .clone()
                .unwrap_or_else(|| "It starts again when you resume it.".into()),
            chips: Vec::new(),
            links: Vec::new(),
            event_ids: vec![p.id],
        });
    }
    // Order by time, keeping the asked step first even when events share its timestamp.
    steps[1..].sort_by_key(|s| s.at);
    Story {
        problem: problem(&x),
        release: Some(release_card(&x)),
        files: files(f),
        same_title: c.same_title.clone(),
        steps,
    }
}
