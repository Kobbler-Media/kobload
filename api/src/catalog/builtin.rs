use serde_json::{Map, Value, json};

use super::{Entry, Kind, Need};
use crate::indexers::cardigann::DefinitionCache;

fn need(key: &str, label: &str, secret: bool) -> Need {
    Need {
        key: key.to_string(),
        label: label.to_string(),
        secret,
        help: None,
        help_url: None,
    }
}

fn helped(mut need: Need, help: &str, help_url: Option<&str>) -> Need {
    need.help = Some(help.to_string());
    need.help_url = help_url.map(str::to_string);
    need
}

fn prefill(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

fn entry(kind: Kind, id: &str, name: &str, blurb: &str, fill: Value, needs: Vec<Need>) -> Entry {
    Entry {
        id: id.to_string(),
        name: name.to_string(),
        kind,
        network: None,
        access: None,
        blurb: blurb.to_string(),
        prefill: prefill(fill),
        needs,
        limits: None,
    }
}

pub(super) fn debrid() -> Vec<Entry> {
    let token =
        |help: &str, url: &str| vec![helped(need("api_key", "API token", true), help, Some(url))];
    vec![
        entry(
            Kind::Debrid,
            "real_debrid",
            "Real-Debrid",
            "Streams and downloads torrents it already holds, straight away.",
            json!({ "provider_type": "real_debrid" }),
            token(
                "Signed in to Real-Debrid, open the API token page and copy the private token.",
                "https://real-debrid.com/apitoken",
            ),
        ),
        entry(
            Kind::Debrid,
            "alldebrid",
            "AllDebrid",
            "Streams and downloads torrents it already holds, straight away.",
            json!({ "provider_type": "alldebrid" }),
            token(
                "Signed in to AllDebrid, open API keys and create one for kobload.",
                "https://alldebrid.com/apikeys/",
            ),
        ),
        entry(
            Kind::Debrid,
            "premiumize",
            "Premiumize",
            "Streams and downloads torrents it already holds, straight away.",
            json!({ "provider_type": "premiumize" }),
            token(
                "Signed in to Premiumize, the API key is on your account page.",
                "https://www.premiumize.me/account",
            ),
        ),
        entry(
            Kind::Debrid,
            "torbox",
            "TorBox",
            "Streams and downloads torrents and usenet releases it already holds.",
            json!({ "provider_type": "torbox" }),
            token(
                "Signed in to TorBox, the API key is in Settings.",
                "https://torbox.app/settings",
            ),
        ),
    ]
}

pub(super) fn apps() -> Vec<Entry> {
    vec![
        entry(
            Kind::App,
            "usenet",
            "Built-in usenet engine",
            "Downloads and streams from your usenet accounts. Nothing else to install.",
            json!({ "client_type": "usenet", "protocol": "usenet" }),
            Vec::new(),
        ),
        entry(
            Kind::App,
            "sabnzbd",
            "SABnzbd",
            "A usenet downloader you already run. kobload can copy its servers in.",
            json!({ "client_type": "sabnzbd", "protocol": "usenet" }),
            vec![
                need("base_url", "Address", false),
                helped(
                    need("api_key", "API key", true),
                    "In SABnzbd, open Config, then General: the API key is under Security.",
                    None,
                ),
            ],
        ),
        entry(
            Kind::App,
            "transmission",
            "Transmission",
            "A torrent downloader you already run.",
            json!({ "client_type": "transmission", "protocol": "torrent" }),
            vec![
                need("base_url", "Address", false),
                need("username", "Username", false),
                need("password", "Password", true),
            ],
        ),
    ]
}

fn secret_setting(name: &str, setting_type: &str) -> bool {
    let name = name.to_ascii_lowercase();
    setting_type == "password"
        || ["pass", "key", "cookie", "token", "secret", "pid", "rsskey"]
            .iter()
            .any(|w| name.contains(w))
}

pub(super) fn torrent_sites(definitions: &DefinitionCache) -> Vec<Entry> {
    let mut sites: Vec<Entry> = definitions
        .iter()
        .map(|item| {
            let def = item.value();
            let needs = def
                .settings
                .iter()
                .filter(|s| !s.setting_type.starts_with("info"))
                .filter(|s| {
                    !["checkbox", "select", "multi-select"].contains(&s.setting_type.as_str())
                })
                .map(|s| Need {
                    key: s.name.clone(),
                    label: s.label.clone().unwrap_or_else(|| s.name.clone()),
                    secret: secret_setting(&s.name, &s.setting_type),
                    help: None,
                    help_url: None,
                })
                .collect();
            let blurb = std::iter::once(def.description.as_str())
                .chain(def.settings.iter().filter_map(|s| s.info_description()))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            Entry {
                id: item.key().clone(),
                name: def.name.clone(),
                kind: Kind::TorrentSite,
                network: None,
                access: def.site_type.clone(),
                blurb,
                prefill: prefill(json!({
                    "handler_type": "cardigann",
                    "definition": item.key(),
                    "base_url": def.links.first(),
                })),
                needs,
                limits: None,
            }
        })
        .collect();
    sites.sort_by_key(|s| s.name.to_lowercase());
    sites
}
