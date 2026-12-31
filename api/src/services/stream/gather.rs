//! Asks the stream sources, step by step down the list, and scores what they find.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use futures::StreamExt;
use futures::stream::FuturesUnordered;
use tokio::task::JoinHandle;
use tracing::{info, warn};
use uuid::Uuid;

use super::availability::known_availability;
use super::indexer_search::{self, is_usenet_source};
use super::lookups::{Found, Hints, Lookups, dedup_releases};
use super::ranking::KnownAvailability;
use super::service::{
    StreamSearchContext, StreamSearchTimings, build_patterns, build_search_query,
    collect_torrent_hashes, media_want_external_ids, scoring_config,
};
use super::site_search::{self, Asked};
use super::source_list::{self, Row, Source, Step};
use super::swarm_listing::SwarmListing;
use super::usenet_search::{self, UsenetSearch, Wait};
use crate::decision_log::DecisionCollector;
use crate::decision_log::types::LogProviderCall;
use crate::repositories::quality_profiles::QualityProfileRow;
use crate::repositories::watch as watch_repo;
use crate::scene_titles::TvNaming;
use crate::trash_filters::TrashFilterSet;
use crate::watch::{ProcessedRelease, Release};
use nats_jobs::types::StreamSearchRequest;

/// How long an always-asked Torrentio is waited for.
///
/// Torrentio is our only bulk source of debrid cache markers. Warm lookups
/// return in ~30ms, but a cold one (a title nobody has requested recently) was
/// measured at 400-465ms in debrid mode, so a 500ms budget lost the markers
/// precisely when they mattered most.
const TORRENTIO_GRACE: Duration = Duration::from_millis(1200);
const LOOKUP_WAIT: Duration = Duration::from_secs(3);

pub struct Params<'a> {
    pub ctx: &'a StreamSearchContext<'a>,
    pub request: &'a StreamSearchRequest,
    pub naming: &'a TvNaming,
    pub quality_profile: Option<&'a QualityProfileRow>,
    pub trash_filters: Option<&'a TrashFilterSet>,
    /// An account takes torrents, so any of them may play.
    pub torrents_on_account: bool,
    pub usenet: bool,
    pub provider_id: Uuid,
    pub real_debrid_key: Option<String>,
    pub log: Option<&'a DecisionCollector>,
}

/// The availability of the hashes found first, looked up while the search went on.
pub struct Known {
    pub hashes: Vec<String>,
    pub lookup: JoinHandle<HashMap<String, KnownAvailability>>,
}

#[derive(Default)]
pub struct Gathered {
    /// Candidates and rejects alike.
    pub scored: Vec<ProcessedRelease>,
    pub hints: Hints,
    pub known: Option<Known>,
}

struct Plan {
    steps: Vec<Step>,
    asked: HashSet<Source>,
}

impl Plan {
    async fn load(params: &Params<'_>) -> Self {
        let ctx = params.ctx;
        let rows: Vec<Row> = match source_list::load(ctx.pool, ctx.indexers.as_ref()).await {
            Ok(listed) => listed
                .into_iter()
                .map(|l| Row {
                    on: l.row.on && l.available,
                    ..l.row
                })
                .collect(),
            Err(error) => {
                warn!(%error, "Could not read the list of stream sources");
                Vec::new()
            }
        };
        let is_asked = |row: &Row| row.on && (params.usenet || row.source != Source::Usenet);
        let mut steps = source_list::steps(&rows, is_asked);
        if !params.usenet && rows.iter().any(|r| r.on && r.source == Source::Usenet) {
            add_newznab_sites(ctx, &mut steps).await;
        }
        let asked = steps.iter().flat_map(|s| s.sources.clone()).collect();
        Self { steps, asked }
    }

    fn only_sites(&self) -> bool {
        self.asked.iter().all(|s| matches!(s, Source::Site(_)))
    }
}

/// With nothing here to play usenet, a newznab indexer can still list torrents. It is asked
/// with the last sites, so that one that lists none costs a search only then.
async fn add_newznab_sites(ctx: &StreamSearchContext<'_>, steps: &mut Vec<Step>) {
    let newznab: Vec<Source> = watch_repo::list_streaming_sources(ctx.pool)
        .await
        .inspect_err(|error| warn!(%error, "Could not read indexer sources"))
        .unwrap_or_default()
        .iter()
        .filter(|source| is_usenet_source(source))
        .map(|source| Source::Site(source.id))
        .collect();
    if newznab.is_empty() {
        return;
    }
    let sites = steps.iter_mut().rfind(|step| {
        step.only_if_nothing && step.sources.iter().any(|s| matches!(s, Source::Site(_)))
    });
    match sites {
        Some(step) => step.sources.extend(newznab),
        None => steps.push(Step {
            only_if_nothing: true,
            sources: newznab,
        }),
    }
}

/// What a step has under way besides the lookups.
#[derive(Default)]
struct Running {
    sites: Option<JoinHandle<Vec<Release>>>,
    usenet: Option<(UsenetSearch, Instant)>,
}

struct Gathering<'a> {
    params: &'a Params<'a>,
    patterns: Vec<String>,
    /// What the lookups found, a torrent once.
    looked_up: Vec<Release>,
    scored_guids: HashSet<String>,
    out: Gathered,
}

pub async fn gather(
    params: &Params<'_>,
    swarm: &mut Option<SwarmListing>,
    timings: &mut StreamSearchTimings,
) -> Gathered {
    let ctx = params.ctx;
    let plan = Plan::load(params).await;
    let mut lookups = Lookups::start(
        ctx.http_client,
        ctx.pool,
        params.request,
        params.real_debrid_key.clone(),
        &plan.asked,
        plan.asked.contains(&Source::Index),
    );
    let mut always: Vec<Running> = plan
        .steps
        .iter()
        .map(|step| match step.only_if_nothing {
            true => Running::default(),
            false => params.start(step, &plan),
        })
        .collect();
    let mut gathering = Gathering {
        params,
        patterns: build_patterns(params.request, params.naming),
        looked_up: Vec::new(),
        scored_guids: HashSet::new(),
        out: Gathered::default(),
    };

    for (step, started) in plan.steps.iter().zip(&mut always) {
        if step.only_if_nothing && gathering.has_playable(swarm.as_ref()) {
            continue;
        }
        info!(sources = ?step.sources, only_if_nothing = step.only_if_nothing, "Asking stream sources");
        let running = if step.only_if_nothing {
            params.start(step, &plan)
        } else {
            std::mem::take(started)
        };
        let began = Instant::now();
        gathering
            .collect_lookups(step, &mut lookups, swarm.as_ref())
            .await;
        timings.lookups_ms += began.elapsed().as_millis() as u64;
        if gathering.out.known.is_none() {
            gathering.look_up_known(swarm.as_mut());
        }
        if let Some(sites) = running.sites {
            let began = Instant::now();
            gathering.collect_sites(sites, step).await;
            timings.sites_ran = true;
            timings.sites_ms += began.elapsed().as_millis() as u64;
            // A site's first answer may be what tells that it is private.
            if let Some(swarm) = swarm.as_mut() {
                swarm.read_sources(ctx.pool).await;
            }
        }
        if let Some((search, began)) = running.usenet {
            // With torrents to offer, usenet must not hold the search up; without them it is
            // all there is, so past the deadline it waits only until one indexer has answered.
            let remaining = usenet_search::DEADLINE.saturating_sub(began.elapsed());
            let wait = if timings.sites_fell_back || !gathering.has_playable(swarm.as_ref()) {
                Wait::UntilAnswered(remaining)
            } else {
                Wait::CutAt(remaining)
            };
            gathering.collect_usenet(search, wait, timings).await;
        }
        timings.sites_fell_back |= step.only_if_nothing && step.has_sites();
    }
    gathering.log_unused(&lookups, &plan);
    gathering.out
}

impl Params<'_> {
    fn start(&self, step: &Step, plan: &Plan) -> Running {
        let sites: HashSet<Uuid> = step
            .sources
            .iter()
            .filter_map(|source| match source {
                Source::Site(id) => Some(*id),
                _ => None,
            })
            .collect();
        // Sites that hang must not keep what the others found from the viewer.
        let others_answer =
            plan.asked.contains(&Source::Usenet) || (!step.only_if_nothing && !plan.only_sites());
        Running {
            sites: (!sites.is_empty()).then(|| {
                let asked = Asked {
                    sites,
                    beside_others: others_answer,
                    indexed: plan.asked.contains(&Source::Index),
                };
                site_search::start(self.ctx, self.request, asked)
            }),
            usenet: step
                .sources
                .contains(&Source::Usenet)
                .then(|| (usenet_search::start(self.ctx, self.request), Instant::now())),
        }
    }

    fn log_call(&self, call: Call<'_>) {
        let Some(log) = self.log else { return };
        log.record_provider_call(LogProviderCall {
            id: Uuid::new_v4(),
            indexer_source_id: None,
            source_name: call.source.to_string(),
            handler_type: call.handler.to_string(),
            search_type: call.kind.map(str::to_string),
            query: Some(call.query.to_string()),
            categories: None,
            external_ids: None,
            results_count: call.found as i32,
            results_after_dedup: call.found as i32,
            status: call.status.to_string(),
            error_message: None,
            duration_ms: call.took_ms.map(|ms| ms as i32),
        });
    }
}

struct Call<'a> {
    source: &'a str,
    handler: &'a str,
    kind: Option<&'a str>,
    query: &'a str,
    found: usize,
    status: &'a str,
    took_ms: Option<u64>,
}

impl Gathering<'_> {
    /// A torrent we have no way to play must not keep the next sources from being asked.
    fn has_playable(&self, swarm: Option<&SwarmListing>) -> bool {
        let params = self.params;
        let plays = |release: &Release| match release.protocol.as_str() {
            "torrent" => params.torrents_on_account || swarm.is_none_or(|s| s.plays(release)),
            _ => params.usenet,
        };
        self.out
            .scored
            .iter()
            .any(|pr| pr.is_candidate() && plays(&pr.release))
    }

    async fn collect_lookups(
        &mut self,
        step: &Step,
        lookups: &mut Lookups,
        swarm: Option<&SwarmListing>,
    ) {
        let params = self.params;
        let mut pending: FuturesUnordered<_> = step
            .sources
            .iter()
            .filter_map(|source| {
                let wait = match source {
                    Source::Torrentio if !step.only_if_nothing => TORRENTIO_GRACE,
                    _ => LOOKUP_WAIT,
                };
                lookups.collect(*source, params.ctx.pool, params.request, wait)
            })
            .collect();
        if pending.is_empty() {
            return;
        }
        while let Some(found) = pending.next().await {
            self.take(found, lookups);
            if step.only_if_nothing {
                self.score_new();
                if self.has_playable(swarm) {
                    return;
                }
            }
        }
        self.score_new();
    }

    fn take(&mut self, found: Found, lookups: &Lookups) {
        let (source, handler) = log_name(found.source);
        let query = match found.source {
            Source::Index => index_query(self.params.request),
            other => lookups.query(other).to_string(),
        };
        self.params.log_call(Call {
            source,
            handler,
            kind: None,
            query: &query,
            found: found.releases.len(),
            status: match found.source {
                Source::Index => "success",
                _ if found.releases.is_empty() => "background",
                _ => "used",
            },
            took_ms: None,
        });
        self.looked_up.extend(found.releases);
        self.out.hints.extend(found.hints);
    }

    /// Scores what the lookups added since the last time.
    fn score_new(&mut self) {
        dedup_releases(&mut self.looked_up);
        let new: Vec<Release> = self
            .looked_up
            .iter()
            .filter(|r| !self.scored_guids.contains(&r.guid))
            .cloned()
            .collect();
        if new.is_empty() {
            return;
        }
        let config = scoring_config(
            self.params.request,
            &self.patterns,
            self.params.quality_profile,
            self.params.trash_filters,
            self.params.naming,
        );
        let scored = crate::services::want::scoring::score_batch(&new, &config);
        self.scored_guids
            .extend(scored.iter().map(|pr| pr.release.guid.clone()));
        self.out.scored.extend(scored);
    }

    /// Looks up what is known of the first torrents found while the search goes on, and asks
    /// trackers who shares them.
    fn look_up_known(&mut self, swarm: Option<&mut SwarmListing>) {
        let hashes = collect_torrent_hashes(&self.looked_up);
        if hashes.is_empty() {
            return;
        }
        if let Some(swarm) = swarm {
            swarm.count_seeders(hashes.clone());
        }
        let pool = self.params.ctx.pool.clone();
        let provider_id = self.params.provider_id;
        let wanted = hashes.clone();
        self.out.known = Some(Known {
            hashes,
            lookup: tokio::spawn(
                async move { known_availability(&pool, provider_id, &wanted).await },
            ),
        });
    }

    async fn collect_sites(&mut self, sites: JoinHandle<Vec<Release>>, step: &Step) {
        let releases = sites
            .await
            .inspect_err(|error| warn!(%error, "Live site search failed"))
            .unwrap_or_default();
        let params = self.params;
        let scored = indexer_search::score(
            params.ctx.pool,
            params.request,
            &releases,
            params.naming,
            params.trash_filters,
        )
        .await;
        params.log_call(Call {
            source: "Cardigann",
            handler: "cardigann",
            kind: step.only_if_nothing.then_some("fallback"),
            query: &build_search_query(params.request),
            found: scored.len(),
            status: "success",
            took_ms: None,
        });
        self.out.scored.extend(scored);
    }

    async fn collect_usenet(
        &mut self,
        search: UsenetSearch,
        wait: Wait,
        timings: &mut StreamSearchTimings,
    ) {
        let began = Instant::now();
        let params = self.params;
        let collected = search.collect(wait).await;
        timings.usenet_status = collected.status;
        timings.usenet_ms = began.elapsed().as_millis() as u64;
        timings.usenet_count = collected.releases.len();
        params.log_call(Call {
            source: "Usenet indexers",
            handler: "newznab",
            kind: Some("usenet"),
            query: &build_search_query(params.request),
            found: collected.releases.len(),
            status: collected.status,
            took_ms: Some(timings.usenet_ms),
        });
        let scored = indexer_search::score_usenet(
            params.ctx.pool,
            params.request,
            &collected.releases,
            params.naming,
            params.trash_filters,
        )
        .await;
        self.out.scored.extend(scored);
    }

    /// Lookups that were started, but that nothing had to wait for.
    fn log_unused(&self, lookups: &Lookups, plan: &Plan) {
        for source in &plan.asked {
            if !lookups.is_waiting(*source) {
                continue;
            }
            let (name, handler) = log_name(*source);
            self.params.log_call(Call {
                source: name,
                handler,
                kind: None,
                query: lookups.query(*source),
                found: 0,
                status: "background",
                took_ms: None,
            });
        }
    }
}

/// The index is searched by IMDb id where there is one, and by title otherwise.
fn index_query(request: &StreamSearchRequest) -> String {
    request
        .media_want
        .as_ref()
        .map(media_want_external_ids)
        .unwrap_or_default()
        .into_iter()
        .find(|(source, _)| source == "imdb")
        .map_or_else(|| build_search_query(request), |(_, id)| id)
}

fn log_name(source: Source) -> (&'static str, &'static str) {
    match source {
        Source::Index => ("Hash Index", "hash_index"),
        Source::Torrentio => ("Torrentio", "external_api"),
        Source::Zilean => ("StremThru (Zilean)", "external_api"),
        Source::Eztv => ("EZTV", "external_api"),
        Source::Usenet => ("Usenet indexers", "newznab"),
        Source::Site(_) => ("Cardigann", "cardigann"),
    }
}
