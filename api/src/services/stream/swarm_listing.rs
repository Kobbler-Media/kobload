//! Torrents offered from our own engine, which joins their swarm through the VPN.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;
use tokio::task::JoinHandle;
use torrent_proto::ScrapeResponse;
use tracing::warn;
use uuid::Uuid;

use super::availability::known_availability;
use super::ranking::{KnownAvailability, RankCandidate};
use crate::debrid::DebridProviderType;
use crate::indexers::cardigann::DefinitionCache;
use crate::repositories::watch::IndexerSourceRow;
use crate::torrents::{StreamWith, TorrentEngine, TorrentSettings};
use crate::watch::Release;
use nats_jobs::types::StreamOption;

/// Trackers answer in a round trip or two; this runs beside the search.
const SCRAPE_WAIT: Duration = Duration::from_millis(1200);
/// Fewer than this rarely keep up with a film.
const SEEDERS_TO_PLAY: u32 = 5;
/// Kept per search: each is a second listing of a torrent.
const LISTED: usize = 15;

/// Hash index sources that only ever list public torrents. The index also learns hashes from
/// live searches and feeds, private trackers' included, so anything else counts as private.
const PUBLIC_INDEX_SOURCES: [&str; 7] = [
    "torrentio",
    "stremthru",
    "eztv",
    "dht",
    "tpb",
    "magnetdb",
    "rarbg_dump",
];

pub struct SwarmListing {
    provider_id: Uuid,
    engine: Arc<TorrentEngine>,
    public_sources: HashSet<Uuid>,
    counts: Option<JoinHandle<ScrapeResponse>>,
    listed: Vec<StreamOption>,
}

pub fn is_swarm(option: &StreamOption) -> bool {
    DebridProviderType::parse(&option.debrid_provider) == Some(DebridProviderType::Torrent)
}

fn public_sources(sources: &[IndexerSourceRow], definitions: &DefinitionCache) -> HashSet<Uuid> {
    sources
        .iter()
        .filter(|source| {
            source.handler_type == "cardigann"
                && source.handler_config["definition"]
                    .as_str()
                    .and_then(|id| definitions.get(id))
                    .is_some_and(|d| d.site_type.as_deref() == Some("public"))
        })
        .map(|source| source.id)
        .collect()
}

impl SwarmListing {
    pub async fn open(
        pool: &PgPool,
        provider_id: Uuid,
        engine: Arc<TorrentEngine>,
        sources: &[IndexerSourceRow],
        definitions: &DefinitionCache,
    ) -> Option<Self> {
        let settings = TorrentSettings::load(pool)
            .await
            .inspect_err(|error| warn!(%error, "Could not read torrent settings"))
            .ok()?;
        (settings.stream_with != StreamWith::Transmission).then(|| Self {
            provider_id,
            engine,
            public_sources: public_sources(sources, definitions),
            counts: None,
            listed: Vec::new(),
        })
    }

    /// Asks the trackers about these torrents while the search goes on.
    pub fn count_seeders(&mut self, info_hashes: Vec<String>) {
        if info_hashes.is_empty() {
            return;
        }
        let engine = Arc::clone(&self.engine);
        self.counts = Some(tokio::spawn(async move {
            engine
                .scrape(info_hashes, SCRAPE_WAIT)
                .await
                .inspect_err(|error| warn!(%error, "Could not count seeders"))
                .unwrap_or_default()
        }));
    }

    fn is_public(&self, release: &Release) -> bool {
        match release.indexer.strip_prefix("hash_index:") {
            Some(source) => PUBLIC_INDEX_SOURCES.contains(&source),
            None => release
                .indexer_source_id
                .is_some_and(|id| self.public_sources.contains(&id)),
        }
    }

    /// Lists `option`, a torrent, from our engine too, if it is certain to be public.
    pub fn offer(&mut self, release: &Release, option: &StreamOption) {
        if self.listed.len() >= LISTED || !self.is_public(release) {
            return;
        }
        let mut option = option.clone();
        let file = option.files.first().map(|f| format!("_f{}", f.id));
        option.id = format!(
            "torrent_{}{}_{}",
            option.release_key.as_deref().unwrap_or_default(),
            file.unwrap_or_default(),
            self.provider_id
        );
        option.debrid_provider = DebridProviderType::Torrent.as_str().to_string();
        option.debrid_provider_id = self.provider_id;
        self.listed.push(option);
    }

    /// The offers worth listing beside `others`: not what an account has cached already, nor
    /// what nobody seeds.
    pub async fn finish(self, pool: &PgPool, others: &[RankCandidate]) -> Vec<RankCandidate> {
        let cached: HashSet<&str> = others
            .iter()
            .filter(|c| {
                matches!(
                    c.availability,
                    KnownAvailability::InAccount
                        | KnownAvailability::Available
                        | KnownAvailability::LikelyAvailable
                )
            })
            .filter_map(|c| c.option.release_key.as_deref())
            .collect();
        let keys: Vec<String> = self
            .listed
            .iter()
            .filter_map(|o| o.release_key.clone())
            .collect();
        let known = known_availability(pool, self.provider_id, &keys).await;
        let counts = match self.counts {
            Some(counts) => counts.await.unwrap_or_default(),
            None => HashMap::new(),
        };
        self.listed
            .into_iter()
            .filter_map(|option| {
                let key = option.release_key.as_deref()?;
                if cached.contains(key) {
                    return None;
                }
                let availability = match (known.get(key), counts.get(key).map(|c| c.seeders)) {
                    (_, Some(0)) => return None,
                    (Some(KnownAvailability::Available), _) => KnownAvailability::Available,
                    (_, Some(seeders)) if seeders >= SEEDERS_TO_PLAY => KnownAvailability::Seeded,
                    (Some(known), _) => *known,
                    (None, Some(_)) => KnownAvailability::LikelyDead,
                    (None, None) => KnownAvailability::Unknown,
                };
                Some(RankCandidate {
                    option,
                    availability,
                })
            })
            .collect()
    }
}
