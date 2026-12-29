//! EZTV TV torrent lookup client (TV only).

use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use std::time::Duration;
use tracing::warn;

use super::catalog::{Catalog, ReadError, fetch};
use super::entry::imdb_id;
use crate::repositories::hash_index::HashIndexEntry;

pub const ADDRESS: &str = "https://eztv.re";
const TIMEOUT: Duration = Duration::from_secs(3);
const PAGE_SIZE: usize = 100;

#[derive(Debug, Deserialize)]
struct EztvResponse {
    #[serde(default)]
    torrents: Option<Vec<EztvTorrent>>,
}

#[derive(Debug, Deserialize)]
struct EztvTorrent {
    hash: String,
    #[serde(default)]
    filename: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    size_bytes: Option<StringOrInt>,
    #[serde(default)]
    imdb_id: Option<String>,
    #[serde(default)]
    seeds: Option<i32>,
}

/// EZTV returns some numeric fields as either strings or integers.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum StringOrInt {
    Int(i64),
    Str(String),
}

impl StringOrInt {
    fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(n) => Some(*n),
            Self::Str(s) => s.parse().ok(),
        }
    }
}

pub struct EztvClient {
    client: Client,
    address: String,
}

impl EztvClient {
    pub fn new(client: Client) -> Self {
        Self::at(client, ADDRESS)
    }

    pub fn at(client: Client, address: &str) -> Self {
        Self {
            client,
            address: address.to_string(),
        }
    }

    /// Look up TV torrents by IMDB ID.
    /// The IMDB ID can include or exclude the "tt" prefix.
    pub async fn search_show(&self, imdb_id: &str) -> Vec<HashIndexEntry> {
        match tokio::time::timeout(TIMEOUT, self.show_page(imdb_id, 1)).await {
            Ok(Ok((entries, _))) => entries,
            Ok(Err(error)) => {
                warn!(imdb_id, %error, "eztv search failed");
                Vec::new()
            }
            Err(_) => {
                warn!(imdb_id, "eztv search timed out");
                Vec::new()
            }
        }
    }

    /// One page of everything there is for a show, and whether another may follow.
    pub async fn show_page(
        &self,
        imdb: &str,
        page: u32,
    ) -> Result<(Vec<HashIndexEntry>, bool), ReadError> {
        let numeric = imdb.strip_prefix("tt").unwrap_or(imdb);
        let (entries, full) = self
            .list(&[("imdb_id", numeric), ("page", &page.to_string())])
            .await?;
        let of_this_show = imdb_id(imdb);
        let entries = entries.into_iter().map(|entry| HashIndexEntry {
            imdb_id: of_this_show.clone(),
            ..entry
        });
        Ok((entries.collect(), full))
    }

    async fn list(&self, query: &[(&str, &str)]) -> Result<(Vec<HashIndexEntry>, bool), ReadError> {
        let limit = PAGE_SIZE.to_string();
        let query: Vec<(&str, &str)> = [("limit", limit.as_str())]
            .into_iter()
            .chain(query.iter().copied())
            .collect();
        let url = format!("{}/api/get-torrents", self.address);
        let answer: EztvResponse = fetch(&self.client, &url, &query).await?;
        let torrents = answer.torrents.unwrap_or_default();
        let full = torrents.len() >= PAGE_SIZE;
        Ok((torrents.into_iter().filter_map(entry).collect(), full))
    }
}

#[async_trait]
impl Catalog for EztvClient {
    fn name(&self) -> String {
        "eztv".to_string()
    }

    async fn page(&self, number: u32) -> Result<Vec<HashIndexEntry>, ReadError> {
        let (entries, _) = self.list(&[("page", &number.to_string())]).await?;
        Ok(entries)
    }
}

fn entry(torrent: EztvTorrent) -> Option<HashIndexEntry> {
    let hash = crate::info_hash::valid(&torrent.hash)?;
    // Some, season packs among them, have only a title, which carries the site's own mark.
    let name = torrent
        .filename
        .filter(|name| !name.is_empty())
        .or_else(|| {
            let title = torrent.title?;
            Some(title.strip_suffix(" EZTV").unwrap_or(&title).to_string())
        })?;
    Some(HashIndexEntry {
        imdb_id: torrent.imdb_id.as_deref().and_then(imdb_id),
        size: torrent.size_bytes.and_then(|s| s.as_i64()),
        seeders: torrent.seeds,
        ..HashIndexEntry::named(&hash, &name, "eztv")
    })
}
