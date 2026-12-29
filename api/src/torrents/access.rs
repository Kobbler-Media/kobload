use crate::indexers::{Access, IndexerResolver};
use crate::repositories::watch::IndexerSourceRow;

/// Hash index sources that only ever list public torrents. The index also learns hashes from
/// live searches and feeds, private trackers' included, so anything else counts as unknown.
const PUBLIC_INDEX_SOURCES: [&str; 8] = [
    "torrentio",
    "stremthru",
    "eztv",
    "dht",
    "tpb",
    "yts",
    "magnetdb",
    "rarbg_dump",
];

/// In front of the site's name, for what a public site itself listed.
pub const PUBLIC_SITE: &str = "site:";

/// Who may join the swarm of a torrent `indexer` listed; `None` when nothing says.
pub fn access(
    indexers: &dyn IndexerResolver,
    indexer: &str,
    source: Option<&IndexerSourceRow>,
) -> Option<Access> {
    if let Some(index) = indexer.strip_prefix("hash_index:") {
        let public = index.starts_with(PUBLIC_SITE) || PUBLIC_INDEX_SOURCES.contains(&index);
        return public.then_some(Access::Public);
    }
    let source = source?;
    if source.handler_type == "prowlarr_rss" {
        return Access::parse(source.tracker_access.as_deref()?);
    }
    indexers.get(&source.handler_type)?.access(source)
}
