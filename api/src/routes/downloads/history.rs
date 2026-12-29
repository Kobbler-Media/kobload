//! Downloads as the web UI shows them: rows with parsed titles, speed and links between
//! related downloads, the download page's extra numbers, and the story.

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use serde::Serialize;
use sqlx::PgPool;
use time::OffsetDateTime;
use tracing::warn;
use uuid::Uuid;

use crate::auth::require_auth;
use crate::repositories::Result;
use crate::repositories::downloads::{self as downloads_repo, history};
use crate::services::story::{
    self,
    types::Kind,
    view::{self, Extras, ProviderShare, Row},
};
use crate::state::AppState;
use crate::types::DownloadListItem;

const ACTIVE: [&str; 4] = ["submitting", "queued", "downloading", "pending_retry"];
const ALL_KINDS: [Kind; 8] = [
    Kind::Movie,
    Kind::Tv,
    Kind::Sport,
    Kind::Book,
    Kind::Audiobook,
    Kind::Music,
    Kind::Game,
    Kind::Software,
];

pub fn apply_filters(
    options: &mut downloads_repo::DownloadListOptions,
    view: Option<&str>,
    kind: Option<&str>,
) -> std::result::Result<(), String> {
    match view.map(str::trim).filter(|v| !v.is_empty()) {
        None | Some("all") => {}
        Some("now") => options.status = Some(ACTIVE.map(String::from).to_vec()),
        Some("finished") => options.status = Some(vec!["completed".to_string()]),
        Some("problems") => options.problems = true,
        Some(other) => {
            return Err(format!(
                "unknown view {other:?}: use now, finished or problems"
            ));
        }
    }
    let Some(kinds) = kind.filter(|k| !k.trim().is_empty()) else {
        return Ok(());
    };
    let mut stored = Vec::new();
    for name in kinds.split(',').map(str::trim).filter(|k| !k.is_empty()) {
        let kind = Kind::parse(name).ok_or_else(|| format!("unknown kind {name:?}"))?;
        if kind == Kind::Other {
            options.other_kinds = true;
        }
        stored.extend(kind.media_kinds().iter().map(|k| (*k).to_string()));
    }
    options.media_kinds = Some(stored);
    options.known_kinds = ALL_KINDS
        .iter()
        .flat_map(|k| k.media_kinds().iter().map(|s| (*s).to_string()))
        .collect();
    Ok(())
}

/// Older copies of a repeated download fold into the newest one's row.
pub async fn list(
    pool: &PgPool,
    options: downloads_repo::DownloadListOptions,
) -> Result<(Vec<Row>, Option<String>)> {
    let page = downloads_repo::fetch_download_list(pool, options).await?;
    let rows = view::rows(pool, page.items, OffsetDateTime::now_utc()).await?;
    let rows = rows
        .into_iter()
        .filter(|r| {
            r.extras
                .related
                .as_ref()
                .is_none_or(|rel| rel.repeat_of.is_none())
        })
        .collect();
    Ok((rows, page.next_cursor))
}

/// Everything the row has, plus what only the download page shows.
#[derive(Debug, Serialize)]
pub struct DetailView {
    #[serde(flatten)]
    pub item: DownloadListItem,
    pub source: String,
    pub download_url: String,
    pub callback_url: String,
    #[serde(flatten)]
    pub extras: Extras,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub providers: Option<Vec<ProviderShare>>,
}

pub async fn detail(pool: &PgPool, id: Uuid) -> Result<Option<DetailView>> {
    let Some(detail) = downloads_repo::get_download_detail(pool, id).await? else {
        return Ok(None);
    };
    let Some(item) = downloads_repo::fetch_download_by_id(pool, id).await? else {
        return Ok(None);
    };
    let loaded = view::load(pool, &[id]).await?;
    let (Some(facts), Some(mut extras)) = (
        loaded.facts(id),
        loaded.extras(id, OffsetDateTime::now_utc()),
    ) else {
        return Ok(None);
    };
    let samples = history::samples(pool, id).await?;
    if let Some(speed) = extras.speed.as_mut() {
        speed.samples = Some(view::sample_points(&samples));
    }
    let providers = view::provider_shares(pool, facts).await?;
    Ok(Some(DetailView {
        item,
        source: detail.source,
        download_url: detail.download_url,
        callback_url: detail.callback_url,
        extras,
        providers,
    }))
}

pub async fn get_download_story(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match story::story(&state.pool, id).await {
        Ok(Some(story)) => Json(story).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, "not found").into_response(),
        Err(err) => {
            warn!(error = %err, "Failed to build a download story");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
    }
}
