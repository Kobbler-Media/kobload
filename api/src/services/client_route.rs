//! Which download client gets a release.

use crate::indexers::{Access, IndexerResolver};
use crate::repositories::watch::IndexerSourceRow;
use crate::repositories::{RepositoryError, clients};
use crate::torrents::{self, TorrentSettings};
use crate::types::DownloadClientConfig;
use crate::vpn::VpnSettings;
use sqlx::PgPool;

pub const TORRENT_ENGINE: &str = "torrent";

/// How a client is to treat a torrent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Terms {
    pub private: bool,
    pub skip_vpn: bool,
}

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

    /// The site whose settings decide. What the index lists is not from a site.
    fn site(&self) -> Option<&IndexerSourceRow> {
        self.source
            .filter(|_| !self.indexer.starts_with("hash_index:"))
    }

    /// Private trackers don't know our engine, so it only gets their torrents where the site's
    /// settings name it.
    pub fn terms_on(
        &self,
        indexers: &dyn IndexerResolver,
        client: &DownloadClientConfig,
    ) -> Result<Terms, &'static str> {
        let access = self.access(indexers);
        let mut terms = Terms {
            private: access == Some(Access::Private),
            skip_vpn: false,
        };
        if client.client_type != TORRENT_ENGINE {
            return Ok(terms);
        }
        if let Some(site) = self.site()
            && site.download_client_id == Some(client.id)
        {
            terms.private = access != Some(Access::Public);
            terms.skip_vpn = skips_vpn(indexers, site);
        } else if terms.private {
            return Err("the torrent engine takes private torrents only from sites set to use it");
        }
        Ok(terms)
    }

    fn may_use_debrid(&self) -> bool {
        self.indexer.starts_with("hash_index:")
            || self
                .source
                .is_some_and(|s| matches!(s.debrid_mode.as_str(), "always" | "both"))
    }
}

/// Never for a public site: anyone can watch its swarms and would see the server's address.
fn skips_vpn(indexers: &dyn IndexerResolver, site: &IndexerSourceRow) -> bool {
    site.skip_vpn && torrents::access(indexers, &site.name, Some(site)) != Some(Access::Public)
}

pub async fn choose(
    pool: &PgPool,
    indexers: &dyn IndexerResolver,
    listed: &Listed<'_>,
) -> Result<Option<DownloadClientConfig>, RepositoryError> {
    if let Some(site) = listed.site()
        && let Some(client) = picked_client(pool, indexers, site).await?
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
    indexers: &dyn IndexerResolver,
    site: &IndexerSourceRow,
) -> Result<Option<DownloadClientConfig>, RepositoryError> {
    let Some(id) = site.download_client_id else {
        return Ok(None);
    };
    let client = clients::get_enabled_client_by_id(pool, id).await?;
    match client {
        Some(c)
            if c.client_type == TORRENT_ENGINE
                && !skips_vpn(indexers, site)
                && !has_vpn(pool).await? =>
        {
            Ok(None)
        }
        client => Ok(client),
    }
}

/// Without a VPN file the engine could not fetch anything that needs the VPN. While the VPN is only down,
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
