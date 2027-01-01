mod config;
mod status;
mod torrent;

pub use config::EngineConfig;
pub use status::{EngineStatus, VpnStatus};
pub use torrent::{
    AddRequest, ReleaseRequest, ScrapeRequest, ScrapeResponse, SeedGoals, SwarmCounts, TorrentFile,
    TorrentState, TorrentStatus,
};
// Both engines are reached through the same signed URLs and keys.
pub use usenet_proto::{
    Purpose, SecretError, StreamClaims, TokenError, check_secrets, keys_match, sign, verify,
};
