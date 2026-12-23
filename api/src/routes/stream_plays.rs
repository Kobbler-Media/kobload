//! The Streaming page: every play, repeat plays of a title folded, with its story.

use std::convert::Infallible;
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use tokio_stream::{StreamExt, wrappers::BroadcastStream};
use uuid::Uuid;

use crate::auth::{require_auth, require_auth_with_token};
use crate::repositories::stream_play_speeds;
use crate::repositories::stream_plays::{self as repo, ListFilter, PlayStep, StreamPlay};
use crate::services::stream::play_speed::Served;
use crate::services::stream::plays::{self, PlayEvent};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/streams", get(list))
        .route("/api/v1/streams/stream", get(stream))
        .route("/api/v1/streams/{id}", get(detail))
}

#[derive(Serialize)]
struct Pill {
    label: String,
    tone: &'static str,
}

#[derive(Serialize)]
struct Item {
    id: Uuid,
    title: String,
    kind: String,
    source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quality: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    started_in_ms: Option<i64>,
    plays: i32,
    #[serde(with = "rfc3339_list")]
    played_at: Vec<OffsetDateTime>,
    outcome: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    options_ranked: Option<i32>,
    options_tried: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    search_id: Option<Uuid>,
    pill: Pill,
    #[serde(skip_serializing_if = "Option::is_none")]
    speed: Option<Served>,
}

mod rfc3339_list {
    use serde::Serializer;
    use serde::ser::SerializeSeq;
    use time::OffsetDateTime;
    use time::format_description::well_known::Rfc3339;

    pub fn serialize<S: Serializer>(at: &[OffsetDateTime], s: S) -> Result<S::Ok, S::Error> {
        let mut seq = s.serialize_seq(Some(at.len()))?;
        for t in at {
            seq.serialize_element(&t.format(&Rfc3339).map_err(serde::ser::Error::custom)?)?;
        }
        seq.end()
    }
}

fn pill(outcome: &str, plays: i32) -> Pill {
    match outcome {
        "playing" => Pill {
            label: "Playing".to_string(),
            tone: "live",
        },
        "failed" => Pill {
            label: "Couldn't play".to_string(),
            tone: "err",
        },
        _ if plays > 1 => Pill {
            label: format!("Played {plays} times"),
            tone: "ok",
        },
        _ => Pill {
            label: "Played".to_string(),
            tone: "ok",
        },
    }
}

fn item(play: StreamPlay, speed: Option<Served>) -> Item {
    let outcome = plays::outcome(&play);
    Item {
        speed,
        pill: pill(outcome, play.plays),
        id: play.id,
        title: play.title,
        kind: play.kind,
        source: play.source,
        provider: play.provider,
        quality: play.quality,
        started_in_ms: play.started_in_ms,
        plays: play.plays,
        played_at: play.played_at,
        outcome,
        reason: play.reason.filter(|_| outcome == "failed"),
        options_ranked: play.options_ranked,
        options_tried: play.options_tried,
        search_id: play.search_id,
    }
}

type ApiError = (StatusCode, String);

fn internal(e: impl ToString) -> ApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

async fn authorize(state: &AppState, headers: &HeaderMap) -> Result<(), ApiError> {
    require_auth(state, headers)
        .await
        .map_err(|_| (StatusCode::UNAUTHORIZED, "Unauthorized".to_string()))
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    before: Option<String>,
    outcome: Option<String>,
    source: Option<String>,
    limit: Option<i64>,
}

#[derive(Serialize)]
struct Page {
    items: Vec<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

fn cursor(play: &StreamPlay) -> String {
    format!("{}_{}", play.updated_at.unix_timestamp_nanos(), play.id)
}

fn parse_cursor(cursor: &str) -> Option<(OffsetDateTime, Uuid)> {
    let (nanos, id) = cursor.split_once('_')?;
    let at = OffsetDateTime::from_unix_timestamp_nanos(nanos.parse().ok()?).ok()?;
    Some((at, id.parse().ok()?))
}

async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Page>, ApiError> {
    authorize(&state, &headers).await?;
    let before = match query.before.as_deref().filter(|b| !b.is_empty()) {
        Some(b) => Some(
            parse_cursor(b).ok_or((StatusCode::BAD_REQUEST, "bad before cursor".to_string()))?,
        ),
        None => None,
    };
    let outcome = query.outcome.as_deref().filter(|o| !o.is_empty());
    if outcome.is_some_and(|o| !matches!(o, "played" | "failed" | "playing")) {
        return Err((
            StatusCode::BAD_REQUEST,
            "outcome is played, failed or playing".into(),
        ));
    }
    let source = query.source.as_deref().filter(|s| !s.is_empty());
    if source.is_some_and(|s| !matches!(s, "debrid" | "usenet" | "torrent")) {
        return Err((
            StatusCode::BAD_REQUEST,
            "source is debrid, usenet or torrent".into(),
        ));
    }
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let rows = repo::list(
        &state.pool,
        &ListFilter {
            before,
            outcome,
            source,
            limit,
        },
    )
    .await
    .map_err(internal)?;
    let next = (rows.len() as i64 == limit)
        .then(|| rows.last().map(cursor))
        .flatten();
    let ids: Vec<Uuid> = rows.iter().map(|p| p.id).collect();
    let speeds = stream_play_speeds::get_many(&state.pool, &ids)
        .await
        .map_err(internal)?;
    Ok(Json(Page {
        items: rows
            .into_iter()
            .map(|p| {
                let speed = speeds.get(&p.id).map(Served::from);
                item(p, speed)
            })
            .collect(),
        next,
    }))
}

#[derive(Serialize)]
struct Link {
    label: &'static str,
    href: String,
}

#[derive(Serialize)]
struct Step {
    kind: String,
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
    tone: String,
    title: String,
    body: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    links: Vec<Link>,
    event_ids: Vec<Uuid>,
}

#[derive(Serialize)]
struct Detail {
    #[serde(flatten)]
    item: Item,
    steps: Vec<Step>,
}

fn step(s: PlayStep, search_id: Option<Uuid>) -> Step {
    let links = match search_id {
        Some(id) if s.kind == "asked" => vec![Link {
            label: "How the options were ranked",
            href: format!("/troubleshoot/searches/{id}"),
        }],
        _ => Vec::new(),
    };
    Step {
        kind: s.kind,
        at: s.at,
        tone: s.tone,
        title: s.title,
        body: s.body,
        links,
        event_ids: vec![s.id],
    }
}

async fn detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Detail>, ApiError> {
    authorize(&state, &headers).await?;
    let play = repo::get(&state.pool, id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "stream not found".to_string()))?;
    let steps = repo::steps(&state.pool, id).await.map_err(internal)?;
    let speed = served(&state.pool, id).await.map_err(internal)?;
    let search_id = play.search_id;
    Ok(Json(Detail {
        item: item(play, speed),
        steps: steps.into_iter().map(|s| step(s, search_id)).collect(),
    }))
}

async fn served(pool: &sqlx::PgPool, id: Uuid) -> crate::repositories::Result<Option<Served>> {
    Ok(stream_play_speeds::get_many(pool, &[id])
        .await?
        .get(&id)
        .map(Served::from))
}

#[derive(Debug, Deserialize)]
struct StreamQuery {
    token: Option<String>,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Message {
    Created { item: Item },
    Updated { item: Item },
}

async fn stream(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<StreamQuery>,
) -> Response {
    if require_auth_with_token(&state, &headers, query.token.as_deref())
        .await
        .is_err()
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let pool = state.pool.clone();
    let events = BroadcastStream::new(plays::subscribe())
        .filter_map(Result::ok)
        .then(move |event| {
            let pool = pool.clone();
            async move {
                let (id, created) = match event {
                    PlayEvent::Created { id } => (id, true),
                    PlayEvent::Updated { id } => (id, false),
                };
                let speed = served(&pool, id).await.ok()?;
                let item = item(repo::get(&pool, id).await.ok()??, speed);
                let message = if created {
                    Message::Created { item }
                } else {
                    Message::Updated { item }
                };
                Event::default().json_data(&message).ok()
            }
        })
        .filter_map(|event| event.map(Ok::<_, Infallible>));
    Sse::new(events)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response()
}
