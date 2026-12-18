//! Known providers, so adding one asks only for what kobload cannot know: a login, a key.
//! Usenet and indexer facts are checked-in JSON contributors can extend; torrent sites come
//! from the loaded Cardigann definitions; debrid services and download apps are built in.

mod builtin;

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::indexers::cardigann::DefinitionCache;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Usenet,
    Indexer,
    TorrentSite,
    Debrid,
    App,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Self> {
        [
            Self::Usenet,
            Self::Indexer,
            Self::TorrentSite,
            Self::Debrid,
            Self::App,
        ]
        .into_iter()
        .find(|k| k.as_str() == s)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Usenet => "usenet",
            Self::Indexer => "indexer",
            Self::TorrentSite => "torrent_site",
            Self::Debrid => "debrid",
            Self::App => "app",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Need {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub secret: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help_url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connections: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_daily: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<String>,
    pub blurb: String,
    pub prefill: Map<String, Value>,
    pub needs: Vec<Need>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limits: Option<Limits>,
}

// Facts a contributor could not confirm on the provider's own pages stay in `unverified`
// (with `verify: true`) for the next person to check; they never reach prefill or limits.
#[derive(Debug, Deserialize)]
struct FileEntry {
    id: String,
    name: String,
    #[serde(default)]
    network: Option<String>,
    blurb: String,
    #[serde(default)]
    prefill: Map<String, Value>,
    needs: Vec<Need>,
    #[serde(default)]
    limits: Option<Limits>,
}

#[derive(Debug, Deserialize)]
struct File {
    entries: Vec<FileEntry>,
}

fn load(kind: Kind, json: &str) -> Vec<Entry> {
    let file: File = serde_json::from_str(json)
        .unwrap_or_else(|e| panic!("api/catalog {} entries are not valid: {e}", kind.as_str()));
    file.entries
        .into_iter()
        .map(|e| Entry {
            id: e.id,
            name: e.name,
            kind,
            network: e.network,
            access: None,
            blurb: e.blurb,
            prefill: e.prefill,
            needs: e.needs,
            limits: e.limits,
        })
        .collect()
}

static USENET: LazyLock<Vec<Entry>> =
    LazyLock::new(|| load(Kind::Usenet, include_str!("../../catalog/usenet.json")));
static INDEXERS: LazyLock<Vec<Entry>> =
    LazyLock::new(|| load(Kind::Indexer, include_str!("../../catalog/indexers.json")));

pub fn entries(kind: Kind, definitions: &DefinitionCache) -> Vec<Entry> {
    match kind {
        Kind::Usenet => USENET.clone(),
        Kind::Indexer => INDEXERS.clone(),
        Kind::TorrentSite => builtin::torrent_sites(definitions),
        Kind::Debrid => builtin::debrid(),
        Kind::App => builtin::apps(),
    }
}

pub fn all(definitions: &DefinitionCache) -> Vec<Entry> {
    [
        Kind::Usenet,
        Kind::Indexer,
        Kind::TorrentSite,
        Kind::Debrid,
        Kind::App,
    ]
    .into_iter()
    .flat_map(|k| entries(k, definitions))
    .collect()
}

pub fn find(kind: Kind, id: &str, definitions: &DefinitionCache) -> Option<Entry> {
    entries(kind, definitions).into_iter().find(|e| e.id == id)
}

/// The usenet catalogue entry whose server this host is, to learn its network and limits.
pub fn usenet_for_host(host: &str) -> Option<&'static Entry> {
    let host = host.trim().to_ascii_lowercase();
    USENET.iter().find(|e| {
        e.prefill
            .get("host")
            .and_then(Value::as_str)
            .is_some_and(|h| h.eq_ignore_ascii_case(&host))
    })
}
