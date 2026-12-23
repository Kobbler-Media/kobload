use crate::indexers::{Access, IndexerResolver};
use crate::repositories::watch::IndexerSourceRow;

/// Hash index sources that only ever list public torrents. The index also learns hashes from
/// live searches and feeds, private trackers' included, so anything else counts as unknown.
const PUBLIC_INDEX_SOURCES: [&str; 7] = [
    "torrentio",
    "stremthru",
    "eztv",
    "dht",
    "tpb",
    "magnetdb",
    "rarbg_dump",
];

/// Who may join the swarm of a torrent `indexer` listed; `None` when nothing says.
pub fn access(
    indexers: &dyn IndexerResolver,
    indexer: &str,
    source: Option<&IndexerSourceRow>,
) -> Option<Access> {
    if let Some(index) = indexer.strip_prefix("hash_index:") {
        return PUBLIC_INDEX_SOURCES
            .contains(&index)
            .then_some(Access::Public);
    }
    let source = source?;
    if source.handler_type == "prowlarr_rss" {
        return Access::parse(source.tracker_access.as_deref()?);
    }
    indexers.get(&source.handler_type)?.access(source)
}
