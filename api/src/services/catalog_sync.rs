//! Reads public catalogues into the hash index: what is new each time, and the rest bit by bit.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::OffsetDateTime;
use tokio::time::Instant;
use tracing::{info, warn};

use crate::hash_sources::EztvClient;
use crate::hash_sources::catalog::Catalog;
use crate::repositories::app_settings;
use crate::repositories::hash_index::{self, HashIndexEntry};

const SHOWS_AT_ONCE: i64 = 200;
const SHOWS_AGAIN_AFTER: time::Duration = time::Duration::days(90);
const FAILURES: u32 = 3;
/// Some answer the odd request with an error, which would otherwise end the reading for this run.
const TRIES: u32 = 3;

/// The lists of one site, which are read one request at a time.
pub struct Site {
    pub lists: Vec<Box<dyn Catalog>>,
    /// Its newest list goes back only so far, but it lists all of a show when asked for it.
    pub by_show: Option<EztvClient>,
}

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct ListProgress {
    /// The next older page to read; zero before the first.
    next: u32,
    done: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct ShowProgress {
    after: String,
    #[serde(with = "time::serde::rfc3339::option")]
    finished_at: Option<OffsetDateTime>,
}

pub struct CatalogSync<'a> {
    pub pool: &'a PgPool,
    /// Between requests to one site.
    pub pause: Duration,
    pub until: Instant,
}

fn key(name: &str) -> String {
    format!("index_catalog:{name}")
}

fn hashes(entries: &[HashIndexEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.info_hash.as_str()).collect()
}

impl CatalogSync<'_> {
    /// Returns how many torrents were read.
    pub async fn read(&self, site: &Site) -> usize {
        let mut total = 0;
        for list in &site.lists {
            total += self.logged(&list.name(), self.newest(list.as_ref()).await);
        }
        for list in &site.lists {
            total += self.logged(&list.name(), self.older(list.as_ref()).await);
        }
        if let Some(client) = &site.by_show {
            total += self.logged("shows", self.shows(client).await);
        }
        total
    }

    fn logged(&self, list: &str, read: Result<usize, String>) -> usize {
        match read {
            Ok(0) => 0,
            Ok(count) => {
                info!(list, count, "Read a catalogue into the hash index");
                count
            }
            Err(error) => {
                warn!(list, error, "Couldn't read a catalogue");
                0
            }
        }
    }

    fn time_is_up(&self) -> bool {
        Instant::now() >= self.until
    }

    /// Reads up to where the last run began. The first run has nothing to catch up on.
    async fn newest(&self, list: &dyn Catalog) -> Result<usize, String> {
        let progress: ListProgress = self.load(&list.name()).await?;
        if progress == ListProgress::default() {
            return Ok(0);
        }
        let mut total = 0;
        for number in 1.. {
            if self.time_is_up() {
                break;
            }
            let entries = self.page(list, number).await?;
            let known = hash_index::all_known(self.pool, &hashes(&entries))
                .await
                .map_err(|e| e.to_string())?;
            hash_index::upsert_batch(self.pool, &entries)
                .await
                .map_err(|e| e.to_string())?;
            total += entries.len();
            if known {
                break;
            }
        }
        Ok(total)
    }

    async fn older(&self, list: &dyn Catalog) -> Result<usize, String> {
        let mut progress: ListProgress = self.load(&list.name()).await?;
        let mut previous = Vec::new();
        let mut total = 0;
        while !progress.done && !self.time_is_up() {
            let entries = self.page(list, progress.next + 1).await?;
            // Past the end some lists give their last page again.
            if entries.is_empty() || hashes(&entries) == hashes(&previous) {
                progress.done = true;
            } else {
                self.add_old(&entries).await?;
                total += entries.len();
                progress.next += 1;
            }
            self.save(&list.name(), &progress).await?;
            previous = entries;
        }
        Ok(total)
    }

    async fn shows(&self, client: &EztvClient) -> Result<usize, String> {
        const NAME: &str = "eztv-shows";
        let mut progress: ShowProgress = self.load(NAME).await?;
        if let Some(finished_at) = progress.finished_at {
            if OffsetDateTime::now_utc() - finished_at < SHOWS_AGAIN_AFTER {
                return Ok(0);
            }
            progress = ShowProgress::default();
        }
        let mut total = 0;
        let mut failures = 0;
        while !self.time_is_up() {
            let shows = hash_index::show_ids_after(self.pool, &progress.after, SHOWS_AT_ONCE)
                .await
                .map_err(|e| e.to_string())?;
            if shows.is_empty() {
                progress.finished_at = Some(OffsetDateTime::now_utc());
                self.save(NAME, &progress).await?;
                break;
            }
            for show in shows {
                if self.time_is_up() {
                    break;
                }
                match self.show(client, &show).await {
                    Ok(count) => {
                        failures = 0;
                        total += count;
                    }
                    // One show may be at fault, or the site down.
                    Err(error) => {
                        failures += 1;
                        if failures == FAILURES {
                            return Err(error);
                        }
                    }
                }
                progress.after = show;
                self.save(NAME, &progress).await?;
            }
        }
        Ok(total)
    }

    async fn show(&self, client: &EztvClient, imdb_id: &str) -> Result<usize, String> {
        let mut total = 0;
        for number in 1.. {
            tokio::time::sleep(self.pause).await;
            let (entries, more) = client.show_page(imdb_id, number).await?;
            self.add_old(&entries).await?;
            total += entries.len();
            if !more {
                break;
            }
        }
        Ok(total)
    }

    async fn page(&self, list: &dyn Catalog, number: u32) -> Result<Vec<HashIndexEntry>, String> {
        let mut tries = 0;
        loop {
            tokio::time::sleep(self.pause * (1 + 5 * tries)).await;
            tries += 1;
            match list.page(number).await {
                Err(_) if tries < TRIES && !self.time_is_up() => {}
                read => return read,
            }
        }
    }

    async fn add_old(&self, entries: &[HashIndexEntry]) -> Result<(), String> {
        hash_index::add_old(self.pool, entries)
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    async fn load<T: serde::de::DeserializeOwned + Default>(
        &self,
        name: &str,
    ) -> Result<T, String> {
        app_settings::get_as(self.pool, &key(name))
            .await
            .map_err(|e| e.to_string())
    }

    async fn save<T: Serialize>(&self, name: &str, progress: &T) -> Result<(), String> {
        app_settings::set_as(self.pool, &key(name), progress)
            .await
            .map_err(|e| e.to_string())
    }
}
