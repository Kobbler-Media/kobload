use std::time::Duration;

use futures::future::join_all;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use tracing::warn;
use uuid::Uuid;

use crate::repositories::{app_settings, clients, usenet_servers};
use crate::types::DownloadClientConfig;

const TIMEOUT: Duration = Duration::from_secs(5);
const SETTING_PREFIX: &str = "usenet_sab_share:";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SabServer {
    pub host: String,
    pub username: String,
    pub connections: i64,
}

// Persisted because a SAB whose API is down may still hold its connections, and a kobload
// restart must not hand them to the engine as well.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct StoredShare {
    base_url: String,
    servers: Vec<SabServer>,
}

#[derive(Deserialize)]
struct ConfigReply {
    config: Servers,
}

#[derive(Deserialize)]
struct Servers {
    #[serde(default)]
    servers: Vec<ServerEntry>,
}

#[derive(Deserialize)]
struct ServerEntry {
    #[serde(default)]
    host: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    connections: serde_json::Value,
    #[serde(default)]
    enable: serde_json::Value,
}

/// A SABnzbd server as its settings page holds it, for copying into kobload. SAB only ever
/// hands out a masked password, so the copy needs the user to type it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SabServerSettings {
    pub name: String,
    pub host: String,
    pub port: i32,
    pub tls: bool,
    pub verify_cert: bool,
    pub username: String,
    pub connections: i32,
    pub priority: i32,
    pub retention_days: Option<i32>,
    pub expires_on: Option<String>,
    pub enabled: bool,
}

#[derive(Deserialize)]
struct SettingsReply {
    config: AllServers,
}

#[derive(Deserialize)]
struct AllServers {
    #[serde(default)]
    servers: Vec<serde_json::Value>,
}

fn settings_of(raw: &serde_json::Value) -> SabServerSettings {
    let text = |key: &str| raw[key].as_str().unwrap_or_default().trim().to_string();
    let num = |key: &str| number(&raw[key]);
    let host = text("host");
    let tls = num("ssl").unwrap_or(0) != 0;
    let name = [text("displayname"), text("name"), host.clone()]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    SabServerSettings {
        name,
        port: num("port")
            .map(|p| p as i32)
            .unwrap_or(if tls { 563 } else { 119 }),
        tls,
        verify_cert: num("ssl_verify").unwrap_or(2) != 0,
        username: text("username"),
        connections: num("connections").unwrap_or(1).clamp(1, 1000) as i32,
        priority: num("priority").unwrap_or(0).max(0) as i32,
        retention_days: num("retention").filter(|d| *d > 0).map(|d| d as i32),
        expires_on: Some(text("expire_date")).filter(|d| !d.is_empty()),
        enabled: num("enable").unwrap_or(1) != 0,
        host,
    }
}

pub async fn server_settings(
    http: &reqwest::Client,
    sab: &DownloadClientConfig,
) -> Result<Vec<SabServerSettings>, String> {
    let reply: SettingsReply = api(http, sab, &[("mode", "get_config"), ("section", "servers")])
        .await?
        .json()
        .await
        .map_err(|e| e.without_url().to_string())?;
    Ok(reply
        .config
        .servers
        .iter()
        .map(settings_of)
        .filter(|s| !s.host.is_empty())
        .collect())
}

#[derive(Deserialize)]
struct QueueReply {
    queue: Queue,
}

#[derive(Deserialize)]
struct Queue {
    #[serde(default)]
    paused: bool,
    #[serde(default)]
    slots: Vec<serde_json::Value>,
}

impl Queue {
    fn working(&self) -> bool {
        self.slots
            .iter()
            .any(|slot| slot_working(slot, self.paused))
    }
}

// Mirrors SABnzbd's own `has_forced_jobs` and `is_empty`: Force jobs download through a global
// pause, and a Grabbing job is still fetching its NZB over HTTP. An unknown status counts as
// working so that a new SAB version errs towards the account cap.
fn slot_working(slot: &serde_json::Value, queue_paused: bool) -> bool {
    let status = slot["status"].as_str().unwrap_or_default();
    !["Paused", "Grabbing", "Deleted"].contains(&status)
        && (!queue_paused || slot["priority"].as_str() == Some("Force"))
}

fn number(value: &serde_json::Value) -> Option<i64> {
    match value {
        serde_json::Value::Number(n) => n.as_i64(),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        serde_json::Value::Bool(b) => Some(i64::from(*b)),
        _ => None,
    }
}

fn setting(id: Uuid) -> String {
    format!("{SETTING_PREFIX}{id}")
}

pub async fn sab_servers(pool: &PgPool, http: &reqwest::Client) -> Vec<SabServer> {
    sab_servers_except(pool, http, None).await
}

// A disabled client is not kobload's to account for, so it is neither read nor counted.
pub async fn sab_servers_except(
    pool: &PgPool,
    http: &reqwest::Client,
    except: Option<Uuid>,
) -> Vec<SabServer> {
    let sabs = match clients::list_clients(pool).await {
        Ok(cs) => cs,
        Err(e) => {
            warn!(error = %e, "Could not list download clients for the usenet cap check");
            return Vec::new();
        }
    };
    join_all(
        sabs.iter()
            .filter(|c| c.client_type == "sabnzbd" && c.enabled && Some(c.id) != except)
            .map(|sab| share(pool, http, sab)),
    )
    .await
    .into_iter()
    .flatten()
    .collect()
}

async fn share(
    pool: &PgPool,
    http: &reqwest::Client,
    sab: &DownloadClientConfig,
) -> Vec<SabServer> {
    match fetch(http, sab).await {
        Ok(servers) => {
            let current = StoredShare {
                base_url: sab.base_url.clone(),
                servers: without_logins(&servers),
            };
            if load(pool, sab).await.as_ref() != Some(&current) {
                save(pool, sab.id, &current).await;
            }
            servers
        }
        Err(reason) => {
            let last = load(pool, sab).await.map(|s| s.servers).unwrap_or_default();
            let last = with_logins(pool, last).await;
            warn!(
                client = %sab.name,
                reason,
                remembered_servers = last.len(),
                "Could not read SABnzbd; the usenet cap check uses its last known share"
            );
            last
        }
    }
}

fn login_digest(username: &str) -> String {
    const_hex::encode(Sha256::digest(username.trim()))
}

// Settings land in backups, so the share keeps a digest that can only be matched back to a
// login the usenet server settings already hold.
fn without_logins(servers: &[SabServer]) -> Vec<SabServer> {
    servers
        .iter()
        .map(|s| SabServer {
            username: login_digest(&s.username),
            ..s.clone()
        })
        .collect()
}

async fn with_logins(pool: &PgPool, mut servers: Vec<SabServer>) -> Vec<SabServer> {
    let rows = match usenet_servers::list(pool).await {
        Ok(rows) => rows,
        Err(e) => {
            warn!(error = %e, "Could not match SABnzbd's last known share to its accounts");
            return servers;
        }
    };
    for server in &mut servers {
        if let Some(row) = rows
            .iter()
            .find(|r| login_digest(&r.username) == server.username)
        {
            server.username.clone_from(&row.username);
        }
    }
    servers
}

async fn load(pool: &PgPool, sab: &DownloadClientConfig) -> Option<StoredShare> {
    let value = match app_settings::get(pool, &setting(sab.id)).await {
        Ok(value) => value?,
        Err(e) => {
            warn!(error = %e, "Could not load SABnzbd's last known share");
            return None;
        }
    };
    serde_json::from_value::<StoredShare>(value)
        .ok()
        .filter(|s| s.base_url == sab.base_url)
}

async fn save(pool: &PgPool, id: Uuid, share: &StoredShare) {
    let Ok(value) = serde_json::to_value(share) else {
        return;
    };
    if let Err(e) = app_settings::set(pool, &setting(id), &value).await {
        warn!(error = %e, "Could not store SABnzbd's last known share");
    }
}

pub async fn forget_sab_share(pool: &PgPool, id: Uuid) {
    if let Err(e) = app_settings::delete(pool, &setting(id)).await {
        warn!(error = %e, "Could not drop SABnzbd's last known share");
    }
}

pub async fn candidate_servers(
    http: &reqwest::Client,
    sab: &DownloadClientConfig,
) -> Vec<SabServer> {
    fetch(http, sab).await.unwrap_or_else(|reason| {
        warn!(client = %sab.name, reason, "Could not read SABnzbd's servers for the cap check");
        Vec::new()
    })
}

async fn api(
    http: &reqwest::Client,
    sab: &DownloadClientConfig,
    query: &[(&str, &str)],
) -> Result<reqwest::Response, String> {
    let api_key = sab.api_key.as_deref().unwrap_or_default();
    let resp = http
        .get(format!("{}/api", sab.base_url.trim_end_matches('/')))
        .query(query)
        .query(&[("output", "json"), ("apikey", api_key)])
        .timeout(TIMEOUT)
        .send()
        .await
        .map_err(|e| e.without_url().to_string())?;
    if !resp.status().is_success() {
        return Err(format!("SABnzbd answered {}", resp.status()));
    }
    Ok(resp)
}

pub async fn queue_working(
    http: &reqwest::Client,
    sab: &DownloadClientConfig,
) -> Result<bool, String> {
    let reply: QueueReply = api(http, sab, &[("mode", "queue")])
        .await?
        .json()
        .await
        .map_err(|e| e.without_url().to_string())?;
    Ok(reply.queue.working())
}

async fn fetch(
    http: &reqwest::Client,
    sab: &DownloadClientConfig,
) -> Result<Vec<SabServer>, String> {
    let reply: ConfigReply = api(http, sab, &[("mode", "get_config"), ("section", "servers")])
        .await?
        .json()
        .await
        .map_err(|e| e.without_url().to_string())?;
    Ok(reply
        .config
        .servers
        .into_iter()
        .filter(|s| number(&s.enable).unwrap_or(1) != 0)
        .map(|s| SabServer {
            host: s.host,
            username: s.username,
            connections: number(&s.connections).unwrap_or(0).max(0),
        })
        .collect())
}
