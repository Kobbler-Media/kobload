//! Home: one request that says whether everything works, what is happening and what
//! happened.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::describe;
use super::format;
use super::speed_chart::{self, SpeedSeries};
use super::types::{Kind, Link, Pill, Tone};
use super::view::{self, Row};
use crate::repositories::Result;
use crate::repositories::downloads::{self as downloads_repo, story as story_repo, throughput};
use crate::repositories::engine_traffic::{self, Purpose};
use crate::state::AppState;

const DAYS_SHOWN: i64 = 14;
const RECENT_SHOWN: i64 = 8;
const RECENT_DAYS: i64 = 3;
const NEEDS_LOOK_SHOWN: usize = 2;

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Range {
    #[default]
    Today,
    #[serde(rename = "7d")]
    Week,
    #[serde(rename = "30d")]
    Month,
}

#[derive(Debug, Clone, Serialize)]
pub struct StreamRow {
    pub title: String,
    pub kind: Kind,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live_bps: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LookItem {
    pub id: Uuid,
    pub kind: &'static str,
    pub title: String,
    pub pill: Pill,
    pub body: String,
    pub action: Link,
}

#[derive(Debug, Clone, Serialize)]
pub struct NeedsLook {
    pub items: Vec<LookItem>,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DayTotal {
    pub date: String,
    pub bytes: i64,
    /// What the usenet engine streamed that day; `bytes` is downloads only.
    pub streamed: i64,
    pub finished: i64,
    pub failed: i64,
}

/// Downloads from every downloader, and what the usenet engine streamed beside them.
#[derive(Debug, Clone, Serialize)]
pub struct SpeedSummary {
    pub range: Range,
    #[serde(flatten)]
    pub downloads: SpeedSeries,
    pub streams: SpeedSeries,
}

#[derive(Debug, Clone, Serialize)]
pub struct Recent {
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub tone: Tone,
    pub text: String,
    pub sub: String,
    pub href: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Connection {
    pub area: &'static str,
    pub summary: String,
    pub pill: Pill,
    pub href: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Overview {
    pub headline: String,
    pub sub: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused: Option<crate::services::pause::PauseView>,
    pub active: Vec<Row>,
    pub queued: Vec<Row>,
    pub streams: Vec<StreamRow>,
    pub needs_look: NeedsLook,
    pub days: Vec<DayTotal>,
    pub speed: SpeedSummary,
    pub recent: Vec<Recent>,
    pub connections: Vec<Connection>,
}

fn number_word(n: usize) -> String {
    [
        "No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten",
    ]
    .get(n)
    .map_or_else(|| n.to_string(), |w| (*w).to_string())
}

fn things(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", number_word(n), if n == 1 { one } else { many })
}

async fn in_flight(state: &AppState, now: OffsetDateTime) -> Result<(Vec<Row>, Vec<Row>)> {
    let options = downloads_repo::DownloadListOptions {
        limit: 100,
        status: Some(
            ["submitting", "queued", "downloading", "pending_retry"]
                .map(String::from)
                .to_vec(),
        ),
        ..Default::default()
    };
    let mut items = downloads_repo::fetch_download_list(&state.pool, options)
        .await?
        .items;
    items.reverse();
    let rows = view::rows(&state.pool, items, now).await?;
    Ok(rows.into_iter().partition(|r| {
        r.item.status == "downloading"
            && r.extras.started_at.is_some()
            && r.extras.pill.label != "Paused"
    }))
}

async fn streams(state: &AppState) -> Vec<StreamRow> {
    let mut out = Vec::new();
    if let Some(engine) = state.debrid_providers.usenet_engine()
        && let Ok(status) = engine.status().await
    {
        for s in status
            .streams
            .iter()
            .filter(|s| s.kind != usenet_proto::StreamKind::Preloading)
        {
            let kind_name = crate::parsing::guess_media_kind(&s.name);
            let parsed = crate::parsing::parse_release(&s.name, kind_name);
            out.push(StreamRow {
                title: describe::title(&parsed),
                kind: Kind::from_media_kind(kind_name),
                source: "usenet".into(),
                position_ms: None,
                live_bps: s.speed_bps.and_then(|b| i64::try_from(b).ok()),
            });
        }
    }
    if let Ok(plays) = story_repo::playing_streams(&state.pool).await {
        for p in plays {
            if out.iter().any(|s| s.title == p.title) {
                continue;
            }
            out.push(StreamRow {
                kind: Kind::parse(&p.kind).unwrap_or_else(|| Kind::from_media_kind(&p.kind)),
                title: p.title,
                source: p.source,
                position_ms: None,
                live_bps: None,
            });
        }
    }
    out
}

async fn needs_look(state: &AppState) -> Result<NeedsLook> {
    let mut open = crate::repositories::review::list_open(&state.pool).await?;
    // A grab that may be wrong needs the user more than a release that never came.
    open.sort_by_key(|i| i.kind == "missed");
    let wants: Vec<Uuid> = open.iter().map(|i| i.watch_pattern_id).collect();
    let titles: HashMap<Uuid, String> = story_repo::want_titles(&state.pool, &wants)
        .await?
        .into_iter()
        .collect();
    let items = open
        .iter()
        .take(NEEDS_LOOK_SHOWN)
        .map(|item| {
            let title = titles
                .get(&item.watch_pattern_id)
                .cloned()
                .unwrap_or_else(|| "A wanted item".into());
            let href = format!("/wanted?review={}", item.id);
            if item.kind == "missed" {
                let near = item
                    .detail
                    .get("candidates")
                    .or_else(|| item.detail.get("near_misses"))
                    .and_then(|v| v.as_array())
                    .map_or(0, Vec::len);
                let body = if near > 0 {
                    format!(
                        "Nothing matched in time. We found {} you could pick from.",
                        things(near, "near miss", "near misses").to_lowercase()
                    )
                } else {
                    "Nothing matched in time.".into()
                };
                LookItem {
                    id: item.id,
                    kind: "missed",
                    title,
                    pill: Pill::new("Not found in time", Tone::Warn),
                    body,
                    action: Link::new("See near misses", href),
                }
            } else {
                LookItem {
                    id: item.id,
                    kind: "doubtful",
                    title,
                    pill: Pill::new("Not sure", Tone::Warn),
                    body: "We grabbed a release but the name doesn't fully match. Worth a quick check."
                        .into(),
                    action: Link::new("Check it", href),
                }
            }
        })
        .collect();
    Ok(NeedsLook {
        items,
        total: open.len() as i64,
    })
}

async fn days(state: &AppState, today: Date) -> Result<Vec<DayTotal>> {
    let since = today - Duration::days(DAYS_SHOWN - 1);
    let bytes: HashMap<Date, i64> = throughput::days_since(&state.pool, since)
        .await?
        .into_iter()
        .map(|d| (d.day, d.bytes))
        .collect();
    let streamed: HashMap<Date, i64> = engine_traffic::streamed_days_since(&state.pool, since)
        .await?
        .into_iter()
        .collect();
    let counts: HashMap<Date, (i64, i64)> = story_repo::day_counts(&state.pool, since)
        .await?
        .into_iter()
        .map(|c| (c.day, (c.finished, c.failed)))
        .collect();
    Ok((0..DAYS_SHOWN)
        .map(|i| {
            let day = since + Duration::days(i);
            let (finished, failed) = counts.get(&day).copied().unwrap_or((0, 0));
            DayTotal {
                date: day.to_string(),
                bytes: bytes.get(&day).copied().unwrap_or(0),
                streamed: streamed.get(&day).copied().unwrap_or(0),
                finished,
                failed,
            }
        })
        .collect())
}

pub async fn speed(state: &AppState, range: Range, now: OffsetDateTime) -> Result<SpeedSummary> {
    let since = speed_chart::range_start(range, now);
    let downloads = throughput::minutes_since(&state.pool, since).await?;
    let streams = engine_traffic::minutes_since(&state.pool, Purpose::Stream, since).await?;
    Ok(SpeedSummary {
        range,
        downloads: speed_chart::series(&downloads, since, now),
        streams: speed_chart::series(&streams, since, now),
    })
}

async fn recent(state: &AppState, now: OffsetDateTime) -> Result<Vec<Recent>> {
    let ids = story_repo::ended_since(&state.pool, now - Duration::days(RECENT_DAYS), RECENT_SHOWN)
        .await?;
    let loaded = view::load(&state.pool, &ids).await?;
    Ok(ids
        .iter()
        .filter_map(|id| {
            let f = loaded.facts(*id)?;
            let extras = loaded.extras(*id, now)?;
            if describe::repeat_of(f).is_some() {
                return None;
            }
            let title = extras.title.clone();
            let at = f.finished_at.unwrap_or(f.updated_at);
            let (tone, text, sub) = if f.status == "failed" {
                let text = if f.turned_down {
                    format!("Kobbler turned down {title}.")
                } else {
                    format!("{title} didn't download.")
                };
                let sub = extras.note.as_ref().map_or_else(
                    || "Open it to see what happened.".into(),
                    |n| n.text.clone(),
                );
                (Tone::Err, text, sub)
            } else {
                let mut parts: Vec<String> = Vec::new();
                if let Some(site) = describe::indexer(f) {
                    parts.push(format!("Found on {site}."));
                }
                if let (Some(size), Some(took)) = (describe::size(f), view::took(f)) {
                    let mut s = format!(
                        "{} in {}",
                        format::bytes(size),
                        format::short_duration(took)
                    );
                    if let Some(avg) = f.avg_rate_bps.filter(|a| *a > 0) {
                        s.push_str(&format!(", {} on average", format::rate(avg)));
                    }
                    parts.push(format!("{s}."));
                }
                if let Some(note) = &extras.note {
                    parts.push(note.text.clone());
                }
                let text = if f.import_confirmed_at.is_some() {
                    format!("{title} is in Kobbler.")
                } else {
                    format!("{title} finished downloading.")
                };
                (Tone::Ok, text, parts.join(" "))
            };
            Some(Recent {
                at,
                tone,
                text,
                sub,
                href: format!("/downloads/{id}"),
            })
        })
        .collect())
}

async fn connections(state: &AppState, now: OffsetDateTime) -> Result<Vec<Connection>> {
    let mut out = Vec::new();
    let usenet = match state.debrid_providers.usenet_engine() {
        None => Connection {
            area: "usenet",
            summary: "The usenet engine isn't set up".into(),
            pill: Pill::new("Off", Tone::Neutral),
            href: "/settings/downloaders".into(),
        },
        Some(engine) => match engine.status().await {
            Ok(status) => {
                let max: usize = status.providers.iter().map(|p| p.max).sum();
                let failing = status.providers.iter().find(|p| p.failing);
                Connection {
                    area: "usenet",
                    summary: format!(
                        "{}, {max} connections",
                        things(status.providers.len(), "account", "accounts")
                    ),
                    pill: match failing {
                        Some(p) => Pill::new(format!("{} failing", p.host), Tone::Err),
                        None if status.providers.is_empty() => Pill::new("No accounts", Tone::Warn),
                        None => Pill::new("All answering", Tone::Ok),
                    },
                    href: "/settings/downloaders".into(),
                }
            }
            Err(_) => Connection {
                area: "usenet",
                summary: "The usenet engine isn't answering".into(),
                pill: Pill::new("Not answering", Tone::Err),
                href: "/troubleshoot".into(),
            },
        },
    };
    out.push(usenet);

    let sources = story_repo::source_counts(&state.pool).await?;
    out.push(Connection {
        area: "sources",
        summary: if sources.total == 0 {
            "No places to search yet".into()
        } else {
            format!("{} of {} turned on", sources.enabled, sources.total)
        },
        pill: if sources.total == 0 {
            Pill::new("None yet", Tone::Neutral)
        } else if sources.failing > 0 {
            Pill::new(format!("{} having trouble", sources.failing), Tone::Warn)
        } else {
            Pill::new("All answering", Tone::Ok)
        },
        href: "/settings/sources".into(),
    });

    let debrid = story_repo::debrid_accounts(&state.pool).await?;
    out.push(match debrid.first() {
        None => Connection {
            area: "debrid",
            summary: "No debrid account".into(),
            pill: Pill::new("Off", Tone::Neutral),
            href: "/settings/downloaders".into(),
        },
        Some(account) => Connection {
            area: "debrid",
            summary: match account.expires_at {
                Some(at) => format!("{} premium until {}", account.name, format::day(at)),
                None => account.name.clone(),
            },
            pill: if account.error.is_some() {
                Pill::new("Needs a look", Tone::Warn)
            } else if account.premium == Some(false)
                || account.expires_at.is_some_and(|at| at <= now)
            {
                Pill::new("Not premium", Tone::Warn)
            } else {
                Pill::new("Ready", Tone::Ok)
            },
            href: "/settings/downloaders".into(),
        },
    });

    let heard = story_repo::kobbler_last_heard(&state.pool).await?;
    out.push(match heard {
        None => Connection {
            area: "kobbler",
            summary: "Not heard from yet".into(),
            pill: Pill::new("Waiting", Tone::Neutral),
            href: "/settings/connections".into(),
        },
        Some((at, failed)) => Connection {
            area: "kobbler",
            summary: format!(
                "Last heard {}",
                format::apart(at, now).replace(" earlier", " ago")
            ),
            pill: if failed {
                Pill::new("Not answering", Tone::Err)
            } else {
                Pill::new("Connected", Tone::Ok)
            },
            href: "/settings/connections".into(),
        },
    });
    Ok(out)
}

fn trouble(c: &Connection) -> String {
    match c.area {
        "usenet" if c.pill.label == "Not answering" => "the usenet engine isn't answering".into(),
        "usenet" => format!("a usenet account is failing ({})", c.pill.label),
        "kobbler" => "Kobbler isn't answering".into(),
        _ => format!("{} needs a look", c.area),
    }
}

pub async fn build(state: &AppState, range: Range) -> Result<Overview> {
    let now = OffsetDateTime::now_utc();
    let pause = crate::services::pause::view(&state.pool).await;
    let (active, queued) = in_flight(state, now).await?;
    let connections = connections(state, now).await?;
    let needs_look = needs_look(state).await?;
    let broken: Vec<&Connection> = connections
        .iter()
        .filter(|c| c.pill.tone == Tone::Err)
        .collect();

    let headline = if let Some(first) = broken.first() {
        format!("Something needs you: {}.", trouble(first))
    } else if pause.paused {
        "Downloads are paused.".to_string()
    } else if active.is_empty() {
        "All good. Nothing downloading right now.".to_string()
    } else {
        format!(
            "All good. {} on the go.",
            things(active.len(), "download", "downloads")
        )
    };
    let wanted = match usize::try_from(needs_look.total).unwrap_or(usize::MAX) {
        0 => "Nothing in Wanted needs you.".to_string(),
        n => format!(
            "{} in Wanted could use a look when you have a minute.",
            things(n, "thing", "things")
        ),
    };
    let sub = if broken.is_empty() {
        format!("Nothing is broken. {wanted}")
    } else {
        format!(
            "{} waiting. {wanted}",
            things(active.len() + queued.len(), "download is", "downloads are")
        )
    };

    Ok(Overview {
        headline,
        sub,
        paused: pause.paused.then_some(pause),
        active,
        queued,
        streams: streams(state).await,
        needs_look,
        days: days(state, now.date()).await?,
        speed: speed(state, range, now).await?,
        recent: recent(state, now).await?,
        connections,
    })
}
