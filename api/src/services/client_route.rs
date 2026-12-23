//! Which download client gets a release.

use crate::indexers::{Access, IndexerResolver};
use crate::repositories::watch::IndexerSourceRow;
use crate::repositories::{RepositoryError, clients};
use crate::torrents::{self, TorrentSettings};
use crate::types::DownloadClientConfig;
use crate::vpn::VpnSettings;
use sqlx::PgPool;

pub const TORRENT_ENGINE: &str = "torrent";

pub struct Listed<'a> {
    pub protocol: &'a str,
    /// The indexer that listed it, or `hash_index:<source>`.
    pub indexer: &'a str,
    pub source: Option<&'a IndexerSourceRow>,
}

impl Listed<'_> {
    fn access(&self, indexers: &dyn IndexerResolver) -> Option<Access> {
        torrents::access(indexers, self.indexer, self.source)
    }

    /// Our engine is not a client private trackers know, so theirs never reach it.
    pub fn is_private(&self, indexers: &dyn IndexerResolver) -> bool {
        self.access(indexers) == Some(Access::Private)
    }

    fn may_use_debrid(&self) -> bool {
        self.indexer.starts_with("hash_index:")
            || self
                .source
                .is_some_and(|s| matches!(s.debrid_mode.as_str(), "always" | "both"))
    }
}

pub async fn choose(
    pool: &PgPool,
    indexers: &dyn IndexerResolver,
    listed: &Listed<'_>,
) -> Result<Option<DownloadClientConfig>, RepositoryError> {
    if listed.protocol == "torrent" {
        if listed.may_use_debrid()
            && let Some(debrid) = clients::get_default_debrid_client(pool).await?
        {
            return Ok(Some(debrid));
        }
        if listed.access(indexers) == Some(Access::Public)
            && let Some(engine) = engine(pool).await?
        {
            return Ok(Some(engine));
        }
    }
    clients::get_default_client_for_protocol(pool, listed.protocol).await
}

/// Without a VPN file it could never fetch anything. While the VPN is only down, downloads wait
/// for it rather than going out on the server's own connection.
pub(super) async fn engine(pool: &PgPool) -> Result<Option<DownloadClientConfig>, RepositoryError> {
    if !TorrentSettings::load(pool).await?.engine_downloads()
        || VpnSettings::load(pool).await?.wireguard.is_none()
    {
        return Ok(None);
    }
    clients::get_torrent_engine_client(pool).await
}
