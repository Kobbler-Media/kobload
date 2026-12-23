use std::time::Duration;

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{CheckError, CheckResult, Tick, text};
use crate::repositories::clients;
use crate::state::AppState;
use crate::types::DownloadClientConfig;

const VERSION_TIMEOUT: Duration = Duration::from_secs(5);

fn label(client_type: &str) -> &str {
    match client_type {
        "sabnzbd" => "SABnzbd",
        "transmission" => "Transmission",
        "usenet" => "the usenet engine",
        "torrent" => "the torrent engine",
        other => other,
    }
}

pub(super) async fn check(
    state: &AppState,
    fields: Map<String, Value>,
    existing_id: Option<Uuid>,
) -> Result<CheckResult, CheckError> {
    let saved = match existing_id {
        Some(id) => Some(
            clients::get_client_by_id(&state.pool, id)
                .await?
                .ok_or(CheckError::NotFound)?,
        ),
        None => None,
    };
    let now = time::OffsetDateTime::now_utc();
    let mut client = saved.unwrap_or_else(|| DownloadClientConfig {
        id: Uuid::nil(),
        name: String::new(),
        client_type: String::new(),
        protocol: String::new(),
        base_url: String::new(),
        api_key: None,
        username: None,
        password: None,
        category: None,
        download_dir: None,
        is_default: false,
        delete_after_import: false,
        seed_ratio: None,
        seed_time_minutes: None,
        enabled: true,
        created_at: now,
        updated_at: now,
    });
    if let Some(t) = text(&fields, "client_type") {
        client.client_type = t;
    }
    if let Some(url) = text(&fields, "base_url") {
        // Saved secrets only go back to the address they were saved for.
        if url.trim_end_matches('/') != client.base_url.trim_end_matches('/') {
            client.api_key = None;
            client.password = None;
        }
        client.base_url = url;
    }
    for (key, slot) in [
        ("api_key", &mut client.api_key),
        ("username", &mut client.username),
        ("password", &mut client.password),
    ] {
        if let Some(v) = text(&fields, key) {
            *slot = Some(v);
        }
    }
    if client.client_type.is_empty() {
        return Err(CheckError::Invalid("Which download app is this?".into()));
    }
    let Some(handler) = state.download_clients.get(&client.client_type) else {
        return Err(CheckError::Invalid(format!(
            "Unknown download app {}",
            client.client_type
        )));
    };
    let name = label(&client.client_type).to_string();
    let tested = handler.test_connection(&state.http_client, &client).await;
    if !tested.success {
        return Ok(CheckResult::refused(
            &format!("Couldn't reach {name}"),
            tested.message,
        ));
    }
    let mut result = CheckResult {
        ok: true,
        ..Default::default()
    };
    let version = version(&state.http_client, &client).await;
    result.ticks.push(match &version {
        Some(v) => Tick::ok(format!("Reached {name} {v}")),
        None => Tick::ok(format!("Reached {name}")),
    });
    result.detect("version", version);
    Ok(result)
}

async fn version(http: &reqwest::Client, client: &DownloadClientConfig) -> Option<String> {
    let base = client.base_url.trim_end_matches('/');
    match client.client_type.as_str() {
        "sabnzbd" => {
            let reply: Value = http
                .get(format!("{base}/api"))
                .query(&[
                    ("mode", "version"),
                    ("output", "json"),
                    ("apikey", client.api_key.as_deref().unwrap_or_default()),
                ])
                .timeout(VERSION_TIMEOUT)
                .send()
                .await
                .ok()?
                .json()
                .await
                .ok()?;
            reply["version"].as_str().map(str::to_string)
        }
        "transmission" => {
            let url = if base.ends_with("/rpc") {
                base.to_string()
            } else {
                format!(
                    "{}/transmission/rpc",
                    base.trim_end_matches("/transmission")
                )
            };
            let body = json!({ "method": "session-get", "arguments": { "fields": ["version"] } });
            let send = |session: Option<String>| {
                let mut req = http.post(&url).json(&body).timeout(VERSION_TIMEOUT);
                if let Some(user) = client.username.as_deref().filter(|u| !u.is_empty()) {
                    req = req.basic_auth(user, client.password.as_deref());
                }
                if let Some(id) = session {
                    req = req.header("X-Transmission-Session-Id", id);
                }
                req.send()
            };
            let mut resp = send(None).await.ok()?;
            if resp.status() == reqwest::StatusCode::CONFLICT {
                let session = resp
                    .headers()
                    .get("X-Transmission-Session-Id")
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string);
                resp = send(session).await.ok()?;
            }
            let reply: Value = resp.json().await.ok()?;
            reply["arguments"]["version"].as_str().map(str::to_string)
        }
        _ => None,
    }
}
