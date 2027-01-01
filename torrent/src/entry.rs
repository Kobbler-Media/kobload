use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use kob_torrent::swarm::Torrent;
use torrent_proto::{TorrentFile, TorrentState, TorrentStatus};

use crate::record::{Keep, Record};

/// The rest of a torrent waits this long after its last read, so a player that reconnects
/// between requests does not lose bandwidth to it.
const FOCUS_LINGERS: Duration = Duration::from_secs(120);
/// What warming fetches of a file: enough for a player to start, and its index at the end.
const WARM_HEAD: u64 = 16 << 20;
const WARM_TAIL: u64 = 4 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Selection {
    Nothing,
    Warm(BTreeSet<usize>),
    Files(BTreeSet<usize>),
}

#[derive(Default)]
struct Stall {
    have_pieces: u32,
    lasted: Duration,
}

#[derive(Default)]
struct Use {
    readers: usize,
    last_read: Option<Instant>,
}

/// One torrent the service knows.
pub struct Entry {
    pub torrent: Torrent,
    record: Mutex<Record>,
    saved: Mutex<Option<Record>>,
    uploaded_before: u64,
    files: Mutex<HashMap<usize, Use>>,
    warmed: Mutex<BTreeSet<usize>>,
    selection: Mutex<Selection>,
    stall: Mutex<Stall>,
    no_space: AtomicBool,
    finished: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Held while a client reads a file.
pub struct Reading {
    entry: Arc<Entry>,
    file: usize,
}

impl Drop for Reading {
    fn drop(&mut self) {
        let mut files = lock(&self.entry.files);
        if let Some(used) = files.get_mut(&self.file) {
            used.readers = used.readers.saturating_sub(1);
            used.last_read = Some(Instant::now());
        }
        drop(files);
        self.entry.plan();
    }
}

impl Entry {
    pub fn new(torrent: Torrent, record: Record) -> Self {
        Self {
            torrent,
            uploaded_before: record.uploaded,
            record: Mutex::new(record),
            saved: Mutex::default(),
            files: Mutex::default(),
            warmed: Mutex::default(),
            selection: Mutex::new(Selection::Nothing),
            stall: Mutex::default(),
            no_space: AtomicBool::new(false),
            finished: AtomicBool::new(false),
        }
    }

    pub fn record(&self) -> Record {
        let mut record = lock(&self.record);
        record.uploaded = self.uploaded_before + self.torrent.stats().uploaded_bytes;
        record.clone()
    }

    /// Whether `record` differs from the one this was last asked about.
    pub fn unsaved(&self, record: &Record) -> bool {
        lock(&self.saved).replace(record.clone()).as_ref() != Some(record)
    }

    pub fn update(&self, change: impl FnOnce(&mut Record)) {
        change(&mut lock(&self.record));
        self.plan();
    }

    pub fn has_file(&self, file: usize) -> bool {
        self.torrent.file_path(file).is_some()
    }

    /// Marks `file` as being read. A `played` file makes the whole torrent worth fetching.
    pub fn read(self: &Arc<Self>, file: usize, played: bool, now: i64) -> Reading {
        lock(&self.files).entry(file).or_default().readers += 1;
        self.update(|record| {
            record.last_used = now;
            if played && record.keep == Keep::Listed {
                record.keep = Keep::Streamed;
            }
        });
        Reading {
            entry: Arc::clone(self),
            file,
        }
    }

    pub fn warm(&self, file: usize) {
        lock(&self.warmed).insert(file);
        self.plan();
    }

    pub fn in_use(&self) -> bool {
        lock(&self.files)
            .values()
            .any(|f| f.readers > 0 || f.last_read.is_some_and(|at| at.elapsed() < FOCUS_LINGERS))
    }

    pub fn set_no_space(&self, no_space: bool) {
        self.no_space.store(no_space, Ordering::Relaxed);
        self.plan();
    }

    /// It seeded as long as it should.
    pub fn set_finished(&self, finished: bool) {
        self.finished.store(finished, Ordering::Relaxed);
        self.plan();
    }

    /// Adds `elapsed` to the time a running download has gone without a new piece.
    pub fn count_stall(&self, elapsed: Duration) {
        let have_pieces = self.torrent.stats().have_pieces;
        let running = self.status().state == TorrentState::Downloading;
        let mut stall = lock(&self.stall);
        if running && stall.have_pieces == have_pieces {
            stall.lasted += elapsed;
        } else {
            stall.lasted = Duration::ZERO;
        }
        stall.have_pieces = have_pieces;
    }

    pub fn has_seeded_enough(&self) -> bool {
        self.finished.load(Ordering::Relaxed)
    }

    /// Whether a site's rules still want it seeded.
    pub fn owes_seeding(&self) -> bool {
        let record = lock(&self.record);
        (record.private || record.seed.is_some())
            && record.keep != Keep::Listed
            && !self.has_seeded_enough()
    }

    pub fn is_complete(&self) -> bool {
        self.torrent.stats().have_pieces == self.torrent.meta().piece_count()
    }

    fn file_complete(&self, file: usize, have: &[bool]) -> bool {
        let meta = self.torrent.meta();
        let Some(f) = meta.files.get(file) else {
            return true;
        };
        meta.pieces_in(f.offset, f.offset + f.len)
            .all(|p| have.get(p as usize).copied().unwrap_or(false))
    }

    /// Decides what is fetched: the files being read until they are complete, then the rest.
    pub fn plan(&self) {
        let record = lock(&self.record).clone();
        let held = record.paused
            || self.no_space.load(Ordering::Relaxed)
            || self.finished.load(Ordering::Relaxed);
        self.torrent.set_paused(held && !self.in_use());
        let want = if record.keep == Keep::Listed {
            Selection::Warm(lock(&self.warmed).clone())
        } else {
            Selection::Files(self.focus())
        };
        let mut selection = lock(&self.selection);
        if *selection == want {
            return;
        }
        for file in 0..self.torrent.meta().files.len() {
            let _ = self.torrent.deselect_file(file);
        }
        match &want {
            Selection::Nothing => {}
            Selection::Files(files) => {
                for &file in files {
                    let _ = self.torrent.select_file(file);
                }
            }
            Selection::Warm(files) => {
                for &file in files {
                    for range in self.warm_ranges(file) {
                        let _ = self.torrent.select_range(file, range);
                    }
                }
            }
        }
        *selection = want;
    }

    fn warm_ranges(&self, file: usize) -> [Range<u64>; 2] {
        let len = self.torrent.meta().files.get(file).map_or(0, |f| f.len);
        [0..len.min(WARM_HEAD), len.saturating_sub(WARM_TAIL)..len]
    }

    fn focus(&self) -> BTreeSet<usize> {
        let have = self.torrent.have_pieces();
        let reading: BTreeSet<usize> = lock(&self.files)
            .iter()
            .filter(|(_, f)| {
                f.readers > 0 || f.last_read.is_some_and(|at| at.elapsed() < FOCUS_LINGERS)
            })
            .map(|(&file, _)| file)
            .filter(|&file| !self.file_complete(file, &have))
            .collect();
        if reading.is_empty() {
            (0..self.torrent.meta().files.len())
                .filter(|&file| self.has_file(file))
                .collect()
        } else {
            reading
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn status(&self) -> TorrentStatus {
        let meta = self.torrent.meta();
        let stats = self.torrent.stats();
        let record = self.record();
        let complete = stats.have_pieces == meta.piece_count();
        let state = if complete && !record.paused && self.finished.load(Ordering::Relaxed) {
            TorrentState::Finished
        } else if record.paused {
            TorrentState::Paused
        } else if complete {
            TorrentState::Seeding
        } else if self.no_space.load(Ordering::Relaxed) {
            TorrentState::NoSpace
        } else if record.keep == Keep::Listed {
            TorrentState::Idle
        } else {
            TorrentState::Downloading
        };
        TorrentStatus {
            info_hash: record.info_hash,
            name: meta.name.clone(),
            category: match record.keep {
                Keep::Library { category } => Some(category),
                Keep::Listed | Keep::Streamed | Keep::Released => None,
            },
            state,
            total_bytes: meta.total_len,
            downloaded_bytes: (u64::from(stats.have_pieces) * u64::from(meta.piece_len))
                .min(meta.total_len),
            uploaded_bytes: record.uploaded,
            download_bps: stats.download_bps as u64,
            upload_bps: stats.upload_bps as u64,
            peers: stats.peers_live,
            seeding_seconds: record.seeding_seconds,
            stalled_seconds: lock(&self.stall).lasted.as_secs(),
            tracker_error: self.torrent.tracker_error(),
            storage: self.storage(),
            files: self.files(),
        }
    }

    /// The file itself for a single-file torrent, else the folder it all sits in.
    fn storage(&self) -> String {
        let meta = self.torrent.meta();
        let first = (0..meta.files.len()).find_map(|f| Some((f, self.torrent.file_path(f)?)));
        let Some((file, path)) = first else {
            return String::new();
        };
        let up = if meta.multi_file {
            meta.files[file].path.len()
        } else {
            0
        };
        path.ancestors()
            .nth(up)
            .unwrap_or(path)
            .to_string_lossy()
            .into_owned()
    }

    fn files(&self) -> Vec<TorrentFile> {
        self.torrent
            .meta()
            .files
            .iter()
            .enumerate()
            .filter(|(index, _)| self.has_file(*index))
            .map(|(index, f)| TorrentFile {
                index,
                path: f.path.join("/"),
                size: f.len,
            })
            .collect()
    }
}
