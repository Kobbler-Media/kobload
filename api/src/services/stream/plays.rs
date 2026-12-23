//! The always-on record of plays behind the Streaming page, written whatever the debrid
//! logging switch says. A resolve the user asked for starts (or folds into) a play; its
//! result and Kobbler's outcome report finish it.

use std::sync::LazyLock;

use nats_jobs::types::{
    StreamOutcomeReport, StreamPriority, StreamResolveRequest, StreamResolveResponse,
};
use serde::Serialize;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use tokio::sync::broadcast;
use tracing::warn;
use uuid::Uuid;

use super::StreamSearchError;
use crate::parsing::parse_release;
use crate::repositories::stream_plays::{self as repo, NewPlay, StreamPlay};
use crate::repositories::{hash_index, stream_searches, usenet_releases};

/// A resolve this soon after a failed or unfinished one is the next option of the same play.
const NEXT_OPTION_WITHIN: Duration = Duration::minutes(10);

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlayEvent {
    Created { id: Uuid },
    Updated { id: Uuid },
}

static HUB: LazyLock<broadcast::Sender<PlayEvent>> = LazyLock::new(|| broadcast::channel(256).0);

pub fn subscribe() -> broadcast::Receiver<PlayEvent> {
    HUB.subscribe()
}

fn source_label(source: String) -> String {
    match source.as_str() {
        "bluray" => "Blu-ray".to_string(),
        "webrip" => "WEBRip".to_string(),
        "remux" => "Remux".to_string(),
        _ => source.to_uppercase(),
    }
}

struct Described {
    title: String,
    kind: &'static str,
    quality: Option<String>,
}

fn describe(raw: &str, request: &StreamResolveRequest) -> Described {
    let as_tv = parse_release(raw, "tv");
    let tv = request.episode.is_some() || as_tv.media.as_tv().is_some_and(|t| t.season.is_some());
    let parsed = if tv {
        as_tv
    } else {
        parse_release(raw, "movies")
    };
    let quality = [
        parsed.quality.resolution,
        parsed.quality.source.map(source_label),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ");
    let quality = (!quality.is_empty()).then_some(quality);
    let title = match (&parsed.media, request.episode) {
        (_, Some(ep)) => format!("{} · S{:02}E{:02}", parsed.title, ep.season, ep.episode),
        (nats_jobs::ParsedMedia::Tv(tv), None) => match (tv.season, tv.episodes.first()) {
            (Some(s), Some(e)) => format!("{} · S{s:02}E{e:02}", tv.show_name),
            (Some(s), None) => format!("{} · Season {s}", tv.show_name),
            _ => tv.show_name.clone(),
        },
        (nats_jobs::ParsedMedia::Movie(m), None) => match m.year {
            Some(year) => format!("{} ({year})", m.title),
            None => m.title.clone(),
        },
        _ => parsed.title.clone(),
    };
    let title = if title.trim().is_empty() {
        raw.to_string()
    } else {
        title
    };
    Described {
        title,
        kind: if tv { "tv" } else { "movie" },
        quality,
    }
}

async fn raw_title(pool: &PgPool, request: &StreamResolveRequest) -> Option<String> {
    if let Some(title) = request.release_title.clone().or(request.file_name.clone()) {
        return Some(title);
    }
    if let Some(nzb_ref) = &request.nzb_ref {
        return usenet_releases::get(pool, nzb_ref)
            .await
            .ok()
            .flatten()
            .and_then(|r| r.release_title);
    }
    let key = request.release_key.as_deref()?;
    hash_index::get_original_title(pool, &key.to_lowercase())
        .await
        .ok()
        .flatten()
}

async fn provider(pool: &PgPool, id: Uuid) -> Option<(String, String)> {
    sqlx::query_as("SELECT name, provider_type FROM debrid_providers WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
}

async fn step(pool: &PgPool, id: Uuid, kind: &str, tone: &str, title: &str, body: &str) {
    if let Err(e) = repo::add_step(pool, id, kind, tone, title, body).await {
        warn!(play = %id, error = %e, "Failed to record a play step");
    }
}

/// Starts or folds a play for a resolve the user asked for; warm resolves aren't plays.
pub async fn begin(pool: &PgPool, request: &StreamResolveRequest) -> Option<Uuid> {
    if request.priority.unwrap_or_default() != StreamPriority::User {
        return None;
    }
    let (provider_name, provider_type) = provider(pool, request.debrid_provider_id)
        .await
        .unwrap_or_default();
    let source = match provider_type.as_str() {
        "torrent" => "torrent",
        "usenet" => "usenet",
        _ if request.nzb_ref.is_some() => "usenet",
        _ => "debrid",
    };
    let raw = raw_title(pool, request)
        .await
        .unwrap_or_else(|| "Something without a title".to_string());
    let described = describe(&raw, request);
    let release_key = request.release_key.as_deref().map(str::to_lowercase);
    let search_id = match release_key.as_deref() {
        Some(key) => stream_searches::listing(pool, key, Some(&raw))
            .await
            .ok()
            .flatten(),
        None => None,
    };
    let options_ranked = match search_id {
        Some(id) => stream_searches::get_many(pool, &[id])
            .await
            .ok()
            .and_then(|s| s.first().map(|s| s.options.len() as i32)),
        None => None,
    };
    let fold_key = described.title.to_lowercase();
    let new = NewPlay {
        fold_key: &fold_key,
        title: &described.title,
        kind: described.kind,
        source,
        provider: Some(provider_name.as_str()).filter(|p| !p.is_empty()),
        quality: described.quality.as_deref(),
        release_key: release_key.as_deref(),
        file_id: request.file_id,
        search_id,
        options_ranked,
    };
    let quality = described.quality.as_deref().unwrap_or("another copy");
    let result = match repo::latest_for_title(pool, &fold_key, source).await {
        Ok(Some(play)) => {
            let next_option = matches!(play.outcome.as_str(), "starting" | "failed")
                && play.updated_at > OffsetDateTime::now_utc() - NEXT_OPTION_WITHIN;
            repo::restart(pool, play.id, &new, !next_option)
                .await
                .map(|()| (play.id, next_option, false))
        }
        Ok(None) => repo::insert(pool, &new).await.map(|id| (id, false, true)),
        Err(e) => Err(e),
    };
    let (id, next_option, created) = match result {
        Ok(r) => r,
        Err(e) => {
            warn!(error = %e, "Failed to record a play");
            return None;
        }
    };
    if next_option {
        step(
            pool,
            id,
            "retried",
            "warn",
            "Tried the next option",
            &format!("Trying {quality}."),
        )
        .await;
    } else {
        let ranked = match options_ranked {
            Some(n) => format!(" We ranked {n} options and tried the best one first."),
            None => String::new(),
        };
        let body = format!("Kobbler asked to play {}.{ranked}", described.title);
        step(pool, id, "asked", "neutral", "Asked to play", &body).await;
    }
    let _ = HUB.send(if created {
        PlayEvent::Created { id }
    } else {
        PlayEvent::Updated { id }
    });
    Some(id)
}

pub async fn finish(
    pool: &PgPool,
    play: Option<Uuid>,
    result: &Result<StreamResolveResponse, StreamSearchError>,
) {
    let Some(id) = play else { return };
    match result {
        Ok(resp) if resp.cached => {
            let release_key = resp.release_key.as_deref().map(str::to_lowercase);
            match repo::started(pool, id, release_key.as_deref()).await {
                Ok(ms) => {
                    let title = match ms {
                        Some(ms) => format!("Started in {:.1} s", ms as f64 / 1000.0),
                        None => "Started".to_string(),
                    };
                    let body = format!("Handed {} to Kobbler.", resp.filename);
                    step(pool, id, "handed", "ok", &title, &body).await;
                }
                Err(e) => warn!(play = %id, error = %e, "Failed to record a started play"),
            }
        }
        Ok(_) => {
            step(
                pool,
                id,
                "downloaded",
                "live",
                "Not ready yet",
                "It wasn't cached, so the provider is fetching it before it can play.",
            )
            .await;
        }
        Err(e) => {
            let reason = e.to_string();
            if let Err(e) = repo::failed(pool, id, &reason).await {
                warn!(play = %id, error = %e, "Failed to record a failed play");
            }
            step(
                pool,
                id,
                "turned_down",
                "err",
                "Couldn't play this option",
                &reason,
            )
            .await;
        }
    }
    let _ = HUB.send(PlayEvent::Updated { id });
}

/// Kobbler's word on whether the play worked.
pub async fn reported(pool: &PgPool, report: &StreamOutcomeReport) {
    let Ok(Some(id)) = repo::latest_for_release(pool, &report.release_key.to_lowercase()).await
    else {
        return;
    };
    if report.ok {
        if let Err(e) = repo::started(pool, id, None).await {
            warn!(play = %id, error = %e, "Failed to record a confirmed play");
        }
        step(
            pool,
            id,
            "checked",
            "ok",
            "Playing",
            "Kobbler says it's playing.",
        )
        .await;
    } else {
        let reason = report
            .reason
            .clone()
            .unwrap_or_else(|| "Kobbler couldn't play it".to_string());
        if let Err(e) = repo::failed(pool, id, &reason).await {
            warn!(play = %id, error = %e, "Failed to record a failed play");
        }
        step(
            pool,
            id,
            "turned_down",
            "err",
            "Kobbler couldn't play it",
            &reason,
        )
        .await;
    }
    let _ = HUB.send(PlayEvent::Updated { id });
}

pub fn outcome(play: &StreamPlay) -> &'static str {
    let fresh = play.updated_at
        > OffsetDateTime::now_utc() - Duration::minutes(i64::from(repo::PLAYING_MINUTES));
    match play.outcome.as_str() {
        "failed" => "failed",
        "starting" | "playing" if fresh => "playing",
        _ => "played",
    }
}
