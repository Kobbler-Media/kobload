use std::io;
use std::path::{Path, PathBuf};

use engine_kit::write_private;
use serde::{Deserialize, Serialize};
use torrent_proto::SeedGoals;

/// Why a torrent is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Keep {
    /// Listed or warmed, but never played: only what was warmed is fetched.
    Listed,
    /// Played at least once: fetched whole, and dropped once unused.
    Streamed,
    /// A library download, which kobload removes or releases.
    Library { category: String },
    /// A library download kobload has imported: dropped once it has seeded enough.
    Released,
}

/// What outlives a restart, next to the torrent's `.torrent`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub info_hash: String,
    pub keep: Keep,
    /// Unix seconds.
    pub last_used: i64,
    pub uploaded: u64,
    pub seeding_seconds: u64,
    pub paused: bool,
    /// From a private site, whatever the torrent itself says.
    #[serde(default)]
    pub private: bool,
    /// Uses the server's own connection, not the VPN.
    #[serde(default)]
    pub direct: bool,
    /// Instead of the engine's own goals.
    #[serde(default)]
    pub seed: Option<SeedGoals>,
}

/// The folder records live in.
pub struct Records(PathBuf);

impl Records {
    pub fn open(dir: PathBuf) -> io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn torrent(&self, info_hash: &str) -> PathBuf {
        self.0.join(format!("{info_hash}.torrent"))
    }

    fn record(&self, info_hash: &str) -> PathBuf {
        self.0.join(format!("{info_hash}.json"))
    }

    pub fn save(&self, record: &Record) -> io::Result<()> {
        write_private(
            &self.record(&record.info_hash),
            &serde_json::to_vec(record)?,
        )
    }

    pub fn save_torrent(&self, info_hash: &str, torrent: &[u8]) -> io::Result<()> {
        write_private(&self.torrent(info_hash), torrent)
    }

    pub fn remove(&self, info_hash: &str) -> io::Result<()> {
        for path in [self.record(info_hash), self.torrent(info_hash)] {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }

    /// Every record with its `.torrent`. Unreadable ones are skipped, and stay on disk.
    pub fn load(&self) -> io::Result<Vec<(Record, Vec<u8>)>> {
        let mut found = Vec::new();
        for file in std::fs::read_dir(&self.0)? {
            let path = file?.path();
            if path.extension().is_some_and(|e| e == "json") {
                match self.load_one(&path) {
                    Ok(loaded) => found.push(loaded),
                    Err(error) => {
                        tracing::warn!(%error, path = %path.display(), "skipping a torrent record");
                    }
                }
            }
        }
        Ok(found)
    }

    fn load_one(&self, path: &Path) -> io::Result<(Record, Vec<u8>)> {
        let record: Record = serde_json::from_slice(&std::fs::read(path)?)?;
        let torrent = std::fs::read(self.torrent(&record.info_hash))?;
        Ok((record, torrent))
    }
}
