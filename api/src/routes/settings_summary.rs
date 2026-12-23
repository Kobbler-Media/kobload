//! What each row of the Settings hub says: one line about the thing and one pill, so the hub
//! loads in one request instead of one per card.

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use time::OffsetDateTime;

use crate::auth::require_auth;
use crate::repositories::{
    RepositoryError, auth as auth_repo, clients, debrid_accounts, quality_profiles, usenet_servers,
    watch as watch_repo, webhooks,
};
use crate::services::story::types::{Pill, Tone};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/settings/summary", get(summary))
}

#[derive(Debug, Serialize)]
struct Usage {
    used: i64,
    max: i64,
}

#[derive(Debug, Serialize)]
struct Row {
    id: String,
    href: String,
    title: String,
    sub: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pill: Option<Pill>,
    #[serde(skip_serializing_if = "Option::is_none")]
    usage: Option<Usage>,
}

#[derive(Debug, Serialize)]
struct Section {
    id: &'static str,
    rows: Vec<Row>,
}

#[derive(Debug, Serialize)]
struct Summary {
    sections: Vec<Section>,
}

fn row(
    section: &str,
    id: impl ToString,
    title: impl Into<String>,
    sub: impl Into<String>,
    pill: Option<Pill>,
) -> Row {
    let id = id.to_string();
    Row {
        href: format!("/settings/{section}?id={id}"),
        id,
        title: title.into(),
        sub: sub.into(),
        pill,
        usage: None,
    }
}

fn off() -> Option<Pill> {
    Some(Pill::new("Off", Tone::Neutral))
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

async fn sources(state: &AppState, now: OffsetDateTime) -> Result<Vec<Row>, RepositoryError> {
    Ok(watch_repo::list_indexer_sources(&state.pool)
        .await?
        .into_iter()
        .map(|s| {
            let what = match s.handler_type.as_str() {
                "newznab" => "Usenet index",
                "torznab" | "cardigann" => "Torrent site",
                "prowlarr" | "prowlarr_rss" => "Through Prowlarr",
                other => other,
            };
            let pill = if !s.enabled {
                off()
            } else if s.auth_failed_at.is_some() {
                Some(Pill::new("Sign-in refused", Tone::Err))
            } else if s.consecutive_failures > 3 {
                Some(Pill::new("Not answering", Tone::Err))
            } else if s.consecutive_failures > 0 {
                Some(Pill::new("Failing", Tone::Warn))
            } else if s.rate_limited_until.is_some_and(|u| u > now) {
                Some(Pill::new("Resting", Tone::Warn))
            } else {
                Some(Pill::new("Working", Tone::Ok))
            };
            let mut sub = what.to_string();
            if let Some(limit) = s.api_limit_daily.filter(|l| *l > 0) {
                sub = format!("{sub} · {} of {limit} searches today", s.api_calls_today);
            }
            let mut r = row("sources", s.id, s.name, sub, pill);
            r.usage = s.api_limit_daily.filter(|l| *l > 0).map(|max| Usage {
                used: i64::from(s.api_calls_today),
                max: i64::from(max),
            });
            r
        })
        .collect())
}

async fn downloaders(state: &AppState, now: OffsetDateTime) -> Result<Vec<Row>, RepositoryError> {
    let mut rows = Vec::new();
    for s in usenet_servers::list(&state.pool).await? {
        let role = if s.priority == 0 {
            "main account"
        } else {
            "backup account"
        };
        let sub = [
            s.backbone.clone(),
            Some(plural(s.connections as usize, "connection", "connections")),
            Some(role.to_string()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        let pill = if !s.enabled {
            off()
        } else if s.expires_on.is_some_and(|d| d < now.date()) {
            Some(Pill::new("Expired", Tone::Err))
        } else if s
            .expires_on
            .is_some_and(|d| (d - now.date()).whole_days() <= 14)
        {
            Some(Pill::new("Expires soon", Tone::Warn))
        } else {
            Some(Pill::new("Ready", Tone::Ok))
        };
        rows.push(row("downloaders", s.id, s.name, sub, pill));
    }
    for d in debrid_accounts::list(&state.pool).await? {
        let s = &d.status;
        let (sub, pill) = if !d.enabled {
            ("Debrid".to_string(), off())
        } else if d.provider_type == "torrent" {
            ("Plays torrents without a debrid service".to_string(), None)
        } else if s.error.is_some() {
            (
                "Couldn't check the account".to_string(),
                Some(Pill::new("Check failed", Tone::Warn)),
            )
        } else if s.premium == Some(false) {
            (
                "Not premium".to_string(),
                Some(Pill::new("Not premium", Tone::Err)),
            )
        } else if let Some(at) = s.expires_at {
            let left = (at - now).whole_days();
            let day = at
                .format(time::macros::format_description!(
                    "[day padding:none] [month repr:short] [year]"
                ))
                .unwrap_or_default();
            let tone = match left {
                l if l < 0 => Tone::Err,
                l if l <= 7 => Tone::Warn,
                _ => Tone::Ok,
            };
            (
                format!("Premium until {day}"),
                Some(Pill::new(
                    if left < 0 { "Expired" } else { "Premium" },
                    tone,
                )),
            )
        } else if s.premium == Some(true) {
            ("Premium".to_string(), Some(Pill::new("Premium", Tone::Ok)))
        } else {
            ("Not checked yet".to_string(), None)
        };
        rows.push(row("downloaders", d.id, d.name, sub, pill));
    }
    for c in clients::list_clients(&state.pool).await? {
        let what = match c.client_type.as_str() {
            "sabnzbd" => "SABnzbd",
            "transmission" => "Transmission",
            "usenet" => "Built-in usenet engine",
            "torrent" => "Built-in torrent engine",
            "debrid" => "Debrid",
            other => other,
        };
        let sub = if c.is_default {
            format!("{what} · default for {}", c.protocol)
        } else {
            what.to_string()
        };
        let pill = if c.enabled {
            Some(Pill::new("On", Tone::Ok))
        } else {
            off()
        };
        rows.push(row("downloaders", c.id, c.name, sub, pill));
    }
    Ok(rows)
}

async fn rules(state: &AppState) -> Result<Vec<Row>, RepositoryError> {
    Ok(quality_profiles::list_quality_profiles(&state.pool)
        .await?
        .into_iter()
        .map(|p| {
            let range = match (&p.min_resolution, &p.max_resolution) {
                (Some(min), Some(max)) if min == max => min.clone(),
                (Some(min), Some(max)) => format!("{min} to {max}"),
                (Some(min), None) => format!("{min} or better"),
                (None, Some(max)) => format!("up to {max}"),
                (None, None) => "any picture".to_string(),
            };
            let kind = match p.media_kind.as_str() {
                "movie" => "Movies".to_string(),
                "tv" => "TV".to_string(),
                other => {
                    let mut c = other.chars();
                    c.next()
                        .map(|f| f.to_uppercase().chain(c).collect())
                        .unwrap_or_default()
                }
            };
            let mut sub = format!("{kind} · {range}");
            if p.is_default {
                sub.push_str(" · default");
            }
            row("rules", p.id, p.name, sub, None)
        })
        .collect())
}

async fn connections(state: &AppState) -> Result<Vec<Row>, RepositoryError> {
    let people = auth_repo::list_users(&state.pool).await?.len();
    let keys = auth_repo::list_api_keys(&state.pool)
        .await?
        .into_iter()
        .filter(|k| !k.revoked)
        .count();
    let mut rows = vec![
        row(
            "connections",
            "people",
            "People",
            plural(people, "person can sign in", "people can sign in"),
            None,
        ),
        row(
            "connections",
            "api-keys",
            "API keys",
            plural(keys, "key in use", "keys in use"),
            None,
        ),
    ];
    for hook in webhooks::list(&state.pool).await? {
        let host = reqwest::Url::parse(&hook.url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_else(|| hook.url.clone());
        let pill = if hook.enabled {
            Some(Pill::new("On", Tone::Ok))
        } else {
            off()
        };
        let sub = format!("Webhook · {}", plural(hook.events.len(), "event", "events"));
        rows.push(row("connections", hook.id, host, sub, pill));
    }
    Ok(rows)
}

async fn summary(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let now = OffsetDateTime::now_utc();
    let built = async {
        Ok::<_, RepositoryError>(Summary {
            sections: vec![
                Section {
                    id: "sources",
                    rows: sources(&state, now).await?,
                },
                Section {
                    id: "downloaders",
                    rows: downloaders(&state, now).await?,
                },
                Section {
                    id: "rules",
                    rows: rules(&state).await?,
                },
                Section {
                    id: "connections",
                    rows: connections(&state).await?,
                },
            ],
        })
    }
    .await;
    match built {
        Ok(summary) => Json(summary).into_response(),
        Err(e) => {
            tracing::warn!(error = %e, "Settings summary failed");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
    }
}
