//! Public lists that can be read from newest to oldest, page by page.

use std::time::Duration;

use async_trait::async_trait;
use kob_pace::{Pace, Rate, SendError};
use reqwest::Client;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::entry::imdb_id;
use crate::repositories::hash_index::HashIndexEntry;

const TIMEOUT: Duration = Duration::from_secs(20);
const RATE: Rate = Rate::every(Duration::from_secs(1));

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("the site wants fewer requests")]
    RateLimited,
    #[error("{0}")]
    Failed(String),
}

#[async_trait]
pub trait Catalog: Send + Sync {
    /// Names where reading got to, so it must not change.
    fn name(&self) -> String;

    /// Pages count from 1, newest first. Past the end some lists answer with nothing and others
    /// with their last page again.
    async fn page(&self, number: u32) -> Result<Vec<HashIndexEntry>, ReadError>;
}

pub(super) async fn fetch<T: DeserializeOwned>(
    client: &Client,
    url: &str,
    query: &[(&str, &str)],
) -> Result<T, ReadError> {
    let request = client.get(url).query(query).timeout(TIMEOUT);
    let answer = async {
        let pace = Pace::shared();
        let response = pace.send(request, None, RATE, Duration::ZERO).await?;
        let response = response.error_for_status().map_err(SendError::Http)?;
        response.json().await.map_err(SendError::Http)
    };
    answer.await.map_err(|error: SendError| match error {
        SendError::Paused(_) => ReadError::RateLimited,
        SendError::Http(error) => ReadError::Failed(error.without_url().to_string()),
    })
}

pub struct Yts {
    pub client: Client,
    pub address: String,
}

#[derive(Deserialize)]
struct YtsAnswer {
    data: YtsData,
}

#[derive(Deserialize)]
struct YtsData {
    #[serde(default)]
    movies: Vec<YtsMovie>,
}

#[derive(Deserialize)]
struct YtsMovie {
    #[serde(default)]
    imdb_code: String,
    title: String,
    year: Option<i16>,
    #[serde(default)]
    torrents: Vec<YtsTorrent>,
}

#[derive(Deserialize)]
struct YtsTorrent {
    hash: String,
    #[serde(default)]
    quality: String,
    #[serde(default, rename = "type")]
    medium: String,
    #[serde(default)]
    video_codec: String,
    #[serde(default)]
    bit_depth: String,
    #[serde(default)]
    audio_channels: String,
    size_bytes: Option<i64>,
    seeds: Option<i32>,
}

impl YtsTorrent {
    /// Named as the files inside are.
    fn title(&self, movie: &YtsMovie) -> String {
        let medium = match self.medium.as_str() {
            "bluray" => "BluRay",
            "web" => "WEBRip",
            other => other,
        };
        let depth = if self.bit_depth == "10" { "10bit" } else { "" };
        let year = movie.year.map(|y| y.to_string()).unwrap_or_default();
        let words = [
            &movie.title,
            &year,
            &self.quality,
            medium,
            &self.video_codec,
            depth,
            "AAC",
            &self.audio_channels,
        ];
        let words: Vec<&str> = words.into_iter().filter(|w| !w.is_empty()).collect();
        format!("{}-YTS", words.join(" "))
    }
}

#[async_trait]
impl Catalog for Yts {
    fn name(&self) -> String {
        "yts".to_string()
    }

    async fn page(&self, number: u32) -> Result<Vec<HashIndexEntry>, ReadError> {
        let query = [
            ("limit", "50"),
            ("sort_by", "date_added"),
            ("order_by", "desc"),
            ("page", &number.to_string()),
        ];
        let url = format!("{}/api/v2/list_movies.json", self.address);
        let answer: YtsAnswer = fetch(&self.client, &url, &query).await?;
        let entries = answer.data.movies.iter().flat_map(|movie| {
            movie.torrents.iter().filter_map(|torrent| {
                let hash = crate::info_hash::valid(&torrent.hash)?;
                Some(HashIndexEntry {
                    imdb_id: imdb_id(&movie.imdb_code),
                    year: movie.year,
                    size: torrent.size_bytes,
                    seeders: torrent.seeds,
                    ..HashIndexEntry::named(&hash, &torrent.title(movie), "yts")
                })
            })
        });
        Ok(entries.collect())
    }
}

pub struct PirateBay {
    pub client: Client,
    pub address: String,
    pub category: u16,
}

impl PirateBay {
    /// Films, shows and their HD, 3D and UHD kin.
    pub const CATEGORIES: [u16; 8] = [201, 202, 205, 207, 208, 209, 211, 212];
}

#[derive(Deserialize)]
struct PirateBayRow {
    name: String,
    info_hash: String,
    #[serde(default)]
    seeders: String,
    #[serde(default)]
    size: String,
    imdb: Option<String>,
}

#[async_trait]
impl Catalog for PirateBay {
    fn name(&self) -> String {
        format!("tpb:{}", self.category)
    }

    async fn page(&self, number: u32) -> Result<Vec<HashIndexEntry>, ReadError> {
        let browse = format!("category:{}:{}", self.category, number.saturating_sub(1));
        let url = format!("{}/q.php", self.address);
        let rows: Vec<PirateBayRow> = fetch(&self.client, &url, &[("q", &browse)]).await?;
        let entries = rows.iter().filter_map(|row| {
            let hash = crate::info_hash::valid(&row.info_hash)?;
            // An empty list is one row of zeros.
            if hash.bytes().all(|b| b == b'0') {
                return None;
            }
            Some(HashIndexEntry {
                imdb_id: row.imdb.as_deref().and_then(imdb_id),
                size: row.size.parse().ok(),
                // Nothing has been counted yet for new ones.
                seeders: row.seeders.parse().ok().filter(|n| *n > 0),
                ..HashIndexEntry::named(&hash, &row.name, "tpb")
            })
        });
        Ok(entries.collect())
    }
}
