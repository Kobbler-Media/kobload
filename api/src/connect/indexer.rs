use std::sync::LazyLock;

use serde::Serialize;
use serde_json::{Map, Value};
use uuid::Uuid;

use super::{CheckError, CheckResult, Tick, text};
use crate::catalog::Kind;
use crate::indexers::cardigann::site_settings;
use crate::indexers::newznab::{api_url, fetch_caps_at};
use crate::indexers::types::{NewznabCaps, SearchTypeCaps};
use crate::prowlarr::parse_api_limits;
use crate::repositories::watch::{self as watch_repo, IndexerSourceRow};
use crate::state::AppState;
use crate::vpn::{Traffic, via};

static NEWZNAB_ERROR: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r#"<error[^>]*\bcode="(\d+)"[^>]*?(?:description="([^"]*)")?"#)
        .expect("static regex")
});

const OWN_KEYS: [&str; 4] = ["handler_type", "definition", "base_url", "name"];

#[derive(Debug, Serialize)]
struct ApiLimits {
    used: i32,
    max: i32,
    grabs_used: i32,
    grabs_max: i32,
}

pub(super) async fn check(
    state: &AppState,
    kind: Kind,
    fields: Map<String, Value>,
    existing_id: Option<Uuid>,
) -> Result<CheckResult, CheckError> {
    let saved = match existing_id {
        Some(id) => Some(
            watch_repo::get_indexer_source_by_id(&state.pool, id)
                .await?
                .ok_or(CheckError::NotFound)?,
        ),
        None => None,
    };
    let handler = text(&fields, "handler_type")
        .or_else(|| saved.as_ref().map(|s| s.handler_type.clone()))
        .unwrap_or_else(|| {
            if kind == Kind::TorrentSite {
                "cardigann".into()
            } else {
                "newznab".into()
            }
        });
    match handler.as_str() {
        "newznab" | "torznab" => newznab(state, &fields, saved.as_ref()).await,
        "cardigann" => cardigann(state, &fields, saved.as_ref()).await,
        other => Err(CheckError::Invalid(format!(
            "{other} sources are checked from their own settings page"
        ))),
    }
}

fn saved_config<'a>(saved: Option<&'a IndexerSourceRow>, key: &str) -> Option<&'a str> {
    saved
        .and_then(|s| s.handler_config.get(key))
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty())
}

fn host_of(url: &str) -> String {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| url.to_string())
}

fn abilities(caps: &NewznabCaps) -> Vec<String> {
    let describe = |what: &str, c: &SearchTypeCaps, ids: &[(&str, &str)]| {
        c.available.then(|| {
            let by: Vec<&str> = ids
                .iter()
                .filter(|(param, _)| c.params.iter().any(|p| p == param))
                .map(|(_, label)| *label)
                .collect();
            if by.is_empty() {
                what.to_string()
            } else {
                format!("{what} by {}", by.join(", "))
            }
        })
    };
    [
        describe(
            "TV",
            &caps.tv_search,
            &[
                ("tvdbid", "TVDB id"),
                ("tmdbid", "TMDB id"),
                ("imdbid", "IMDb id"),
                ("season", "season"),
            ],
        ),
        describe(
            "films",
            &caps.movie_search,
            &[("imdbid", "IMDb id"), ("tmdbid", "TMDB id")],
        ),
        describe("books", &caps.book_search, &[]),
        describe("music", &caps.audio_search, &[]),
    ]
    .into_iter()
    .flatten()
    .collect()
}

async fn newznab(
    state: &AppState,
    fields: &Map<String, Value>,
    saved: Option<&IndexerSourceRow>,
) -> Result<CheckResult, CheckError> {
    let base_url = text(fields, "base_url")
        .or_else(|| saved_config(saved, "base_url").map(str::to_string))
        .ok_or_else(|| CheckError::Invalid("A site needs its API address".into()))?;
    // A saved key only goes back to the address it was saved for.
    let api_key = text(fields, "api_key").or_else(|| {
        saved_config(saved, "api_key")
            .filter(|_| {
                saved_config(saved, "base_url")
                    .is_some_and(|b| b.trim_end_matches('/') == base_url.trim_end_matches('/'))
            })
            .map(str::to_string)
    });
    let host = host_of(&base_url);

    let caps = match fetch_caps_at(&state.http_client, &base_url, api_key.as_deref()).await {
        Ok(caps) => caps,
        Err(e) => {
            return Ok(CheckResult::refused(
                &format!("Couldn't reach {host}"),
                e.message,
            ));
        }
    };
    let mut result = CheckResult {
        ok: true,
        ..Default::default()
    };
    result.ticks.push(Tick::ok(format!("Reached {host}")));
    let can = abilities(&caps);
    result.ticks.push(if can.is_empty() {
        Tick::failed(
            "No search abilities listed",
            "The site's caps answer lists no searches.",
        )
    } else {
        Tick::ok(format!("Searches {}", can.join("; ")))
    });
    result.detect("caps", &caps);

    let mut query = vec![("t", "search"), ("limit", "1")];
    if let Some(key) = api_key.as_deref() {
        query.push(("apikey", key));
    }
    let body = match state
        .http_client
        .get(api_url(&base_url))
        .query(&query)
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => resp.text().await.unwrap_or_default(),
        Ok(resp) => {
            result.ok = false;
            result.ticks.push(Tick::failed(
                "Search refused",
                format!("{host} answered {}", resp.status()),
            ));
            return Ok(result);
        }
        Err(e) => {
            result.ok = false;
            result
                .ticks
                .push(Tick::failed("Search failed", e.without_url().to_string()));
            return Ok(result);
        }
    };
    if let Some(error) = NEWZNAB_ERROR.captures(&body) {
        result.ok = false;
        let description = error
            .get(2)
            .map(|m| m.as_str())
            .unwrap_or("no reason given");
        result.ticks.push(Tick::failed(
            "The API key was refused",
            format!("{host} said: {description} (code {})", &error[1]),
        ));
        return Ok(result);
    }
    result.ticks.push(Tick::ok("Signed in"));
    let limits = parse_api_limits(&body);
    if let Some(l) = &limits {
        result.ticks.push(Tick::ok(format!(
            "Used {} of {} searches today",
            l.api_current, l.api_max
        )));
        result.detect(
            "api_limits",
            ApiLimits {
                used: l.api_current,
                max: l.api_max,
                grabs_used: l.grab_current,
                grabs_max: l.grab_max,
            },
        );
    }

    if let Some(source) = saved {
        let caps_json = serde_json::to_value(&caps).unwrap_or_default();
        watch_repo::update_indexer_caps(&state.pool, source.id, &caps_json).await?;
        if let Some(l) = limits {
            watch_repo::update_api_limits_from_response(
                &state.pool,
                source.id,
                l.api_current,
                l.api_max,
            )
            .await?;
        }
    }
    Ok(result)
}

async fn cardigann(
    state: &AppState,
    fields: &Map<String, Value>,
    saved: Option<&IndexerSourceRow>,
) -> Result<CheckResult, CheckError> {
    let definition = text(fields, "definition")
        .or_else(|| saved_config(saved, "definition").map(str::to_string))
        .ok_or_else(|| CheckError::Invalid("A torrent site needs its definition".into()))?;
    let Some(def) = state
        .definitions
        .get(&definition)
        .map(|d| d.value().clone())
    else {
        return Err(CheckError::UnknownEntry(definition));
    };
    let mut config = saved
        .map(|s| site_settings(&s.handler_config))
        .unwrap_or_default();
    for (key, value) in fields {
        if OWN_KEYS.contains(&key.as_str()) {
            continue;
        }
        if let Some(v) = text(fields, key) {
            config.insert(key.clone(), v);
        } else if let Value::Bool(b) = value {
            config.insert(key.clone(), b.to_string());
        }
    }
    let engine = cardigann::CardigannEngine::new(via(Traffic::Indexers, &state.http_client));
    if let Err(e) = engine.test_login(&def, &config).await {
        let title = format!("Couldn't sign in to {}", def.name);
        return Ok(CheckResult::refused(&title, e.to_string()));
    }
    let mut result = CheckResult::default();
    if def.login.is_some() {
        result
            .ticks
            .push(Tick::ok(format!("Signed in to {}", def.name)));
    }
    let newest = match engine.rss(&def, &config).await {
        Ok(found) if found.is_empty() => Tick::failed(
            "Nothing found",
            "The site answered, but its list of new releases is empty.",
        ),
        Ok(found) => {
            result.ok = true;
            Tick::ok(format!("Found {} releases", found.len()))
        }
        Err(e) => Tick::failed("Search failed", e.to_string()),
    };
    result.ticks.push(newest);
    Ok(result)
}
