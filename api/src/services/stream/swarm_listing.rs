//! Torrents played without a debrid account: public ones from our own engine, which joins their
//! swarm through the VPN, private ones on Transmission, which their trackers know. A site's own
//! choice of download app goes before both.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;
use tokio::task::JoinHandle;
use torrent_proto::ScrapeResponse;
use tracing::warn;
use uuid::Uuid;

use super::availability::known_availability;
use super::listed_download::plays_now;
use super::ranking::{KnownAvailability, RankCandidate};
use crate::debrid::DebridProviderType;
use crate::indexers::{Access, IndexerResolver};
use crate::repositories::torrent_listings::{self, Listing};
use crate::repositories::watch::{self, IndexerSourceRow};
use crate::services::client_route::{TORRENT_ENGINE, picked_client};
use crate::torrents::{StreamWith, TorrentEngine, TorrentSettings, access};
use crate::usenet::outputs::Target;
use crate::watch::{ProcessedRelease, Release};
use nats_jobs::types::{StreamOption, StreamSourceType};

/// Trackers answer in a round trip or two; this runs beside the search.
const SCRAPE_WAIT: Duration = Duration::from_millis(1200);
/// A download app answers in milliseconds; the search does not wait for one that is down.
const LOOK_WAIT: Duration = Duration::from_millis(1500);
/// Fewer than this rarely keep up with a film.
const SEEDERS_TO_PLAY: u32 = 5;
/// Kept per search: each is a second listing of a torrent.
const LISTED: usize = 15;

pub struct SwarmListing {
    provider_id: Uuid,
    http: reqwest::Client,
    engine: Option<Arc<TorrentEngine>>,
    stream_with: StreamWith,
    indexers: Arc<dyn IndexerResolver>,
    sources: HashMap<Uuid, IndexerSourceRow>,
    counts: Option<JoinHandle<ScrapeResponse>>,
    /// The type of the download app each of these sites is set to use.
    picked: HashMap<Uuid, String>,
    listed: Vec<StreamOption>,
    downloads: Vec<(StreamOption, Listing)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlaysAs {
    /// Our engine joins the swarm for as long as someone watches.
    Swarm,
    /// An ordinary download, with its site's seeding rules.
    Download,
}

/// The count a site gave with this release, unless it comes from the index, where it is as
/// old as the entry.
pub fn seeders_now(release: &Release) -> Option<u32> {
    release
        .seeders
        .filter(|_| !release.indexer.starts_with("hash_index:"))
        .and_then(|seeders| u32::try_from(seeders).ok())
}

pub fn is_swarm(option: &StreamOption) -> bool {
    DebridProviderType::parse(&option.debrid_provider) == Some(DebridProviderType::Torrent)
}

pub fn is_on_engine(option: &StreamOption) -> bool {
    let as_download = |key: &str| key.starts_with(torrent_listings::KEY_PREFIX);
    is_swarm(option) && !option.release_key.as_deref().is_some_and(as_download)
}

impl SwarmListing {
    pub async fn open(
        pool: &PgPool,
        http: &reqwest::Client,
        provider_id: Uuid,
        engine: Option<Arc<TorrentEngine>>,
        indexers: Arc<dyn IndexerResolver>,
    ) -> Option<Self> {
        let settings = TorrentSettings::load(pool)
            .await
            .inspect_err(|error| warn!(%error, "Could not read torrent settings"))
            .ok()?;
        Some(Self {
            provider_id,
            http: http.clone(),
            engine,
            stream_with: settings.stream_with,
            indexers,
            sources: HashMap::new(),
            counts: None,
            picked: HashMap::new(),
            listed: Vec::new(),
            downloads: Vec::new(),
        })
    }

    /// To be called once the search is over: a site's first answer may be what tells that it
    /// is private.
    pub async fn read_sources(&mut self, pool: &PgPool) {
        match watch::list_indexer_sources(pool).await {
            Ok(sources) => self.sources = sources.into_iter().map(|s| (s.id, s)).collect(),
            Err(error) => warn!(%error, "Could not read indexer sources"),
        }
        for source in self.sources.values() {
            let Some(id) = source.download_client_id else {
                continue;
            };
            match picked_client(pool, id).await {
                Ok(Some(client)) => {
                    self.picked.insert(source.id, client.client_type);
                }
                Ok(None) => {}
                Err(error) => warn!(%error, "Could not read a site's download app"),
            }
        }
    }

    /// Asks the trackers about these torrents while the search goes on.
    pub fn count_seeders(&mut self, info_hashes: Vec<String>) {
        if info_hashes.is_empty() || self.stream_with == StreamWith::Transmission {
            return;
        }
        let Some(engine) = self.engine.clone() else {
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
        let source = release
            .indexer_source_id
            .and_then(|id| self.sources.get(&id));
        access(self.indexers.as_ref(), &release.indexer, source)
    }

    fn picked_for(&self, release: &Release) -> Option<&str> {
        if release.indexer.starts_with("hash_index:") {
            return None;
        }
        Some(self.picked.get(&release.indexer_source_id?)?.as_str())
    }

    fn plays_as(&self, release: &Release) -> Option<PlaysAs> {
        let access = self.access_of(release);
        let swarm =
            || (self.engine.is_some() && access == Some(Access::Public)).then_some(PlaysAs::Swarm);
        match (self.picked_for(release), self.stream_with) {
            (Some(TORRENT_ENGINE), _) if access == Some(Access::Public) => swarm(),
            (Some(TORRENT_ENGINE), _) => self.engine.is_some().then_some(PlaysAs::Download),
            (Some("transmission"), _) => Some(PlaysAs::Download),
            (Some(_), _) => None,
            (None, StreamWith::Engine) => swarm(),
            (None, StreamWith::TransmissionForPrivate) if access == Some(Access::Private) => {
                Some(PlaysAs::Download)
            }
            (None, StreamWith::TransmissionForPrivate) => swarm(),
            (None, StreamWith::Transmission) => access.map(|_| PlaysAs::Download),
        }
    }

    /// Before `read_sources` this only knows what came from the index.
    pub fn plays(&self, release: &Release) -> bool {
        self.plays_as(release).is_some()
    }

    /// Lists `result` as a download to watch, if that is how torrents of its kind are played.
    pub fn offer_download(&mut self, result: &ProcessedRelease) {
        let release = &result.release;
        if self.plays_as(release) != Some(PlaysAs::Download)
            || release.seeders == Some(0)
            || self.downloads.len() >= LISTED
        {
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
            seeders: seeders_now(release),
            copy_of: None,
        };
        let listing = Listing {
            indexer_source_id: release.indexer_source_id,
            indexer: release.indexer.clone(),
            title: release.title.clone(),
            download_url: url.clone(),
            download_id: None,
        };
        self.downloads.push((option, listing));
    }

    /// One that was started before may play at once; the rest have to download first, and are
    /// listed so that nothing starts several of them looking for one that plays.
    async fn finish_downloads(
        pool: &PgPool,
        http: &reqwest::Client,
        engine: Option<&TorrentEngine>,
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
        let started = &started;
        let offers = offers.into_iter().map(|(option, _)| async move {
            let key = option.release_key.as_deref().unwrap_or_default();
            let target = Target::from_title(&option.release_title);
            let plays_now = started.contains(key)
                && tokio::time::timeout(LOOK_WAIT, plays_now(pool, http, engine, key, &target))
                    .await
                    .is_ok_and(|looked| {
                        looked
                            .inspect_err(|error| warn!(%error, "Could not ask the download app"))
                            .unwrap_or(false)
                    });
            RankCandidate {
                availability: if plays_now {
                    KnownAvailability::Available
                } else {
                    KnownAvailability::LikelyDead
                },
                option,
            }
        });
        futures::future::join_all(offers).await
    }

    /// Lists `option`, a torrent, from our engine too, if it is certain to be public.
    pub fn offer(&mut self, release: &Release, option: &StreamOption) {
        if self.listed.len() >= LISTED || self.plays_as(release) != Some(PlaysAs::Swarm) {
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
    /// what nobody seeds. Puts the trackers' counts on both.
    pub async fn finish(self, pool: &PgPool, others: &mut [RankCandidate]) -> Vec<RankCandidate> {
        let counts = match self.counts {
            Some(counts) => counts.await.unwrap_or_default(),
            None => HashMap::new(),
        };
        for other in others.iter_mut() {
            let key = other.option.release_key.as_deref();
            if let Some(count) = key.and_then(|key| counts.get(key)) {
                other.option.seeders = Some(count.seeders);
            }
        }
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
        let engine = self.engine.as_deref();
        let mut offers = Self::finish_downloads(pool, &self.http, engine, self.downloads).await;
        offers.extend(self.listed.into_iter().filter_map(|mut option| {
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
            if let Some(count) = counts.get(key) {
                option.seeders = Some(count.seeders);
            }
            Some(RankCandidate {
                option,
                availability,
            })
        }));
        offers
    }
}
