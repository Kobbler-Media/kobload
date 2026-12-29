//! Reads public catalogues into the hash index: what is new each time, and the rest bit by bit.

use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::OffsetDateTime;
use tokio::time::Instant;
use tracing::{info, warn};

use crate::hash_sources::EztvClient;
use crate::hash_sources::catalog::{Catalog, ReadError};
use crate::repositories::hash_index::{self, HashIndexEntry};
use crate::repositories::watch::IndexerSourceRow;
use crate::repositories::{RepositoryError, app_settings};

const EZTV_SHOWS: &str = "eztv-shows";
/// Two missed runs, and a site is asked live again.
const CURRENT_FOR: time::Duration = time::Duration::hours(3);
const SHOWS_AT_ONCE: i64 = 200;
const SHOWS_AGAIN_AFTER: time::Duration = time::Duration::days(90);
const FAILURES: u32 = 3;
/// Some answer the odd request with an error, which would otherwise end the reading for this run.
const TRIES: u32 = 3;

/// The lists of one site, which are read one request at a time.
pub struct Site {
    /// Between requests.
    pub pause: Duration,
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
    /// When what is new was last read.
    #[serde(with = "time::serde::rfc3339::option")]
    read_at: Option<OffsetDateTime>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct ShowProgress {
    after: String,
    /// Every show has been read at least once.
    complete: bool,
    #[serde(with = "time::serde::rfc3339::option")]
    finished_at: Option<OffsetDateTime>,
}

/// Sites the index has all of and keeps up with, so asking them live finds nothing more.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Covered {
    pub yts: bool,
    pub eztv: bool,
}

impl Covered {
    /// A site that can't be told apart from one not covered is asked.
    pub async fn load(pool: &PgPool) -> Self {
        let yts = load::<ListProgress>(pool, "yts").await.unwrap_or_default();
        let eztv = load::<ListProgress>(pool, "eztv").await.unwrap_or_default();
        let shows = load::<ShowProgress>(pool, EZTV_SHOWS)
            .await
            .unwrap_or_default();
        Self {
            yts: yts.is_whole_and_current(),
            eztv: eztv.is_whole_and_current() && shows.complete,
        }
    }

    pub fn has(&self, source: &IndexerSourceRow) -> bool {
        self.yts
            && source.handler_type == "cardigann"
            && source.handler_config["definition"] == "yts"
    }
}

impl ListProgress {
    fn is_whole_and_current(&self) -> bool {
        let current = |read_at| OffsetDateTime::now_utc() - read_at < CURRENT_FOR;
        self.done && self.read_at.is_some_and(current)
    }
}

pub struct CatalogSync<'a> {
    pub pool: &'a PgPool,
    pub until: Instant,
}

fn key(name: &str) -> String {
    format!("index_catalog:{name}")
}

async fn load<T: DeserializeOwned + Default>(pool: &PgPool, name: &str) -> Result<T, ReadError> {
    app_settings::get_as(pool, &key(name)).await.map_err(failed)
}

fn hashes(entries: &[HashIndexEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.info_hash.as_str()).collect()
}

/// Passes on only what should end the reading of the whole site.
fn logged(list: &str, read: Result<usize, ReadError>) -> Result<(), ReadError> {
    match read {
        Ok(0) => {}
        Ok(count) => info!(list, count, "Read a catalogue into the hash index"),
        Err(ReadError::RateLimited) => return Err(ReadError::RateLimited),
        Err(error) => warn!(list, %error, "Couldn't read a catalogue"),
    }
    Ok(())
}

fn failed(error: RepositoryError) -> ReadError {
    ReadError::Failed(error.to_string())
}

impl CatalogSync<'_> {
    pub async fn read(&self, site: &Site) {
        // A site that wants fewer requests is left alone until the next run.
        if let Err(error) = self.read_all(site).await {
            warn!(%error, "Stopped reading a catalogue");
        }
    }

    async fn read_all(&self, site: &Site) -> Result<(), ReadError> {
        for list in &site.lists {
            logged(&list.name(), self.newest(list.as_ref(), site.pause).await)?;
        }
        for list in &site.lists {
            logged(&list.name(), self.older(list.as_ref(), site.pause).await)?;
        }
        if let Some(client) = &site.by_show {
            logged("shows", self.shows(client, site.pause).await)?;
        }
        Ok(())
    }

    fn time_is_up(&self) -> bool {
        Instant::now() >= self.until
    }

    /// Reads up to where the last run began. The first run has nothing to catch up on.
    async fn newest(&self, list: &dyn Catalog, pause: Duration) -> Result<usize, ReadError> {
        let mut progress: ListProgress = self.load(&list.name()).await?;
        if progress == ListProgress::default() {
            return Ok(0);
        }
        let mut total = 0;
        for number in 1.. {
            if self.time_is_up() {
                break;
            }
            let entries = self.page(list, number, pause).await?;
            let known = hash_index::all_known(self.pool, &hashes(&entries))
                .await
                .map_err(failed)?;
            hash_index::upsert_batch(self.pool, &entries)
                .await
                .map_err(failed)?;
            total += entries.len();
            // Nothing at all is a site that isn't working, not one with nothing new.
            if entries.is_empty() {
                break;
            }
            if known {
                progress.read_at = Some(OffsetDateTime::now_utc());
                self.save(&list.name(), &progress).await?;
                break;
            }
        }
        Ok(total)
    }

    async fn older(&self, list: &dyn Catalog, pause: Duration) -> Result<usize, ReadError> {
        let mut progress: ListProgress = self.load(&list.name()).await?;
        let mut previous = Vec::new();
        let mut total = 0;
        while !progress.done && !self.time_is_up() {
            let entries = self.page(list, progress.next + 1, pause).await?;
            if entries.is_empty() && progress.next == 0 {
                break;
            }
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

    async fn shows(&self, client: &EztvClient, pause: Duration) -> Result<usize, ReadError> {
        let mut progress: ShowProgress = self.load(EZTV_SHOWS).await?;
        if let Some(finished_at) = progress.finished_at {
            if OffsetDateTime::now_utc() - finished_at < SHOWS_AGAIN_AFTER {
                return Ok(0);
            }
            progress = ShowProgress {
                complete: true,
                ..Default::default()
            };
        }
        let mut total = 0;
        let mut failures = 0;
        while !self.time_is_up() {
            let shows = hash_index::show_ids_after(self.pool, &progress.after, SHOWS_AT_ONCE)
                .await
                .map_err(failed)?;
            if shows.is_empty() {
                progress.complete = true;
                progress.finished_at = Some(OffsetDateTime::now_utc());
                self.save(EZTV_SHOWS, &progress).await?;
                break;
            }
            for show in shows {
                if self.time_is_up() {
                    break;
                }
                match self.show(client, &show, pause).await {
                    Ok(count) => {
                        failures = 0;
                        total += count;
                    }
                    // One show may be at fault, or the site down.
                    Err(error) => {
                        failures += 1;
                        if failures == FAILURES || matches!(error, ReadError::RateLimited) {
                            return Err(error);
                        }
                    }
                }
                progress.after = show;
                self.save(EZTV_SHOWS, &progress).await?;
            }
        }
        Ok(total)
    }

    async fn show(
        &self,
        client: &EztvClient,
        imdb_id: &str,
        pause: Duration,
    ) -> Result<usize, ReadError> {
        let mut total = 0;
        for number in 1.. {
            tokio::time::sleep(pause).await;
            let (entries, more) = client.show_page(imdb_id, number).await?;
            self.add_old(&entries).await?;
            total += entries.len();
            if !more {
                break;
            }
        }
        Ok(total)
    }

    async fn page(
        &self,
        list: &dyn Catalog,
        number: u32,
        pause: Duration,
    ) -> Result<Vec<HashIndexEntry>, ReadError> {
        let mut tries = 0;
        loop {
            tokio::time::sleep(pause * (1 + 5 * tries)).await;
            tries += 1;
            match list.page(number).await {
                Err(ReadError::Failed(_)) if tries < TRIES && !self.time_is_up() => {}
                read => return read,
            }
        }
    }

    async fn add_old(&self, entries: &[HashIndexEntry]) -> Result<(), ReadError> {
        hash_index::add_old(self.pool, entries)
            .await
            .map(|_| ())
            .map_err(failed)
    }

    async fn load<T: DeserializeOwned + Default>(&self, name: &str) -> Result<T, ReadError> {
        load(self.pool, name).await
    }

    async fn save<T: Serialize>(&self, name: &str, progress: &T) -> Result<(), ReadError> {
        app_settings::set_as(self.pool, &key(name), progress)
            .await
            .map_err(failed)
    }
}
