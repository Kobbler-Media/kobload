use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kob_torrent::swarm::{Magnet, Metainfo, MetainfoError, Swarm};
use torrent_proto::{
    AddRequest, EngineConfig, ScrapeRequest, ScrapeResponse, SeedGoals, SwarmCounts, TorrentStatus,
};
use url::Url;

use crate::disk;
use crate::entry::Entry;
use crate::error::Error;
use crate::record::{Keep, Record, Records};

const METADATA_DEADLINE: Duration = Duration::from_secs(45);
const SCRAPE_LIMIT: Duration = Duration::from_secs(5);
/// A torrent nobody played is forgotten after this long.
const LISTED_FOR: i64 = 30 * 60;
const DAY: i64 = 24 * 60 * 60;

pub struct LibraryOptions {
    pub data_dir: PathBuf,
    /// Where the swarm stores files, one folder per info hash.
    pub download_dir: PathBuf,
    /// Downloads wait while the disk has less than this free.
    pub free_space_floor: u64,
    /// Where peers reach the torrents that skip the VPN.
    pub direct_port: u16,
}

/// Peers on each of the service's two connections.
pub struct Swarms {
    pub vpn: Swarm,
    /// The server's own connection, for private torrents that skip the VPN.
    pub direct: Swarm,
}

/// Every torrent the service knows.
pub struct Library {
    swarms: Swarms,
    vpn_up: AtomicBool,
    records: Records,
    options: LibraryOptions,
    config: RwLock<EngineConfig>,
    entries: Mutex<HashMap<String, Arc<Entry>>>,
    /// One add per torrent at a time.
    adding: Mutex<HashMap<String, Weak<tokio::sync::Mutex<()>>>>,
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// The hash asked for, or the one its torrent or magnet has.
fn info_hash(request: &AddRequest) -> Result<String, Error> {
    if !request.info_hash.is_empty() {
        return Ok(request.info_hash.to_ascii_lowercase());
    }
    if let Some(encoded) = &request.torrent_base64 {
        let torrent = STANDARD.decode(encoded).map_err(|_| Error::Encoding)?;
        return Ok(Metainfo::from_bytes_allowing_private(&torrent)?.info_hash_hex());
    }
    let magnet = Magnet::parse(request.magnet.as_deref().unwrap_or_default())?;
    Ok(magnet
        .info_hash
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

fn parse(info_hash: &str) -> Option<[u8; 20]> {
    let magnet = Magnet::parse(&format!("magnet:?xt=urn:btih:{info_hash}")).ok()?;
    Some(magnet.info_hash)
}

fn one_folder(name: &str) -> bool {
    use std::path::Component;
    let mut parts = Path::new(name).components();
    matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(only)), None) if only == name
    )
}

impl Library {
    /// Picks up the torrents of the last run.
    pub fn open(
        swarms: Swarms,
        options: LibraryOptions,
        config: EngineConfig,
    ) -> Result<Self, Error> {
        let library = Self {
            swarms,
            vpn_up: AtomicBool::new(true),
            records: Records::open(options.data_dir.join("torrents"))?,
            options,
            config: RwLock::new(config),
            entries: Mutex::default(),
            adding: Mutex::default(),
        };
        for (record, torrent) in library.records.load()? {
            let hash = record.info_hash.clone();
            let started = Metainfo::from_bytes_allowing_private(&torrent)
                .map_err(Error::from)
                .and_then(|meta| library.start(meta, Vec::new(), record));
            if let Err(error) = started {
                tracing::warn!(%error, hash, "could not resume a torrent");
            }
        }
        Ok(library)
    }

    fn entries(&self) -> MutexGuard<'_, HashMap<String, Arc<Entry>>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn all(&self) -> Vec<Arc<Entry>> {
        self.entries().values().cloned().collect()
    }

    fn config(&self) -> EngineConfig {
        self.config
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The swarms share their limits, so setting one's sets both.
    pub fn reconfigure(&self, config: EngineConfig) {
        use std::num::NonZeroU32;
        let swarm = &self.swarms.vpn;
        swarm.set_download_limit(config.download_limit_bps.and_then(NonZeroU32::new));
        swarm.set_upload_limit(config.upload_limit_bps.and_then(NonZeroU32::new));
        *self.config.write().unwrap_or_else(PoisonError::into_inner) = config;
    }

    pub fn get(&self, info_hash: &str) -> Result<Arc<Entry>, Error> {
        self.entries()
            .get(&info_hash.to_ascii_lowercase())
            .cloned()
            .ok_or(Error::Unknown)
    }

    pub fn list(&self) -> Vec<TorrentStatus> {
        let mut all: Vec<TorrentStatus> = self.all().iter().map(|e| e.status()).collect();
        all.sort_by(|a, b| a.info_hash.cmp(&b.info_hash));
        all
    }

    fn gate(&self, info_hash: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut adding = self.adding.lock().unwrap_or_else(PoisonError::into_inner);
        adding.retain(|_, gate| gate.strong_count() > 0);
        if let Some(gate) = adding.get(info_hash).and_then(Weak::upgrade) {
            return gate;
        }
        let gate = Arc::default();
        adding.insert(info_hash.to_owned(), Arc::downgrade(&gate));
        gate
    }

    /// Adds a torrent, fetching its metadata from the swarm unless the request carries it.
    /// Adding one that is known claims it for the request's category.
    pub async fn add(&self, request: &AddRequest) -> Result<Arc<Entry>, Error> {
        if request.direct && !request.private {
            return Err(Error::PublicDirect);
        }
        let hash = info_hash(request)?;
        if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::InfoHash);
        }
        let keep = match &request.category {
            Some(category) if !one_folder(category) => return Err(Error::Category),
            Some(category) => Keep::Library {
                category: category.clone(),
            },
            None => Keep::Listed,
        };
        let gate = self.gate(&hash);
        let _adding = gate.lock().await;
        if let Ok(known) = self.get(&hash) {
            known.update(|record| {
                record.last_used = now();
                if keep != Keep::Listed {
                    record.keep = keep;
                }
                record.seed = request.seed.or(record.seed);
            });
            self.records.save(&known.record())?;
            return Ok(known);
        }
        let (torrent, meta, peers) = self.resolve(&hash, request).await?;
        if meta.info_hash_hex() != hash {
            return Err(Error::Mismatch);
        }
        if keep != Keep::Listed {
            self.make_room(meta.total_len)?;
        }
        let record = Record {
            info_hash: hash.clone(),
            keep,
            last_used: now(),
            uploaded: 0,
            seeding_seconds: 0,
            paused: false,
            private: meta.private,
            direct: request.direct,
            seed: request.seed,
        };
        self.records.save_torrent(&hash, &torrent)?;
        self.records.save(&record)?;
        tracing::info!(hash, name = meta.name, "torrent added");
        self.start(meta, peers, record)
    }

    async fn resolve(
        &self,
        hash: &str,
        request: &AddRequest,
    ) -> Result<(Vec<u8>, Metainfo, Vec<std::net::SocketAddr>), Error> {
        if let Some(encoded) = &request.torrent_base64 {
            let torrent = STANDARD.decode(encoded).map_err(|_| Error::Encoding)?;
            let meta = if request.private {
                let mut meta = Metainfo::from_bytes_allowing_private(&torrent)?;
                meta.private = true;
                meta
            } else {
                Metainfo::from_bytes(&torrent)?
            };
            return Ok((torrent, meta, Vec::new()));
        }
        // Resolving a magnet asks the DHT and public trackers, which a private site forbids.
        if request.private {
            return Err(MetainfoError::Private.into());
        }
        let bare = format!("magnet:?xt=urn:btih:{hash}");
        let mut magnet = Magnet::parse(request.magnet.as_deref().unwrap_or(&bare))?;
        self.add_trackers(&mut magnet.trackers);
        let found = self
            .swarms
            .vpn
            .fetch_metadata(&magnet, METADATA_DEADLINE)
            .await?;
        Ok((found.torrent, found.meta, found.peers))
    }

    pub async fn scrape(&self, request: &ScrapeRequest) -> ScrapeResponse {
        let mut trackers = Vec::new();
        self.add_trackers(&mut trackers);
        let hashes: Vec<[u8; 20]> = request
            .info_hashes
            .iter()
            .filter_map(|h| parse(h))
            .collect();
        let wait = Duration::from_millis(request.wait_ms).min(SCRAPE_LIMIT);
        self.swarms
            .vpn
            .scrape(&trackers, &hashes, wait)
            .await
            .into_iter()
            .map(|(hash, counts)| {
                let counts = SwarmCounts {
                    seeders: counts.seeders,
                    leechers: counts.leechers,
                };
                (hash.iter().map(|b| format!("{b:02x}")).collect(), counts)
            })
            .collect()
    }

    fn add_trackers(&self, trackers: &mut Vec<Url>) {
        for tracker in self.config().trackers {
            if let Ok(url) = Url::parse(&tracker)
                && !trackers.contains(&url)
            {
                trackers.push(url);
            }
        }
    }

    fn start(
        &self,
        mut meta: Metainfo,
        peers: Vec<std::net::SocketAddr>,
        record: Record,
    ) -> Result<Arc<Entry>, Error> {
        meta.private |= record.private;
        if !meta.private {
            self.add_trackers(&mut meta.trackers);
        }
        let hash = record.info_hash.clone();
        let swarm = if record.direct && record.private {
            &self.swarms.direct
        } else {
            &self.swarms.vpn
        };
        let torrent = swarm.add(meta, peers)?;
        torrent.set_upload_enabled(true);
        let entry = Arc::new(Entry::new(torrent, record));
        entry.plan();
        self.entries().insert(hash, Arc::clone(&entry));
        Ok(entry)
    }

    pub fn set_paused(&self, info_hash: &str, paused: bool) -> Result<Arc<Entry>, Error> {
        let entry = self.get(info_hash)?;
        entry.update(|record| record.paused = paused);
        self.records.save(&entry.record())?;
        Ok(entry)
    }

    /// kobload is done with it: it stays to seed, and while it is `watched`.
    pub fn release(&self, info_hash: &str, watched: bool) -> Result<(), Error> {
        let entry = self.get(info_hash)?;
        entry.update(|record| {
            record.keep = if watched {
                Keep::Streamed
            } else {
                Keep::Released
            };
        });
        self.records.save(&entry.record())?;
        Ok(())
    }

    /// Without the VPN, time stands still for the torrents that need it.
    pub fn set_vpn_up(&self, up: bool) {
        self.vpn_up.store(up, Ordering::Relaxed);
    }

    fn online(&self, record: &Record) -> bool {
        record.direct || self.vpn_up.load(Ordering::Relaxed)
    }

    /// Whether any torrent skips the VPN.
    pub fn any_direct(&self) -> bool {
        self.all().iter().any(|entry| entry.record().direct)
    }

    pub fn count_stalls(&self, elapsed: Duration) {
        for entry in self.all() {
            if self.online(&entry.record()) {
                entry.count_stall(elapsed);
            }
        }
    }

    pub fn remove(&self, info_hash: &str, delete_files: bool) -> Result<(), Error> {
        let hash = info_hash.to_ascii_lowercase();
        let entry = self.entries().remove(&hash).ok_or(Error::Unknown)?;
        entry.torrent.stop();
        self.records.remove(&hash)?;
        if delete_files {
            match std::fs::remove_dir_all(self.options.download_dir.join(&hash)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        tracing::info!(hash, delete_files, "torrent removed");
        Ok(())
    }

    /// Torrents kobload has no claim to and nobody is watching, longest unused first. Those with a
    /// site's seeding rules to meet are not among them: dropping one early can cost the account.
    fn evictable(&self) -> Vec<Record> {
        let mut records: Vec<Record> = self
            .all()
            .iter()
            .filter(|e| !e.in_use() && !e.owes_seeding())
            .map(|e| e.record())
            .filter(|r| !matches!(r.keep, Keep::Library { .. }))
            .collect();
        records.sort_by_key(|r| r.last_used);
        records
    }

    fn free(&self) -> Option<u64> {
        disk::free(&self.options.download_dir)
            .inspect_err(|error| tracing::warn!(%error, "cannot read free space"))
            .ok()
    }

    fn short_of(&self, need: u64) -> bool {
        self.free()
            .is_some_and(|free| free < need.saturating_add(self.options.free_space_floor))
    }

    /// Drops unused streamed torrents until `need` bytes fit above the floor.
    pub fn make_room(&self, need: u64) -> Result<(), Error> {
        let mut unused = self.evictable().into_iter();
        while self.short_of(need) {
            let oldest = unused.next().ok_or(Error::NoSpace)?;
            self.remove(&oldest.info_hash, true)?;
        }
        Ok(())
    }

    /// Regular upkeep: what to fetch next, seeding goals, unused torrents, disk space.
    pub fn tend(&self, elapsed: Duration) {
        let config = self.config();
        for record in self.evictable() {
            let unused = now() - record.last_used;
            let expired = match record.keep {
                Keep::Listed => unused > LISTED_FOR,
                Keep::Released => self
                    .get(&record.info_hash)
                    .is_ok_and(|entry| entry.has_seeded_enough()),
                _ => unused > i64::from(config.keep_days) * DAY,
            };
            if expired && let Err(error) = self.remove(&record.info_hash, true) {
                tracing::warn!(%error, hash = record.info_hash, "could not drop an unused torrent");
            }
        }
        let no_space = self.make_room(0).is_err();
        for entry in self.all() {
            let complete = entry.is_complete();
            entry.set_no_space(no_space && !complete);
            if complete {
                self.tend_seeding(&entry, &config, elapsed);
            }
        }
    }

    /// Stores what changed since the last call.
    pub fn save(&self) {
        for entry in self.all() {
            let record = entry.record();
            if entry.unsaved(&record)
                && let Err(error) = self.records.save(&record)
            {
                tracing::warn!(%error, "could not store a torrent's record");
            }
        }
    }

    fn tend_seeding(&self, entry: &Entry, config: &EngineConfig, elapsed: Duration) {
        let record = entry.record();
        if record.paused || entry.in_use() {
            return;
        }
        let goals = record.seed.unwrap_or(SeedGoals {
            ratio: config.seed_ratio,
            minutes: config.seed_minutes,
        });
        let finished = seeded_enough(&record, entry.torrent.meta().total_len, goals);
        if !finished && self.online(&record) && entry.torrent.tracker_error().is_none() {
            entry.update(|r| r.seeding_seconds += elapsed.as_secs());
        }
        entry.set_finished(finished);
    }

    pub async fn shutdown(&self) {
        self.save();
        tokio::join!(
            self.swarms.vpn.shutdown_async(),
            self.swarms.direct.shutdown_async(),
        );
    }
}

/// Whether either goal is met; without goals it seeds until it is removed.
#[allow(clippy::cast_precision_loss)]
fn seeded_enough(record: &Record, size: u64, goals: SeedGoals) -> bool {
    goals
        .ratio
        .is_some_and(|ratio| record.uploaded as f64 >= ratio * size as f64)
        || goals
            .minutes
            .is_some_and(|minutes| record.seeding_seconds >= u64::from(minutes) * 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeding_ends_at_whichever_goal_comes_first() {
        let record = |uploaded, seeding_seconds| Record {
            info_hash: String::new(),
            keep: Keep::Streamed,
            last_used: 0,
            uploaded,
            seeding_seconds,
            paused: false,
            private: false,
            direct: false,
            seed: None,
        };
        for (uploaded, seconds, ratio, minutes, enough) in [
            (1000, 0, Some(1.0), None, true),
            (999, 0, Some(1.0), None, false),
            (0, 600, None, Some(10), true),
            (0, 599, None, Some(10), false),
            (1000, 0, Some(1.0), Some(10), true),
            (0, 600, Some(1.0), Some(10), true),
            (9_999_999, 9_999_999, None, None, false),
        ] {
            let goals = SeedGoals { ratio, minutes };
            let got = seeded_enough(&record(uploaded, seconds), 1000, goals);
            assert_eq!(got, enough, "{uploaded} {seconds} {ratio:?} {minutes:?}");
        }
    }
}
