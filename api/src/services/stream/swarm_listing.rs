//! Torrents played without a debrid account: public ones from our own engine, which joins their
//! swarm through the VPN, private ones on Transmission, which their trackers know.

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
use crate::repositories::torrent_listings::{self, Listing};
use crate::repositories::watch::{self, IndexerSourceRow};
use crate::torrents::{StreamWith, TorrentEngine, TorrentSettings};
use crate::watch::{ProcessedRelease, Release};
use nats_jobs::types::{StreamOption, StreamSourceType};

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
    engine: Option<Arc<TorrentEngine>>,
    stream_with: StreamWith,
    access: HashMap<Uuid, Access>,
    counts: Option<JoinHandle<ScrapeResponse>>,
    listed: Vec<StreamOption>,
    on_transmission: Vec<(StreamOption, Listing)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Public,
    Private,
}

pub fn is_swarm(option: &StreamOption) -> bool {
    DebridProviderType::parse(&option.debrid_provider) == Some(DebridProviderType::Torrent)
}

pub fn is_on_engine(option: &StreamOption) -> bool {
    let on_transmission = |key: &str| key.starts_with(torrent_listings::KEY_PREFIX);
    is_swarm(option) && !option.release_key.as_deref().is_some_and(on_transmission)
}

/// `None` when nothing says: a Torznab feed can carry either kind, and guessing wrong puts a
/// private torrent on our engine or a public one outside the VPN.
fn access(source: &IndexerSourceRow, definitions: &DefinitionCache) -> Option<Access> {
    match source.handler_type.as_str() {
        "mam" | "torrentday" => Some(Access::Private),
        "cardigann" => {
            let definition = definitions.get(source.handler_config["definition"].as_str()?)?;
            match definition.site_type.as_deref()? {
                "public" => Some(Access::Public),
                "private" | "semi-private" => Some(Access::Private),
                _ => None,
            }
        }
        _ => None,
    }
}

impl SwarmListing {
    pub async fn open(
        pool: &PgPool,
        provider_id: Uuid,
        engine: Option<Arc<TorrentEngine>>,
        definitions: &DefinitionCache,
    ) -> Option<Self> {
        let settings = TorrentSettings::load(pool)
            .await
            .inspect_err(|error| warn!(%error, "Could not read torrent settings"))
            .ok()?;
        let sources = watch::list_enabled_sources(pool)
            .await
            .inspect_err(|error| warn!(%error, "Could not read indexer sources"))
            .ok()?;
        Some(Self {
            provider_id,
            engine: engine.filter(|_| settings.stream_with != StreamWith::Transmission),
            stream_with: settings.stream_with,
            access: sources
                .iter()
                .filter_map(|s| Some((s.id, access(s, definitions)?)))
                .collect(),
            counts: None,
            listed: Vec::new(),
            on_transmission: Vec::new(),
        })
    }

    /// Asks the trackers about these torrents while the search goes on.
    pub fn count_seeders(&mut self, info_hashes: Vec<String>) {
        let Some(engine) = self.engine.clone().filter(|_| !info_hashes.is_empty()) else {
            return;
        };
        self.counts = Some(tokio::spawn(async move {
            engine
                .scrape(info_hashes, SCRAPE_WAIT)
                .await
                .inspect_err(|error| warn!(%error, "Could not count seeders"))
                .unwrap_or_default()
        }));
    }

    fn access_of(&self, release: &Release) -> Option<Access> {
        match release.indexer.strip_prefix("hash_index:") {
            Some(source) => PUBLIC_INDEX_SOURCES
                .contains(&source)
                .then_some(Access::Public),
            None => self.access.get(&release.indexer_source_id?).copied(),
        }
    }

    /// Lists `result` from Transmission, if that is what plays torrents of its kind.
    pub fn offer_on_transmission(&mut self, result: &ProcessedRelease) {
        let release = &result.release;
        let plays = match self.stream_with {
            StreamWith::Engine => false,
            StreamWith::TransmissionForPrivate => self.access_of(release) == Some(Access::Private),
            StreamWith::Transmission => self.access_of(release).is_some(),
        };
        if !plays || release.seeders == Some(0) || self.on_transmission.len() >= LISTED {
            return;
        }
        // The indexer's own link carries the login its tracker needs; a magnet may not.
        let Some(url) = release
            .download_url
            .as_ref()
            .or(release.magnet_url.as_ref())
        else {
            return;
        };
        let key = torrent_listings::key(release.indexer_source_id, &release.indexer, &release.guid);
        let option = StreamOption {
            id: format!("torrent_{key}_{}", self.provider_id),
            release_title: release.title.clone(),
            size: release.size,
            indexer: release.indexer.clone(),
            release_key: Some(key),
            nzb_ref: None,
            magnet_url: None,
            quality: result
                .parsed_quality
                .as_ref()
                .and_then(|pq| serde_json::to_value(pq).ok()),
            total_score: result.total_score,
            match_score: result.match_score.unwrap_or(0.0),
            quality_score: result.quality_score.unwrap_or(0.0),
            debrid_provider: DebridProviderType::Torrent.as_str().to_string(),
            debrid_provider_id: self.provider_id,
            cached: false,
            source_type: StreamSourceType::Torrent,
            files: Vec::new(),
            publish_date: Some(release.publish_date.clone()),
            binge_group: None,
            playback: None,
            reported_bad: false,
            availability: None,
            group: None,
            audio_languages: Vec::new(),
        };
        let listing = Listing {
            indexer_source_id: release.indexer_source_id,
            indexer: release.indexer.clone(),
            title: release.title.clone(),
            download_url: url.clone(),
            download_id: None,
        };
        self.on_transmission.push((option, listing));
    }

    /// One that Transmission already has plays at once; the rest are only known to be listed.
    async fn finish_on_transmission(
        pool: &PgPool,
        provider_id: Uuid,
        offers: Vec<(StreamOption, Listing)>,
    ) -> Vec<RankCandidate> {
        let listings: Vec<(String, Listing)> = offers
            .iter()
            .filter_map(|(option, listing)| Some((option.release_key.clone()?, listing.clone())))
            .collect();
        if listings.is_empty() {
            return Vec::new();
        }
        let started = match torrent_listings::upsert(pool, &listings).await {
            Ok(started) => started,
            Err(error) => {
                warn!(%error, "Could not store torrent listings");
                return Vec::new();
            }
        };
        let keys: Vec<String> = listings.into_iter().map(|(key, _)| key).collect();
        let known = known_availability(pool, provider_id, &keys).await;
        offers
            .into_iter()
            .map(|(option, _)| {
                let key = option.release_key.as_deref().unwrap_or_default();
                let availability = if started.contains(key) {
                    KnownAvailability::Available
                } else {
                    known
                        .get(key)
                        .copied()
                        .unwrap_or(KnownAvailability::Unknown)
                };
                RankCandidate {
                    option,
                    availability,
                }
            })
            .collect()
    }

    /// Lists `option`, a torrent, from our engine too, if it is certain to be public.
    pub fn offer(&mut self, release: &Release, option: &StreamOption) {
        if self.engine.is_none()
            || self.listed.len() >= LISTED
            || self.access_of(release) != Some(Access::Public)
        {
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
        let mut offers =
            Self::finish_on_transmission(pool, self.provider_id, self.on_transmission).await;
        offers.extend(self.listed.into_iter().filter_map(|option| {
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
        }));
        offers
    }
}
