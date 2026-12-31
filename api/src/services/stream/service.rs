//! Stream search service — searches indexers, scores releases, checks debrid availability.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sqlx::PgPool;
use tracing::{info, warn};
use uuid::Uuid;

use super::availability::known_availability;
use super::ranking::{KnownAvailability, RankCandidate, RankPreferences, RankProvider};
use super::search_log::ListedSearch;
use super::swarm_listing::{SwarmListing, is_swarm};
use super::{gather, usenet_listing, usenet_pack_slot};
use crate::debrid::{DebridProviderResolver, DebridProviderType};
use crate::decision_log::types::LogRelease;
use crate::decision_log::{self, DecisionCollector};
use crate::indexers::IndexerResolver;
use crate::media::media_quality_profile_id;
use crate::repositories::app_settings;
use crate::repositories::hash_index::{self, HashIndexRow};
use crate::repositories::quality_profiles;
use crate::repositories::watch as watch_repo;
use crate::scene_mappings::SceneMappingCache;
use crate::scene_titles::TvNaming;
use crate::services::want::scoring::SearchContext;
use crate::size_target::SizeTarget;
use crate::trash_filters::TrashFilterCache;
use crate::usenet::outputs::Target;
use crate::video_length::Expected;
use crate::watch::Release;
use crate::xem::XemCache;
use nats_jobs::types::{StreamOption, StreamSearchRequest, StreamSearchResponse, StreamSourceType};

/// Default maximum results returned.
const DEFAULT_LIMIT: u32 = 50;

/// How long ranking waits for the account listing search started up front. A listing
/// that runs longer still serves the next search, which finds it cached.
const ACCOUNT_LISTING_WAIT: Duration = Duration::from_secs(2);

/// Context dependencies for stream search.
pub struct StreamSearchContext<'a> {
    pub pool: &'a PgPool,
    pub http_client: &'a reqwest::Client,
    pub indexers: Arc<dyn IndexerResolver>,
    pub debrid_providers: &'a dyn DebridProviderResolver,
    pub xem_cache: &'a XemCache,
    pub scene_mappings: &'a SceneMappingCache,
    pub trash_filters: &'a TrashFilterCache,
    /// Broadcast channel for SSE events (used to emit warm cache ready events).
    pub download_events: &'a tokio::sync::broadcast::Sender<crate::types::DownloadStreamEvent>,
    /// Arc-wrapped debrid providers for spawning background warming tasks.
    pub debrid_providers_arc: std::sync::Arc<dyn DebridProviderResolver>,
}

/// Errors from the stream search pipeline.
#[derive(Debug)]
pub enum StreamSearchError {
    /// No indexer sources configured or all filtered out.
    NoSources(String),
    /// No debrid providers configured or enabled.
    NoDebridProviders,
    /// Database error.
    Database(String),
    /// Indexer search failed across all sources.
    SearchFailed(String),
    /// Debrid provider error.
    DebridError(String),
}

impl std::fmt::Display for StreamSearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoSources(msg) => write!(f, "No indexer sources: {msg}"),
            Self::NoDebridProviders => write!(f, "No debrid providers configured"),
            Self::Database(msg) => write!(f, "Database error: {msg}"),
            Self::SearchFailed(msg) => write!(f, "Search failed: {msg}"),
            Self::DebridError(msg) => write!(f, "Debrid error: {msg}"),
        }
    }
}

impl std::error::Error for StreamSearchError {}

/// Row from debrid_providers table.
struct DebridProviderRow {
    id: Uuid,
    provider_type: String,
    api_key: String,
}

/// Per-phase wall-clock timings for a single `stream_search` call.
/// Populated as the request progresses and dumped in a single log line at the
/// end so we can see where time is spent without scraping multiple entries.
#[derive(Debug, Default)]
pub(super) struct StreamSearchTimings {
    pub lookups_ms: u64,
    pub sites_ms: u64,
    pub sites_ran: bool,
    /// They were asked because nothing else had anything to play.
    pub sites_fell_back: bool,
    pub usenet_status: &'static str,
    pub usenet_ms: u64,
    pub usenet_count: usize,
    dead_hashes_ms: u64,
    dead_hashes_supplementary_count: usize,
    options_build_ms: u64,
    total_ms: u64,
}

impl StreamSearchTimings {
    fn log_summary(&self, option_count: usize, message: &'static str) {
        info!(
            option_count,
            total_ms = self.total_ms,
            lookups_ms = self.lookups_ms,
            sites_ran = self.sites_ran,
            sites_fell_back = self.sites_fell_back,
            sites_ms = self.sites_ms,
            usenet_status = self.usenet_status,
            usenet_ms = self.usenet_ms,
            usenet_count = self.usenet_count,
            dead_hashes_ms = self.dead_hashes_ms,
            dead_hashes_supplementary = self.dead_hashes_supplementary_count,
            options_build_ms = self.options_build_ms,
            message
        );
    }
}

/// Search for streamable content via debrid providers.
///
/// Pipeline: search indexers -> score releases -> filter to torrents with hashes ->
/// check debrid availability (cache then API) -> build ranked StreamOption results.
pub async fn stream_search(
    ctx: &StreamSearchContext<'_>,
    request: &StreamSearchRequest,
) -> Result<StreamSearchResponse, StreamSearchError> {
    let mut request = request.clone();
    if let Some(want) = request.media_want.as_mut() {
        crate::learned_aliases::apply(ctx.pool, want).await;
    }
    let request = &request;
    let limit = request.limit.unwrap_or(DEFAULT_LIMIT);

    // Log incoming request details for debugging
    let (imdb_id, tmdb_id, title, extra) = extract_request_ids(request);
    info!(
        media_type = ?request.media_type,
        %imdb_id,
        %tmdb_id,
        %title,
        %extra,
        limit,
        "Stream search request"
    );

    let errors: Vec<String> = Vec::new();

    // Decision log: create collector if debrid logging is enabled
    let debrid_logging = app_settings::get_debrid_logging_enabled(ctx.pool)
        .await
        .unwrap_or(false);
    let collector = if debrid_logging {
        let c = DecisionCollector::new("debrid_search", None::<Uuid>, None::<Uuid>, false);
        if !title.is_empty() {
            c.record_query(&title);
        }
        if !imdb_id.is_empty() {
            c.record_query(format!("IMDB: {imdb_id}"));
        }
        Some(c)
    } else {
        None
    };

    // 1. Load debrid providers — early return with user-facing error if none configured
    let providers = load_enabled_debrid_providers(ctx.pool).await?;
    if providers.is_empty() {
        return Ok(StreamSearchResponse {
            options: Vec::new(),
            errors: vec![
                "No debrid providers configured. Add providers in Settings \u{2192} Debrid Providers.".to_string(),
            ],
        });
    }

    // 2. Load debrid-eligible indexer sources
    let debrid_sources = watch_repo::list_debrid_sources(ctx.pool)
        .await
        .map_err(|e| StreamSearchError::Database(e.to_string()))?;

    let swarm_provider = providers
        .iter()
        .find(|p| DebridProviderType::parse(&p.provider_type) == Some(DebridProviderType::Torrent));
    if debrid_sources.is_empty() && swarm_provider.is_none() {
        return Ok(StreamSearchResponse {
            options: Vec::new(),
            errors: vec![
                "No indexer is used for streaming. Set Streaming to 'Streaming only' or 'Both' on at least one in Settings \u{2192} Indexers.".to_string(),
            ],
        });
    }

    let capable = |p: &&DebridProviderRow, capability: fn(&DebridProviderType) -> bool| {
        DebridProviderType::parse(&p.provider_type).is_some_and(|t| capability(&t))
    };
    let torrent_provider = providers
        .iter()
        .find(|p| capable(p, DebridProviderType::supports_torrents));
    let usenet_providers: Vec<usenet_listing::UsenetProviderRow> = providers
        .iter()
        .filter(|p| capable(p, DebridProviderType::supports_usenet))
        .map(|p| usenet_listing::UsenetProviderRow {
            id: p.id,
            provider_type: p.provider_type.clone(),
        })
        .collect();
    let default_provider = torrent_provider.unwrap_or(&providers[0]);

    let mut swarm = match swarm_provider {
        Some(provider) => {
            let engine = ctx.debrid_providers.torrent_engine();
            SwarmListing::open(
                ctx.pool,
                ctx.http_client,
                provider.id,
                engine,
                ctx.indexers.clone(),
            )
            .await
        }
        None => None,
    };

    // A resolve has to list the account before adding (RD does not dedup), and the
    // listing takes about a second; starting it now hides it behind the search.
    if let Some(provider) = torrent_provider
        && let Some(provider_type) = DebridProviderType::parse(&provider.provider_type)
    {
        super::account_index::prefetch(
            provider.id,
            ctx.debrid_providers.get(&provider_type),
            ctx.http_client.clone(),
            provider.api_key.clone(),
        );
    }

    let search_start = Instant::now();
    let mut timings = StreamSearchTimings::default();
    let naming = match request.media_want {
        Some(ref mw) => {
            TvNaming::resolve(
                ctx.scene_mappings,
                ctx.xem_cache,
                ctx.http_client,
                ctx.pool,
                mw,
            )
            .await
        }
        None => TvNaming::default(),
    };
    let quality_profile = load_quality_profile(ctx.pool, request).await;
    let trash_filter_set = ctx.trash_filters.get_filters();
    let gather::Gathered {
        scored,
        hints,
        known,
    } = gather::gather(
        &gather::Params {
            ctx,
            request,
            naming: &naming,
            quality_profile: quality_profile.as_ref(),
            trash_filters: trash_filter_set.as_deref(),
            torrents_on_account: torrent_provider.is_some(),
            usenet: !usenet_providers.is_empty(),
            provider_id: default_provider.id,
            // Torrentio annotates each stream with the debrid cache status for the key it is
            // given: the only bulk "is it cached" signal left since RD ended instantAvailability.
            real_debrid_key: providers
                .iter()
                .find(|p| p.provider_type == "real_debrid")
                .map(|p| p.api_key.clone()),
            log: collector.as_ref(),
        },
        &mut swarm,
        &mut timings,
    )
    .await;

    // Record ALL evaluated releases in the decision log for debugging.
    // `scored` now contains both candidates and rejects from a single
    // scoring pass, so we can log each with its actual decision directly.
    if let Some(ref log) = collector {
        for pr in &scored {
            let is_candidate = pr.is_candidate();
            log.record_release(LogRelease {
                provider_call_id: None,
                release_title: pr.release.title.clone(),
                release_guid: Some(pr.release.guid.clone()),
                release_size: Some(pr.release.size),
                protocol: Some(pr.release.protocol.clone()),
                indexer_name: Some(pr.release.indexer.clone()),
                match_score: pr.match_score,
                matched_pattern: pr.matched_pattern.clone(),
                match_mode: Some("any".to_string()),
                quality_score: pr.quality_score,
                quality_score_breakdown: None,
                total_score: Some(pr.total_score),
                parsed_quality: pr
                    .parsed_quality
                    .as_ref()
                    .and_then(|pq| serde_json::to_value(pq).ok()),
                structural_result: None,
                match_explanation: pr.match_explanation.clone(),
                decision: if is_candidate {
                    "candidate".to_string()
                } else {
                    pr.decision.to_string()
                },
                decision_reason: if is_candidate {
                    None
                } else {
                    pr.reject_reasons.first().map(|r| r.to_string())
                },
                episode_key: None,
                is_best: false,
                release_data: None,
            });
        }
    }

    if !scored.iter().any(|pr| pr.is_candidate()) {
        if let Some(c) = collector {
            c.set_outcome("no_results");
            decision_log::spawn_flush(ctx.pool.clone(), c.into_flush_payload());
        }
        timings.total_ms = search_start.elapsed().as_millis() as u64;
        timings.log_summary(0, "Stream search complete (no results)");
        return Ok(StreamSearchResponse {
            options: Vec::new(),
            errors,
        });
    }

    // 5. Build StreamOption results. Torrents go to the first provider that takes them.

    // Fold in what we already know about each hash on this provider: drop the
    // ones RD refuses outright, and rank the rest by how likely playback is to
    // actually start. The primary query was kicked off once the first lookups answered; await
    // it here and issue a supplementary query for hashes added since.
    let dead_hashes_await_start = Instant::now();
    let (initial_inputs, mut known): (
        std::collections::HashSet<String>,
        std::collections::HashMap<String, KnownAvailability>,
    ) = match known {
        Some(known) => (
            known.hashes.into_iter().collect(),
            known.lookup.await.unwrap_or_default(),
        ),
        None => Default::default(),
    };
    let final_hashes: std::collections::HashSet<String> = scored
        .iter()
        .filter(|pr| pr.is_candidate() && pr.release.protocol == "torrent")
        .filter_map(find_info_hash_for_result)
        .map(|h| h.to_lowercase())
        .collect();
    let delta: Vec<String> = final_hashes.difference(&initial_inputs).cloned().collect();
    timings.dead_hashes_supplementary_count = delta.len();
    if !delta.is_empty() {
        known.extend(known_availability(ctx.pool, default_provider.id, &delta).await);
    }
    timings.dead_hashes_ms = dead_hashes_await_start.elapsed().as_millis() as u64;

    // Fold in Torrentio's cache view for hashes we have no first-hand result
    // for. It is an aggregate across its user base rather than a check against
    // this account, so it is a good prior but not authoritative: our own probe
    // outcomes always win, and a Torrentio "not cached" only demotes (to Dead),
    // never blocks — the release may simply be new to their index.
    let mut torrentio_hints = 0usize;
    for (hash, cached) in &hints.cached {
        if *cached {
            super::vouched::remember(default_provider.id, hash);
        }
        if known.contains_key(hash) {
            continue;
        }
        known.insert(
            hash.clone(),
            if *cached {
                KnownAvailability::LikelyAvailable
            } else {
                KnownAvailability::LikelyDead
            },
        );
        torrentio_hints += 1;
    }
    let mut torrentio_omitted_count = 0usize;
    for hash in hints.omitted {
        if let std::collections::hash_map::Entry::Vacant(e) = known.entry(hash) {
            e.insert(KnownAvailability::LikelyRefused);
            torrentio_omitted_count += 1;
        }
    }
    let refuses_name = DebridProviderType::parse(&default_provider.provider_type)
        .and_then(|t| ctx.debrid_providers.get(&t).add_pauses())
        .map(|p| p.refuses_name);
    let mut refused_names = 0usize;
    if let Some(refuses_name) = refuses_name {
        for pr in scored.iter().filter(|pr| pr.is_candidate()) {
            if let Some(hash) = find_info_hash_for_result(pr)
                && refuses_name(&pr.release.title)
                && let std::collections::hash_map::Entry::Vacant(e) =
                    known.entry(hash.to_lowercase())
            {
                e.insert(KnownAvailability::LikelyRefused);
                refused_names += 1;
            }
        }
    }

    // A copy on the account that holds the wanted file plays without an add, so neither a
    // refusal nor a dead probe of that hash matters for it any more. A fake stays one.
    let held = account_held(ctx, default_provider, &scored).await;
    let in_account = held.len();

    if !known.is_empty() {
        let blocked = known
            .values()
            .filter(|v| **v == KnownAvailability::Blocked)
            .count();
        let available = known
            .values()
            .filter(|v| **v == KnownAvailability::Available)
            .count();
        let likely_available = known
            .values()
            .filter(|v| **v == KnownAvailability::LikelyAvailable)
            .count();
        info!(
            known = known.len(),
            in_account,
            blocked,
            available,
            likely_available,
            torrentio_hints,
            torrentio_omitted = torrentio_omitted_count,
            refused_names,
            "Applied known debrid availability to stream results"
        );
    }

    let options_build_start = Instant::now();
    let mut ranked: Vec<RankCandidate> = Vec::new();
    let mut usenet_listings = Vec::new();
    let mut seen_hashes: std::collections::HashSet<String> = std::collections::HashSet::new();

    // Build options from candidates only; rejects are only kept in `scored`
    // for decision-log purposes above. Score order here is what rank_options
    // falls back to, and it decides which duplicate of a hash+file survives.
    let mut candidates: Vec<&crate::watch::ProcessedRelease> =
        scored.iter().filter(|pr| pr.is_candidate()).collect();
    candidates.sort_by(|a, b| {
        b.total_score
            .partial_cmp(&a.total_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    if let Some(swarm) = &mut swarm {
        swarm.read_sources(ctx.pool).await;
    }
    for result in &candidates {
        if result.release.protocol == "torrent" {
            if let Some(swarm) = &mut swarm {
                swarm.offer_on_transmission(result);
            }
            if let Some(hash) = find_info_hash_for_result(result)
                .filter(|_| torrent_provider.is_some() || swarm.is_some())
            {
                let normalized = hash.to_lowercase();

                // Extract file_idx from guid pattern "hashidx_{hash}_f{idx}"
                let file_idx = extract_file_idx_from_guid(&result.release.guid);

                // Deduplicate by hash+file_idx — same torrent can appear
                // multiple times if different files match (different episodes)
                let dedup_key = if let Some(idx) = file_idx {
                    format!("{normalized}_f{idx}")
                } else {
                    normalized.clone()
                };
                if !seen_hashes.insert(dedup_key) {
                    continue;
                }

                let availability = match known.get(&normalized) {
                    Some(KnownAvailability::Fake) => KnownAvailability::Fake,
                    _ if held.contains(&(normalized.clone(), file_idx)) => {
                        KnownAvailability::InAccount
                    }
                    verdict => verdict.copied().unwrap_or(KnownAvailability::Unknown),
                };

                let match_score = result.match_score.unwrap_or(0.0);
                let quality_score = result.quality_score.unwrap_or(0.0);
                let total_score = result.total_score;

                let magnet_url = result
                    .release
                    .magnet_url
                    .clone()
                    .unwrap_or_else(|| format!("magnet:?xt=urn:btih:{normalized}"));

                // Populate files with file_idx for debrid file selection
                let files = if let Some(idx) = file_idx {
                    vec![nats_jobs::types::StreamFile {
                        id: idx,
                        path: result.release.file_name.clone().unwrap_or_default(),
                        size: result.release.size,
                    }]
                } else {
                    Vec::new()
                };

                let id = if let Some(idx) = file_idx {
                    format!("torrent_{normalized}_f{idx}_{}", default_provider.id)
                } else {
                    format!("torrent_{normalized}_{}", default_provider.id)
                };

                let quality = result
                    .parsed_quality
                    .as_ref()
                    .and_then(|pq| serde_json::to_value(pq).ok());

                let binge_group = hints.binge_groups.get(&normalized).cloned();
                let option = StreamOption {
                    id,
                    release_title: result.release.title.clone(),
                    size: result.release.size,
                    indexer: result.release.indexer.clone(),
                    release_key: Some(normalized),
                    nzb_ref: None,
                    magnet_url: Some(magnet_url),
                    quality,
                    total_score,
                    match_score,
                    quality_score,
                    debrid_provider: default_provider.provider_type.clone(),
                    debrid_provider_id: default_provider.id,
                    cached: false,
                    source_type: StreamSourceType::Torrent,
                    files,
                    publish_date: Some(result.release.publish_date.clone()),
                    binge_group,
                    playback: None,
                    reported_bad: false,
                    availability: None,
                    group: None,
                    audio_languages: Vec::new(),
                    seeders: super::swarm_listing::seeders_now(&result.release),
                    copy_of: None,
                };
                if let Some(swarm) = &mut swarm {
                    swarm.offer(&result.release, &option);
                }
                if torrent_provider.is_some() {
                    ranked.push(RankCandidate {
                        option,
                        availability,
                    });
                }
            }
        } else if result.release.protocol == "usenet"
            && let Some(ref download_url) = result.release.download_url
            && !usenet_providers.is_empty()
        {
            let listing = usenet_listing::listing(&result.release, download_url);
            ranked.extend(usenet_listing::options(result, &listing, &usenet_providers));
            usenet_listings.push(listing);
        }
    }
    if let Some(swarm) = swarm {
        let offers = swarm.finish(ctx.pool, &mut ranked).await;
        ranked.extend(offers);
    }
    if !usenet_listings.is_empty() {
        let wanted = request
            .media_want
            .as_ref()
            .map_or(Target::Largest, Target::for_want);
        usenet_listing::remember(
            ctx.pool,
            ctx.debrid_providers,
            &mut ranked,
            &usenet_listings,
            &wanted,
        )
        .await;
    }

    let rank_provider = RankProvider {
        id: default_provider.id,
    };
    let preferences = RankPreferences {
        wanted: request.media_want.as_ref(),
        prefer: request.prefer.as_ref(),
        audio_languages: &request.audio_languages,
        size_target: SizeTarget::for_want(quality_profile.as_ref(), request.media_want.as_ref()),
    };
    let ranked = super::ranking::rank(ctx.pool, &rank_provider, ranked, &preferences).await;
    let mut why: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    let mut options = Vec::with_capacity(ranked.len());
    for r in ranked {
        if collector.is_some() {
            why.insert(r.option.id.clone(), r.why);
        }
        options.push(r.option);
    }
    if options
        .iter()
        .any(|o| o.source_type == StreamSourceType::Usenet)
    {
        match watch_repo::list_indexer_sources(ctx.pool).await {
            Ok(sources) => {
                let priorities = sources
                    .into_iter()
                    .map(|s| (s.id.to_string(), s.priority))
                    .collect();
                super::copies::order_by_indexer(&mut options, &priorities);
            }
            Err(error) => warn!(%error, "Could not read the order of the indexers"),
        }
    }
    usenet_pack_slot::truncate(&mut options, limit as usize, request.media_want.as_ref());
    super::copies::mark(&mut options);
    super::usenet_warm::remember_auto_play(&options);
    timings.options_build_ms = options_build_start.elapsed().as_millis() as u64;

    // Mark results included in final options as best
    if let Some(ref log) = collector {
        for opt in &options {
            log.mark_best_by_title(&opt.release_title);
        }
        let outcome = if options.is_empty() {
            "no_results"
        } else {
            "success"
        };
        log.set_outcome(outcome);
    }

    timings.total_ms = search_start.elapsed().as_millis() as u64;
    timings.log_summary(options.len(), "Stream search complete");

    let search_id = collector.as_ref().map(DecisionCollector::session_id);
    if let Some(c) = collector {
        decision_log::spawn_flush(ctx.pool.clone(), c.into_flush_payload());
    }

    if let Some(id) = search_id {
        let listed = ListedSearch::new(id, request, &options, &mut why);
        let pool = ctx.pool.clone();
        let warm = (!options.is_empty()).then(|| warm_args(ctx, request, &options));
        tokio::spawn(async move {
            if listed.record(&pool).await
                && let Some(args) = warm
            {
                args.run().await;
            }
        });
    } else if !options.is_empty() {
        tokio::spawn(warm_args(ctx, request, &options).run());
    }

    Ok(StreamSearchResponse { options, errors })
}

struct WarmArgs {
    pool: PgPool,
    http_client: reqwest::Client,
    providers: std::sync::Arc<dyn crate::debrid::DebridProviderResolver>,
    events: tokio::sync::broadcast::Sender<crate::types::DownloadStreamEvent>,
    options: Vec<StreamOption>,
    expected: Expected,
}

// Warming gets the full list: it applies its own WARM_TOP_N and the provider's free-slot
// budget, and truncating here would cap it below the client's auto-fallback depth.
fn warm_args(
    ctx: &StreamSearchContext<'_>,
    request: &StreamSearchRequest,
    options: &[StreamOption],
) -> WarmArgs {
    WarmArgs {
        expected: request
            .media_want
            .as_ref()
            .map_or(Expected::Exempt, Expected::for_want),
        pool: ctx.pool.clone(),
        http_client: ctx.http_client.clone(),
        providers: ctx.debrid_providers_arc.clone(),
        events: ctx.download_events.clone(),
        options: options.to_vec(),
    }
}

impl WarmArgs {
    /// Probes the top results on the provider, so a play is near-instant.
    async fn run(self) {
        let swarm = async {
            if let Some(engine) = self.providers.torrent_engine() {
                super::swarm_warm::warm(&self.pool, &self.http_client, engine, &self.options).await;
            }
        };
        let on_account: Vec<StreamOption> = self
            .options
            .iter()
            .filter(|o| !is_swarm(o))
            .cloned()
            .collect();
        let accounts = super::warm_cache::warm_top_results(
            self.pool.clone(),
            self.http_client.clone(),
            self.providers.clone(),
            self.events,
            on_account,
            self.expected,
        );
        tokio::join!(swarm, accounts);
    }
}

/// Search indexers and score results, storing in cache on success.
/// The (hash, file index) pairs of torrent candidates a finished copy on the account serves.
async fn account_held(
    ctx: &StreamSearchContext<'_>,
    provider: &DebridProviderRow,
    scored: &[crate::watch::ProcessedRelease],
) -> std::collections::HashSet<(String, Option<i32>)> {
    let Some(provider_type) = DebridProviderType::parse(&provider.provider_type) else {
        return std::collections::HashSet::new();
    };
    let keys: Vec<(String, Option<i32>, Option<String>)> = scored
        .iter()
        .filter(|pr| pr.is_candidate() && pr.release.protocol == "torrent")
        .filter_map(|pr| {
            let hash = find_info_hash_for_result(pr)?.to_lowercase();
            let file_idx = extract_file_idx_from_guid(&pr.release.guid);
            Some((hash, file_idx, pr.release.file_name.clone()))
        })
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    let wants: Vec<super::account_index::Want> = keys
        .iter()
        .map(|(hash, file_idx, file_name)| super::account_index::Want {
            info_hash: hash.clone(),
            file_name: file_name.clone(),
            provider_file_id: file_idx
                .filter(|_| provider_type == DebridProviderType::RealDebrid)
                .map(|idx| idx + 1),
        })
        .collect();
    super::account_index::serving(
        provider.id,
        ctx.debrid_providers.get(&provider_type),
        ctx.http_client,
        &provider.api_key,
        &wants,
        ACCOUNT_LISTING_WAIT,
    )
    .await
    .into_iter()
    .map(|i| (keys[i].0.clone(), keys[i].1))
    .collect()
}

/// Streams rank everything by total score, so nothing is cut by a minimum
/// match score.
pub(super) fn scoring_config<'a>(
    request: &'a StreamSearchRequest,
    patterns: &'a [String],
    quality_profile: Option<&'a crate::repositories::quality_profiles::QualityProfileRow>,
    trash_filters: Option<&'a crate::trash_filters::TrashFilterSet>,
    naming: &'a TvNaming,
) -> crate::services::want::scoring::ScoringConfig<'a> {
    let mut config = crate::services::want::scoring::ScoringConfig::new(
        &[],
        patterns,
        0.0,
        quality_profile,
        trash_filters,
    )
    .with_match_mode("any")
    .with_search_context(SearchContext::Structured);
    if let Some(ref mw) = request.media_want {
        config = config.with_media_want(mw);
    }
    naming.configure(config)
}

/// Extract the primary title from a MediaWant variant.
pub(super) fn media_want_title(mw: &nats_jobs::MediaWant) -> String {
    match mw {
        nats_jobs::MediaWant::Book { title, .. }
        | nats_jobs::MediaWant::Audiobook { title, .. }
        | nats_jobs::MediaWant::Movie { title, .. }
        | nats_jobs::MediaWant::Game { title, .. } => title.clone(),
        nats_jobs::MediaWant::TvEpisode { show_name, .. }
        | nats_jobs::MediaWant::TvSeason { show_name, .. } => show_name.clone(),
        nats_jobs::MediaWant::Comic { title, .. } => title.clone(),
        nats_jobs::MediaWant::Music { artist, album, .. } => {
            if let Some(alb) = album {
                format!("{artist} {alb}")
            } else {
                artist.clone()
            }
        }
        nats_jobs::MediaWant::Software { name, .. } => name.clone(),
        nats_jobs::MediaWant::SportEvent {
            league_name,
            location,
            session_type,
            ..
        } => {
            let mut parts = vec![league_name.clone()];
            if let Some(loc) = location {
                parts.push(loc.clone());
            }
            if let Some(sess) = session_type {
                parts.push(sess.clone());
            }
            parts.join(" ")
        }
        nats_jobs::MediaWant::SportSeason {
            league_name,
            season,
            ..
        } => {
            format!("{league_name} {season}")
        }
    }
}

/// Extract external IDs from a MediaWant as (source_name, id_value) pairs.
pub(super) fn media_want_external_ids(mw: &nats_jobs::MediaWant) -> Vec<(String, String)> {
    let mut ids = Vec::new();
    match mw {
        nats_jobs::MediaWant::TvEpisode { identifiers, .. }
        | nats_jobs::MediaWant::TvSeason { identifiers, .. } => {
            if let Some(tv_ids) = identifiers {
                if let Some(ref id) = tv_ids.imdb_id {
                    ids.push(("imdb".to_string(), id.clone()));
                }
                if let Some(ref id) = tv_ids.tmdb_id {
                    ids.push(("tmdb".to_string(), id.clone()));
                }
                if let Some(ref id) = tv_ids.tvdb_id {
                    ids.push(("tvdb".to_string(), id.clone()));
                }
            }
        }
        nats_jobs::MediaWant::Movie {
            identifiers: Some(movie_ids),
            ..
        } => {
            if let Some(ref id) = movie_ids.imdb_id {
                ids.push(("imdb".to_string(), id.clone()));
            }
            if let Some(ref id) = movie_ids.tmdb_id {
                ids.push(("tmdb".to_string(), id.clone()));
            }
        }
        _ => {}
    }
    ids
}

/// Build search query from request.
pub(super) fn build_search_query(request: &StreamSearchRequest) -> String {
    if let Some(ref mw) = request.media_want {
        media_want_title(mw)
    } else {
        request.query.clone()
    }
}

/// Build patterns for scoring from request. Stream scoring matches by
/// substring, so every name the show goes by is a pattern.
pub(super) fn build_patterns(request: &StreamSearchRequest, naming: &TvNaming) -> Vec<String> {
    if let Some(ref mw) = request.media_want {
        std::iter::once(media_want_title(mw))
            .chain(naming.show_aliases.iter().cloned())
            .chain(crate::scene_titles::alternate_titles_of(mw).iter().cloned())
            .collect()
    } else if !request.query.is_empty() {
        vec![request.query.clone()]
    } else {
        Vec::new()
    }
}

/// Find the info_hash for a raw Release.
/// Falls back to extracting hash from magnet URL if info_hash field is empty.
fn find_info_hash_for_release(release: &Release) -> Option<String> {
    release
        .info_hash
        .as_deref()
        .and_then(crate::info_hash::valid)
        .or_else(|| {
            release
                .magnet_url
                .as_deref()
                .and_then(crate::info_hash::from_magnet)
        })
}

/// Find the info_hash for a scored result.
fn find_info_hash_for_result(result: &crate::watch::ProcessedRelease) -> Option<String> {
    find_info_hash_for_release(&result.release)
}

/// Collect lowercased unique info_hashes from torrent-protocol releases.
pub(super) fn collect_torrent_hashes(releases: &[Release]) -> Vec<String> {
    releases
        .iter()
        .filter(|r| r.protocol == "torrent")
        .filter_map(find_info_hash_for_release)
        .map(|h| h.to_lowercase())
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect()
}

/// Extract file_idx from a guid like "hashidx_{hash}_f{idx}".
fn extract_file_idx_from_guid(guid: &str) -> Option<i32> {
    let f_pos = guid.rfind("_f")?;
    guid[f_pos + 2..].parse().ok()
}

/// Load quality profile for stream search scoring.
pub(super) async fn load_quality_profile(
    pool: &PgPool,
    request: &StreamSearchRequest,
) -> Option<crate::repositories::quality_profiles::QualityProfileRow> {
    let own = request
        .quality_profile_id
        .or_else(|| media_quality_profile_id(request.media_want.as_ref()?));
    if let Some(id) = own
        && let Ok(Some(profile)) = quality_profiles::get_quality_profile_by_id(pool, id).await
    {
        return Some(profile);
    }
    let kind = match request.media_type.as_deref().unwrap_or("movie") {
        "tv" => "tv",
        _ => "movie",
    };
    quality_profiles::get_default_for_media_kind(pool, kind)
        .await
        .ok()
        .flatten()
}

/// Load enabled debrid providers from the database.
async fn load_enabled_debrid_providers(
    pool: &PgPool,
) -> Result<Vec<DebridProviderRow>, StreamSearchError> {
    let rows = sqlx::query_as!(
        DebridProviderRow,
        r#"SELECT id, provider_type, api_key
           FROM debrid_providers
           WHERE enabled = true
           ORDER BY priority DESC, name"#,
    )
    .fetch_all(pool)
    .await
    .map_err(|e| StreamSearchError::Database(e.to_string()))?;

    Ok(rows)
}

/// Convert hash index rows into Release structs for the scoring pipeline.
/// Also used by backlog search for debrid candidates.
pub fn hash_index_rows_to_releases(rows: Vec<HashIndexRow>) -> Vec<Release> {
    rows.into_iter()
        .map(|row| {
            let mut external_ids = Vec::new();
            if let Some(ref imdb) = row.imdb_id {
                external_ids.push(crate::watch::ExternalId {
                    source: crate::watch::ExternalIdSource::Imdb,
                    id: imdb.clone(),
                });
            }

            let magnet_url = row
                .magnet_url
                .clone()
                .unwrap_or_else(|| format!("magnet:?xt=urn:btih:{}", row.info_hash));

            Release {
                guid: format!("hashidx_{}", row.info_hash),
                title: row.original_title.clone(),
                file_name: None,
                download_url: None,
                magnet_url: Some(magnet_url.clone()),
                info_url: None,
                size: row.size.unwrap_or(0),
                publish_date: String::new(),
                category_ids: Vec::new(),
                indexer: format!("hash_index:{}", row.source),
                protocol: "torrent".to_string(),
                info_hash: Some(row.info_hash.clone()),
                files: None,
                seeders: row.seeders,
                peers: None,
                leechers: None,
                grabs: None,
                indexer_id: None,
                indexer_source_id: None,
                raw_data: index_raw_data(&row.source, &row.info_hash, &magnet_url),
                external_ids,
                media: None,
                votes: None,
            }
        })
        .collect()
}

/// What a grab keeps of a release: a held one is downloaded from this alone, and it tells which
/// client may have it.
pub fn index_raw_data(source: &str, info_hash: &str, magnet_url: &str) -> serde_json::Value {
    serde_json::json!({
        "indexer": format!("hash_index:{source}"),
        "protocol": "torrent",
        "info_hash": info_hash,
        "magnet_url": magnet_url,
    })
}

/// Convert hash index rows with file data into releases.
/// For torrents WITH files: creates one Release per file, using the file's
/// filename as the release title. This lets season packs be scored as individual episodes.
/// For torrents WITHOUT files: creates one Release per torrent (same as hash_index_rows_to_releases).
pub fn hash_index_rows_with_files_to_releases(
    rows: Vec<hash_index::HashIndexRowWithFiles>,
) -> Vec<Release> {
    let mut releases = Vec::new();

    for row in rows {
        let mut external_ids = Vec::new();
        if let Some(ref imdb) = row.imdb_id {
            external_ids.push(crate::watch::ExternalId {
                source: crate::watch::ExternalIdSource::Imdb,
                id: imdb.clone(),
            });
        }

        let magnet_url = row
            .magnet_url
            .clone()
            .unwrap_or_else(|| format!("magnet:?xt=urn:btih:{}", row.info_hash));

        if row.files.is_empty() {
            // No file data. Emit a bare torrent-level release only if the
            // parent can be matched to a specific episode downstream — a
            // single-ep torrent whose file list never got enumerated, or a
            // parent-NULL row (recovered via file-level metadata elsewhere).
            //
            // A pack without file data is dropped: episode-level wants can't
            // pin a file, and the search SQL itself already excludes these
            // from episode-specific results (parent `episodes` must explicitly
            // contain the wanted ep, or a file must prove it). This guard
            // covers the season-only / TvSeason paths that still return
            // packs without enumerated files.
            let is_pack_without_files = row.season.is_some() && row.episodes.is_none();
            if is_pack_without_files {
                continue;
            }
            releases.push(Release {
                guid: format!("hashidx_{}", row.info_hash),
                title: row.original_title.clone(),
                file_name: None,
                download_url: None,
                magnet_url: Some(magnet_url.clone()),
                info_url: None,
                size: row.size.unwrap_or(0),
                publish_date: String::new(),
                category_ids: Vec::new(),
                indexer: format!("hash_index:{}", row.source),
                protocol: "torrent".to_string(),
                info_hash: Some(row.info_hash.clone()),
                files: None,
                seeders: row.seeders,
                peers: None,
                leechers: None,
                grabs: None,
                indexer_id: None,
                indexer_source_id: None,
                raw_data: index_raw_data(&row.source, &row.info_hash, &magnet_url),
                external_ids,
                media: None,
                votes: None,
            });
        } else {
            // File data available — one release per file
            let pack_resolution = crate::quality::parse_quality(&row.original_title).resolution;
            for file in &row.files {
                let file_title = strip_file_extension(&file.filename);
                // If the file title is bare (no show/episode — e.g. "812 - Expert"
                // from a season pack), fall back to the torrent-level original_title
                // which may have been enriched during the original Torrentio search.
                let title = if is_bare_tv_title(&file_title) {
                    row.original_title.clone()
                } else {
                    with_pack_resolution(file_title, pack_resolution.as_deref())
                };
                releases.push(Release {
                    guid: format!("hashidx_{}_f{}", row.info_hash, file.file_idx),
                    title,
                    file_name: Some(file.filename.clone()),
                    download_url: None,
                    magnet_url: Some(magnet_url.clone()),
                    info_url: None,
                    size: file.size.unwrap_or(row.size.unwrap_or(0)),
                    publish_date: String::new(),
                    category_ids: Vec::new(),
                    indexer: format!("hash_index:{}", row.source),
                    protocol: "torrent".to_string(),
                    info_hash: Some(row.info_hash.clone()),
                    files: None,
                    seeders: row.seeders,
                    peers: None,
                    leechers: None,
                    grabs: None,
                    indexer_id: None,
                    indexer_source_id: None,
                    raw_data: index_raw_data(&row.source, &row.info_hash, &magnet_url),
                    external_ids: external_ids.clone(),
                    media: None,
                    votes: None,
                });
            }
        }
    }

    releases
}

fn with_pack_resolution(file_title: String, pack_resolution: Option<&str>) -> String {
    match pack_resolution {
        Some(res)
            if crate::quality::parse_quality(&file_title)
                .resolution
                .is_none() =>
        {
            format!("{file_title} {res}")
        }
        _ => file_title,
    }
}

/// Check if a title is "bare" for TV — no season and no episodes detected.
/// Used to detect hash index file entries like "812 - Expert" that are useless
/// for matching without the parent torrent's context.
fn is_bare_tv_title(title: &str) -> bool {
    let parsed = crate::parsing::parse_release(title, "tv");
    match &parsed.media {
        crate::parsing::ParsedMedia::Tv(tv) => tv.season.is_none() && tv.episodes.is_empty(),
        _ => true,
    }
}

/// Strip common video file extensions from a filename for use as a release title.
pub(super) fn strip_file_extension(filename: &str) -> String {
    let extensions = [
        ".mkv", ".mp4", ".avi", ".wmv", ".m4v", ".ts", ".m2ts", ".flv", ".webm", ".mov",
    ];
    let lower = filename.to_lowercase();
    for ext in &extensions {
        if lower.ends_with(ext) {
            return filename[..filename.len() - ext.len()].to_string();
        }
    }
    filename.to_string()
}

/// Extract identifiers from the request for logging.
/// Returns (imdb_id, tmdb_id, title, extra_info).
fn extract_request_ids(request: &StreamSearchRequest) -> (String, String, String, String) {
    use nats_jobs::types::MediaWant;

    let Some(mw) = &request.media_want else {
        return (
            String::new(),
            String::new(),
            request.query.clone(),
            String::new(),
        );
    };

    match mw {
        MediaWant::Movie {
            title,
            year,
            identifiers,
            ..
        } => {
            let imdb = identifiers
                .as_ref()
                .and_then(|i| i.imdb_id.clone())
                .unwrap_or_default();
            let tmdb = identifiers
                .as_ref()
                .and_then(|i| i.tmdb_id.clone())
                .unwrap_or_default();
            let extra = year.map(|y| format!("year={y}")).unwrap_or_default();
            (imdb, tmdb, title.clone(), extra)
        }
        MediaWant::TvEpisode {
            show_name,
            season,
            episode,
            year,
            identifiers,
            ..
        } => {
            let imdb = identifiers
                .as_ref()
                .and_then(|i| i.imdb_id.clone())
                .unwrap_or_default();
            let tmdb = identifiers
                .as_ref()
                .and_then(|i| i.tmdb_id.clone())
                .unwrap_or_default();
            let extra = format!(
                "S{season}E{episode}{}",
                year.map(|y| format!(" year={y}")).unwrap_or_default()
            );
            (imdb, tmdb, show_name.clone(), extra)
        }
        MediaWant::TvSeason {
            show_name,
            season,
            year,
            identifiers,
            ..
        } => {
            let imdb = identifiers
                .as_ref()
                .and_then(|i| i.imdb_id.clone())
                .unwrap_or_default();
            let tmdb = identifiers
                .as_ref()
                .and_then(|i| i.tmdb_id.clone())
                .unwrap_or_default();
            let extra = format!(
                "S{season}{}",
                year.map(|y| format!(" year={y}")).unwrap_or_default()
            );
            (imdb, tmdb, show_name.clone(), extra)
        }
        MediaWant::Book {
            title,
            author,
            identifiers,
            ..
        }
        | MediaWant::Audiobook {
            title,
            author,
            identifiers,
            ..
        } => {
            let extra = author.as_deref().unwrap_or("").to_string();
            let _ids = identifiers; // BookIdentifiers doesn't have imdb/tmdb
            (String::new(), String::new(), title.clone(), extra)
        }
        _ => (
            String::new(),
            String::new(),
            request.query.clone(),
            format!("{mw:?}"),
        ),
    }
}
