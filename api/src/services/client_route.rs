//! Which download client gets a release.

use crate::indexers::{Access, IndexerResolver};
use crate::repositories::watch::IndexerSourceRow;
use crate::repositories::{RepositoryError, clients};
use crate::torrents::{self, TorrentSettings};
use crate::types::DownloadClientConfig;
use crate::vpn::VpnSettings;
use sqlx::PgPool;
use uuid::Uuid;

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

    /// The app its site's settings name. What the index lists is not from a site.
    fn picked(&self) -> Option<Uuid> {
        self.source
            .filter(|_| !self.indexer.starts_with("hash_index:"))?
            .download_client_id
    }

    /// Whether `client` gets it as a private site's torrent. Private trackers don't know our
    /// engine, so it only gets theirs where the site's settings name it.
    pub fn private_on(
        &self,
        indexers: &dyn IndexerResolver,
        client: &DownloadClientConfig,
    ) -> Result<bool, &'static str> {
        let access = self.access(indexers);
        let private = access == Some(Access::Private);
        if client.client_type != TORRENT_ENGINE {
            return Ok(private);
        }
        if self.picked() == Some(client.id) {
            return Ok(access != Some(Access::Public));
        }
        if private {
            return Err("the torrent engine takes private torrents only from sites set to use it");
        }
        Ok(false)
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
    if let Some(id) = listed.picked()
        && let Some(client) = picked_client(pool, id).await?
        && client.protocol == listed.protocol
    {
        return Ok(Some(client));
    }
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

/// The app a site's settings name, unless it is off or could not work.
pub(super) async fn picked_client(
    pool: &PgPool,
    id: Uuid,
) -> Result<Option<DownloadClientConfig>, RepositoryError> {
    let client = clients::get_enabled_client_by_id(pool, id).await?;
    match client {
        Some(c) if c.client_type == TORRENT_ENGINE && !has_vpn(pool).await? => Ok(None),
        client => Ok(client),
    }
}

/// Without a VPN file the engine could never fetch anything. While the VPN is only down,
/// downloads wait for it rather than going out on the server's own connection.
async fn has_vpn(pool: &PgPool) -> Result<bool, RepositoryError> {
    Ok(VpnSettings::load(pool).await?.wireguard.is_some())
}

pub(super) async fn engine(pool: &PgPool) -> Result<Option<DownloadClientConfig>, RepositoryError> {
    if !TorrentSettings::load(pool).await?.engine_downloads() || !has_vpn(pool).await? {
        return Ok(None);
    }
    clients::get_torrent_engine_client(pool).await
}
