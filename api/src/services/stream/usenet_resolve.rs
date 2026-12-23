use std::sync::Arc;

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tracing::warn;

use super::attempt_log::{AttemptLog, Origin, Started, Step};
use super::length_check::{self, Served};
use super::outcomes::record_report;
use super::resolve::{StreamResolveContext, expected, lane};
use super::service::StreamSearchError;
use super::usenet_failure;
use super::usenet_flight::{self, ImportJob};
use super::usenet_health::{self, Sampled};
use super::usenet_warm;
use crate::debrid::{DebridProvider, Throttled};
use crate::engine_settings::STREAM_TTL;
use crate::repositories::stream_attempts::Change;
use crate::repositories::usenet_releases::{self, UsenetRelease};
use crate::usenet::UsenetEngine;
use crate::usenet::outputs::{self, Target, Unplayable};
use nats_jobs::NzbRef;
use nats_jobs::types::{StreamOutcomeReport, StreamResolveRequest, StreamResolveResponse};
use usenet_proto::{ImportMode, ImportResponse, OutputInfo, Purpose};

fn failed(message: impl Into<String>) -> StreamSearchError {
    StreamSearchError::DebridError(message.into())
}

fn database(e: impl std::fmt::Display) -> StreamSearchError {
    StreamSearchError::Database(e.to_string())
}

/// Imports the NZB into our engine (the indexer is asked for it only when the engine has no
/// copy), picks the file the caller wants and hands back signed engine URLs.
pub async fn resolve(
    ctx: &StreamResolveContext<'_>,
    provider: Arc<dyn DebridProvider>,
    api_key: &str,
    request: &StreamResolveRequest,
) -> Result<StreamResolveResponse, StreamSearchError> {
    let engine = ctx
        .debrid_providers
        .usenet_engine()
        .ok_or_else(|| failed("The usenet engine is not configured"))?;
    let (nzb_ref, release) = listed(ctx, request).await?;
    let lane = lane(request);
    // A warm import costs an indexer grab only for an NZB never imported; that one is left
    // to the pick a search would auto-play.
    let may_grab = lane.is_user()
        || release.release_key.is_some()
        || usenet_warm::may_warm(request.debrid_provider_id, &nzb_ref);
    let title = request
        .release_title
        .clone()
        .or_else(|| release.release_title.clone())
        .unwrap_or_else(|| nzb_ref.guid.clone());
    let log = AttemptLog::start(
        ctx.pool,
        Started {
            provider_id: request.debrid_provider_id,
            origin: if lane.is_user() {
                Origin::Play
            } else {
                Origin::Warm
            },
            release_key: release.release_key.as_deref().unwrap_or(&nzb_ref.guid),
            file_id: request.file_id,
            release_title: Some(&title),
            file_name: request.file_name.as_deref(),
        },
    )
    .await;

    let handler = Throttled::new(provider, api_key, lane.clone());
    let _session = lane.is_user().then(|| handler.gate().user_session());
    let job = ImportJob {
        pool: ctx.pool.clone(),
        provider_id: request.debrid_provider_id,
        handler: Arc::new(handler),
        nzb_ref: nzb_ref.clone(),
        download_url: release.download_url.clone(),
        name: title,
        known_key: release.release_key.clone(),
        fetch_failure: release.fetch_failure.clone(),
        may_grab,
        mode: if lane.is_user() {
            ImportMode::Stream
        } else {
            ImportMode::Prewarm
        },
    };
    let flight = usenet_flight::import(job, lane.clone()).await;
    if flight.joined {
        log.record(
            Step::Joined,
            "Joined an import already in flight for this NZB",
            Change::default(),
        )
        .await;
    }
    let imported = match flight.imported {
        Ok(imported) => imported,
        Err(failure) => {
            log.record(
                Step::Failed,
                &failure.message,
                Change::failed(&failure.message),
            )
            .await;
            return Err(failed(failure.message));
        }
    };

    let output = match outputs::choose(&imported.outputs, request.file_id, &target(request)) {
        Ok(output) => output,
        Err(unplayable) => {
            let message = unplayable.to_string();
            if unplayable == Unplayable::NoVideo {
                demote_no_video(ctx, request, &imported.release_key, &release).await;
            }
            log.record(Step::Failed, &message, Change::failed(&message))
                .await;
            return Err(failed(message));
        }
    };
    let behind = if lane.is_user() {
        Purpose::Cache
    } else {
        Purpose::Warm
    };
    let response = response(&engine, &imported, output, behind);
    let served = Served {
        release_key: &imported.release_key,
        release_title: request
            .release_title
            .as_deref()
            .or(release.release_title.as_deref()),
        url: &response.stream_url,
        filename: &response.filename,
        filesize: response.filesize,
    };
    if let Some(message) =
        length_check::refusal(ctx.pool, ctx.http_client, expected(request), &served).await
    {
        if outputs::videos(&imported.outputs) == 1 {
            demote_no_video(ctx, request, &imported.release_key, &release).await;
        }
        log.record(Step::Failed, &message, Change::failed(&message))
            .await;
        return Err(failed(message));
    }
    let sampled = Sampled {
        pool: ctx.pool.clone(),
        engine,
        provider_id: request.debrid_provider_id,
        release_key: imported.release_key.clone(),
        output: output.index,
        release_title: request.release_title.clone().or(release.release_title),
    };
    if !lane.is_user()
        && let Some(damage) = usenet_health::quick_check(&sampled).await
    {
        let message = usenet_failure::quick_check_failed(damage.checked, damage.missing);
        log.record(Step::Failed, &message, Change::failed(&message))
            .await;
        return Err(failed(message));
    }
    usenet_health::spawn(sampled);
    log.record(
        Step::Ready,
        format!("Stream ready: {}", response.filename),
        Change {
            status: Some("ready"),
            cached: Some(true),
            progress: Some(1.0),
            release_key: Some(imported.release_key.clone()),
            ..Default::default()
        },
    )
    .await;
    Ok(response)
}

async fn demote_no_video(
    ctx: &StreamResolveContext<'_>,
    request: &StreamResolveRequest,
    release_key: &str,
    release: &UsenetRelease,
) {
    let report = StreamOutcomeReport {
        debrid_provider_id: Some(request.debrid_provider_id),
        release_key: release_key.to_string(),
        file_id: None,
        ok: false,
        reason: Some(usenet_failure::NO_VIDEO.to_string()),
        release_title: request
            .release_title
            .clone()
            .or_else(|| release.release_title.clone()),
        filename: None,
    };
    if let Err(e) = record_report(ctx.pool, &report).await {
        warn!(release_key, error = %e, "Could not demote a release with no video");
    }
}

/// A binge or a re-resolve may know the release only by its key; any listing of it serves.
async fn listed(
    ctx: &StreamResolveContext<'_>,
    request: &StreamResolveRequest,
) -> Result<(NzbRef, UsenetRelease), StreamSearchError> {
    let refs = match (&request.nzb_ref, &request.release_key) {
        (Some(nzb_ref), _) => vec![nzb_ref.clone()],
        (None, Some(key)) => usenet_releases::aliases(ctx.pool, key)
            .await
            .map_err(database)?,
        (None, None) => Vec::new(),
    };
    for nzb_ref in refs {
        if let Some(release) = usenet_releases::get(ctx.pool, &nzb_ref)
            .await
            .map_err(database)?
        {
            return Ok((nzb_ref, release));
        }
    }
    Err(failed("This NZB is not listed any more; search again"))
}

fn target(request: &StreamResolveRequest) -> Target {
    if let Some(episode) = request.episode {
        return Target::for_episode(episode);
    }
    [&request.file_name, &request.release_title]
        .into_iter()
        .flatten()
        .map(|t| Target::from_title(t))
        .find(|t| *t != Target::Largest)
        .unwrap_or(Target::Largest)
}

fn response(
    engine: &UsenetEngine,
    imported: &ImportResponse,
    output: &OutputInfo,
    behind: Purpose,
) -> StreamResolveResponse {
    let expires_at = OffsetDateTime::now_utc() + STREAM_TTL;
    let expiry = expires_at.unix_timestamp();
    let key = &imported.release_key;
    StreamResolveResponse {
        stream_url: engine.stream_url(key, output.index, Purpose::Play, expiry),
        cache_url: Some(engine.stream_url(key, output.index, behind, expiry)),
        filename: outputs::filename(output),
        filesize: i64::try_from(output.size).unwrap_or(i64::MAX),
        mime_type: None,
        expires_at: expires_at.format(&Rfc3339).ok(),
        cached: true,
        torrent_id: None,
        release_key: Some(key.clone()),
        file_id: i32::try_from(output.index).ok(),
    }
}
