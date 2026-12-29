//! The Wanted screen's view of a want: what it is in words, where it stands, and when kobload
//! looks next, so the browser never derives state from match rows.

use std::collections::HashMap;
use std::sync::LazyLock;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use nats_jobs::MediaWant;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use time::macros::format_description;
use uuid::Uuid;

use super::patterns::{apply_download_state, episode_progress, pattern_detail};
use crate::auth::require_auth;
use crate::repositories::watch::{self as watch_repo, PatternDownloadState, WatchPatternRow};
use crate::review::{due_at, want_label};
use crate::services::protocol::resolve_protocol_config;
use crate::services::story::types::{Kind, Pill, Tone};
use crate::state::AppState;
use crate::watch::{WatchMatchResponse, WatchPatternResponse};

// Mirrors the backlog job's default when a want has no interval of its own.
const DEFAULT_INTERVAL_HOURS: i64 = 24;

static RESOLUTION: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)\b(2160p|1080p|720p|576p|480p|4k)\b").expect("static regex")
});
static SOURCE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(
        r"(?i)\b(web-?dl|webrip|blu-?ray|remux|hdtv|dvdrip|epub|mobi|azw3|pdf|m4b|mp3|flac)\b",
    )
    .expect("static regex")
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WantState {
    Looking,
    Holding,
    NotOut,
    Downloading,
    Improving,
    Have,
    Paused,
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub have: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Excluded {
    pub key: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WantedItem {
    #[serde(flatten)]
    pub pattern: WatchPatternResponse,
    pub title: String,
    pub kind: Kind,
    pub what: String,
    pub state: WantState,
    pub state_sentence: String,
    #[serde(with = "time::serde::rfc3339::option")]
    pub next_check_at: Option<OffsetDateTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub have: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
    pub pill: Pill,
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_checked_at: Option<OffsetDateTime>,
    pub search_interval_hours: Option<i32>,
    pub excluded_releases: Vec<Excluded>,
}

#[derive(Debug, Serialize)]
pub struct WantedList {
    pub items: Vec<WantedItem>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct WantedDetail {
    pub pattern: WantedItem,
    pub matches: Vec<WatchMatchResponse>,
}

fn day(at: OffsetDateTime) -> String {
    at.format(format_description!(
        "[weekday repr:short] [day padding:none] [month repr:short]"
    ))
    .unwrap_or_default()
}

fn quality(title: &str) -> Option<String> {
    let parts: Vec<String> = [&*RESOLUTION, &*SOURCE]
        .iter()
        .filter_map(|re| re.find(title).map(|m| m.as_str().to_string()))
        .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

fn episode_tag(season: &str, episode: Option<&str>) -> String {
    let n = |s: &str| s.trim().parse::<u32>().ok();
    match (n(season), episode.and_then(n)) {
        (Some(s), Some(e)) => format!("S{s:02}E{e:02}"),
        (Some(s), None) => format!("Season {s}"),
        _ => format!("Season {season}"),
    }
}

/// The want's name and what part of it is wanted, in words.
fn describe(want: Option<&MediaWant>, patterns: &[String]) -> (String, Kind, String) {
    let Some(want) = want else {
        let title = patterns
            .first()
            .cloned()
            .unwrap_or_else(|| "Something".to_string());
        return (title, Kind::Other, "Search".to_string());
    };
    let kind = Kind::from_media_kind(crate::media::parse_media_kind(want));
    match want {
        MediaWant::TvEpisode {
            show_name,
            season,
            episode,
            ..
        } => (
            format!("{show_name} · {}", episode_tag(season, Some(episode))),
            kind,
            "Episode".to_string(),
        ),
        MediaWant::TvSeason {
            show_name, season, ..
        } => (show_name.clone(), kind, episode_tag(season, None)),
        MediaWant::Movie { title, year, .. } => (
            match year {
                Some(y) => format!("{title} ({y})"),
                None => title.clone(),
            },
            kind,
            "Movie".to_string(),
        ),
        MediaWant::Book { title, author, .. } => (
            title.clone(),
            kind,
            author
                .as_ref()
                .map_or("Book".to_string(), |a| format!("Book by {a}")),
        ),
        MediaWant::Audiobook { title, author, .. } => (
            title.clone(),
            kind,
            author
                .as_ref()
                .map_or("Audiobook".to_string(), |a| format!("Audiobook by {a}")),
        ),
        MediaWant::SportEvent { session_type, .. } => (
            want_label(want),
            kind,
            session_type.clone().unwrap_or_else(|| "Event".to_string()),
        ),
        _ => {
            let noun = kind.noun();
            let mut what = noun.to_string();
            if let Some(first) = what.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            (want_label(want), kind, what)
        }
    }
}

pub(super) fn title(row: &WatchPatternRow) -> String {
    let want: Option<MediaWant> = row
        .media_want
        .clone()
        .and_then(|v| serde_json::from_value(v).ok());
    describe(want.as_ref(), &row.patterns).0
}

fn excluded(row: &WatchPatternRow) -> Vec<Excluded> {
    row.excluded_releases
        .as_ref()
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|e| {
                    let text = |k: &str| e.get(k).and_then(Value::as_str).filter(|s| !s.is_empty());
                    let title = text("release_title");
                    let key = text("info_hash").or(title)?;
                    Some(Excluded {
                        key: key.to_string(),
                        title: title.unwrap_or(key).to_string(),
                        reason: text("reason").map(str::to_string),
                        at: text("at").or(text("excluded_at")).map(str::to_string),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A release we found but wait to take, in case the preferred source turns one up.
struct Hold {
    until: OffsetDateTime,
    waiting_for: &'static str,
}

impl Hold {
    async fn of(state: &AppState, row: &WatchPatternRow) -> Option<Self> {
        let until = watch_repo::get_held_matches_for_pattern(&state.pool, row.id)
            .await
            .ok()?
            .into_iter()
            .filter_map(|m| m.hold_until)
            .min()?;
        let config = resolve_protocol_config(&state.pool, row.media_type_id).await;
        let waiting_for = match config.as_ref().and_then(|c| c.preferred()) {
            Some("torrent") => "torrents",
            Some("debrid") => "debrid",
            _ => "usenet",
        };
        Some(Self { until, waiting_for })
    }

    fn sentence(&self, now: OffsetDateTime) -> String {
        let minutes = ((self.until - now).whole_seconds() + 59) / 60;
        let wait = match minutes {
            ..=0 => return "Found one. Taking it any minute.".to_string(),
            1 => "a minute".to_string(),
            2..=90 => format!("about {minutes} minutes"),
            _ => format!("about {} hours", (minutes + 30) / 60),
        };
        format!(
            "Found one. Giving {} {wait} to turn up a copy before we take it.",
            self.waiting_for
        )
    }
}

struct Standing {
    state: WantState,
    sentence: String,
    next_check_at: Option<OffsetDateTime>,
}

fn standing(
    row: &WatchPatternRow,
    want: Option<&MediaWant>,
    ds: Option<&PatternDownloadState>,
    progress: Option<&Progress>,
    have: Option<&str>,
    hold: Option<&Hold>,
    now: OffsetDateTime,
) -> Standing {
    let active = ds.is_some_and(|d| d.has_active);
    let partial = progress.is_some_and(|p| p.have < p.total);
    let imported = ds.is_some_and(|d| d.has_imported) && !partial;
    let interval = i64::from(
        row.backlog_search_interval_hours
            .map_or(DEFAULT_INTERVAL_HOURS as i32, |h| h.max(1)),
    );
    let last = row.last_backlog_search_at.unwrap_or(row.created_at);
    let next_search = (last + time::Duration::hours(interval)).max(now);
    let hours_away = ((next_search - now).whole_minutes() + 59) / 60;
    let next_words = match hours_away {
        0 => "any minute".to_string(),
        1 => "within the hour".to_string(),
        h => format!("in about {h} hours"),
    };
    let held = have.unwrap_or("a copy");
    if !row.enabled {
        return Standing {
            state: WantState::Paused,
            sentence: "Paused. We won't look for it until you resume it.".to_string(),
            next_check_at: None,
        };
    }
    if active {
        return Standing {
            state: WantState::Downloading,
            sentence: "Downloading now.".to_string(),
            next_check_at: None,
        };
    }
    if imported {
        return match row
            .upgrade_until
            .filter(|u| row.upgrade_allowed && *u > now)
        {
            Some(until) => Standing {
                state: WantState::Improving,
                sentence: format!(
                    "Have {held}. Swapping it if a better one turns up before {}.",
                    day(until)
                ),
                next_check_at: Some(next_search.min(until)),
            },
            None => Standing {
                state: WantState::Have,
                sentence: format!("Have {held}."),
                next_check_at: None,
            },
        };
    }
    if let Some(hold) = hold {
        return Standing {
            state: WantState::Holding,
            sentence: hold.sentence(now),
            next_check_at: Some(hold.until.max(now)),
        };
    }
    let out_at = [row.search_not_before, want.and_then(due_at)]
        .into_iter()
        .flatten()
        .max()
        .filter(|at| *at > now);
    if let Some(at) = out_at {
        return Standing {
            state: WantState::NotOut,
            sentence: format!("Not out until {}. We check as soon as it is.", day(at)),
            next_check_at: Some(at),
        };
    }
    let sentence = match progress.filter(|_| partial) {
        Some(p) => format!(
            "Have {} of {}. Looking for the rest; next check {next_words}.",
            p.have, p.total
        ),
        None => format!("Looking. Next check {next_words}."),
    };
    Standing {
        state: WantState::Looking,
        sentence,
        next_check_at: Some(next_search),
    }
}

fn pill(state: WantState) -> Pill {
    match state {
        WantState::Looking => Pill::new("Looking", Tone::Neutral),
        WantState::Holding => Pill::new("Found, waiting", Tone::Live),
        WantState::NotOut => Pill::new("Not out yet", Tone::Neutral),
        WantState::Downloading => Pill::new("Downloading", Tone::Live),
        WantState::Improving => Pill::new("Have it, could improve", Tone::Ok),
        WantState::Have => Pill::new("Have it", Tone::Ok),
        WantState::Paused => Pill::new("Paused", Tone::Warn),
    }
}

async fn build(
    state: &AppState,
    row: WatchPatternRow,
    ds: Option<&PatternDownloadState>,
) -> WantedItem {
    let now = crate::clock::now_utc();
    let want: Option<MediaWant> = row
        .media_want
        .clone()
        .and_then(|v| serde_json::from_value(v).ok());
    let active = ds.is_some_and(|d| d.has_active);
    let progress = episode_progress(&state.pool, &row, active)
        .await
        .map(|p| Progress {
            have: p.imported,
            total: p.total,
        });
    let have = if ds.is_some_and(|d| d.has_imported) {
        watch_repo::get_best_imported_title_for_pattern(&state.pool, row.id)
            .await
            .ok()
            .flatten()
            .and_then(|t| quality(&t))
    } else {
        None
    };
    let (title, kind, mut what) = describe(want.as_ref(), &row.patterns);
    if let Some(p) = &progress {
        what = format!("{what}, have {} of {}", p.have, p.total);
    }
    let hold = if ds.is_some_and(|d| d.has_held) {
        Hold::of(state, &row).await
    } else {
        None
    };
    let standing = standing(
        &row,
        want.as_ref(),
        ds,
        progress.as_ref(),
        have.as_deref(),
        hold.as_ref(),
        now,
    );
    let mut pattern: WatchPatternResponse = row.clone().into();
    apply_download_state(&mut pattern, ds);
    WantedItem {
        title,
        kind,
        what,
        state: standing.state,
        state_sentence: standing.sentence,
        next_check_at: standing.next_check_at,
        have,
        progress,
        pill: pill(standing.state),
        last_checked_at: row.last_backlog_search_at,
        search_interval_hours: row.backlog_search_interval_hours,
        excluded_releases: excluded(&row),
        pattern,
    }
}

async fn download_state(state: &AppState, id: Uuid) -> PatternDownloadState {
    let pool = &state.pool;
    PatternDownloadState {
        pattern_id: id,
        has_active: watch_repo::pattern_has_active_download(pool, id)
            .await
            .unwrap_or(false),
        has_imported: watch_repo::pattern_has_imported_download(pool, id)
            .await
            .unwrap_or(false),
        has_held: watch_repo::pattern_has_held_match(pool, id)
            .await
            .unwrap_or(false),
    }
}

pub(super) async fn item(state: &AppState, row: WatchPatternRow) -> WantedItem {
    let ds = download_state(state, row.id).await;
    build(state, row, Some(&ds)).await
}

pub(super) async fn items(state: &AppState, rows: Vec<WatchPatternRow>) -> Vec<WantedItem> {
    let states: HashMap<Uuid, PatternDownloadState> =
        watch_repo::batch_pattern_download_state(&state.pool)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|s| (s.pattern_id, s))
            .collect();
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let ds = states.get(&row.id);
        out.push(build(state, row, ds).await);
    }
    out
}

type ApiError = (StatusCode, String);

async fn find(
    state: &AppState,
    headers: &HeaderMap,
    id: Uuid,
) -> Result<WatchPatternRow, ApiError> {
    if require_auth(state, headers).await.is_err() {
        return Err((StatusCode::UNAUTHORIZED, "Unauthorized".to_string()));
    }
    watch_repo::get_pattern_by_id(&state.pool, id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Watch pattern not found".to_string()))
}

pub(super) async fn get_by_id(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<WantedDetail>, ApiError> {
    let row = find(&state, &headers, id).await?;
    let detail = pattern_detail(&state, row.clone()).await?;
    let mut item = item(&state, row).await;
    item.pattern = detail.pattern;
    Ok(Json(WantedDetail {
        pattern: item,
        matches: detail.matches,
    }))
}

#[derive(Debug, Deserialize)]
pub(super) struct UnblockRequest {
    key: String,
}

pub(super) async fn unblock(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(request): Json<UnblockRequest>,
) -> Result<Json<WantedItem>, ApiError> {
    find(&state, &headers, id).await?;
    let removed = watch_repo::remove_excluded_release(&state.pool, id, request.key.trim())
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if !removed {
        return Err((
            StatusCode::NOT_FOUND,
            "That release isn't blocked".to_string(),
        ));
    }
    let row = find(&state, &headers, id).await?;
    Ok(Json(item(&state, row).await))
}
