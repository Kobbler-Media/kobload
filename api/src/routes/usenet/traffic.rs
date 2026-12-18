//! The usenet engine page's history: downloads and streams over a range, the engine's totals
//! since it started, and each account's bytes.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};
use usenet_proto::ProviderTraffic;

use crate::auth::require_auth;
use crate::repositories::engine_traffic::{self, AccountBytes, Purpose};
use crate::repositories::usenet_servers;
use crate::services::story::overview::Range;
use crate::services::story::speed_chart::{self, SpeedSeries};
use crate::state::AppState;

const ACCOUNT_DAYS: i64 = 30;

#[derive(Debug, Deserialize)]
pub struct TrafficQuery {
    #[serde(default)]
    range: Range,
}

#[derive(Debug, Default, Clone, Copy, Serialize)]
struct Totals {
    download_bytes: i64,
    stream_bytes: i64,
    background_bytes: i64,
}

impl Totals {
    fn add(&mut self, kind: &str, bytes: i64) {
        match kind {
            "download" => self.download_bytes += bytes,
            "stream" => self.stream_bytes += bytes,
            _ => self.background_bytes += bytes,
        }
    }

    fn of(t: &ProviderTraffic) -> Self {
        let n = |b: u64| i64::try_from(b).unwrap_or(i64::MAX);
        Self {
            download_bytes: n(t.download_bytes),
            stream_bytes: n(t.stream_bytes),
            background_bytes: n(t.background_bytes),
        }
    }
}

#[derive(Serialize)]
struct EngineTotals {
    #[serde(with = "time::serde::rfc3339")]
    started_at: OffsetDateTime,
    #[serde(flatten)]
    totals: Totals,
}

#[derive(Default, Serialize)]
struct Account {
    server_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    host: Option<String>,
    today: Totals,
    last_30_days: Totals,
    /// What the engine counts against the account's allowance; kept across its restarts.
    #[serde(skip_serializing_if = "Option::is_none")]
    quota_used_bytes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    since_start: Option<Totals>,
}

#[derive(Serialize)]
struct Traffic {
    range: Range,
    downloads: SpeedSeries,
    streams: SpeedSeries,
    engine: Option<EngineTotals>,
    accounts: Vec<Account>,
}

fn fold(
    rows: Vec<AccountBytes>,
    accounts: &mut BTreeMap<String, Account>,
    pick: fn(&mut Account) -> &mut Totals,
) {
    for row in rows {
        let account = accounts
            .entry(row.server_id.clone())
            .or_insert_with(|| Account {
                server_id: row.server_id.clone(),
                ..Account::default()
            });
        pick(account).add(&row.kind, row.bytes);
    }
}

async fn build(state: &AppState, range: Range) -> crate::repositories::Result<Traffic> {
    let now = OffsetDateTime::now_utc();
    let since = speed_chart::range_start(range, now);
    let downloads = engine_traffic::minutes_since(&state.pool, Purpose::Download, since).await?;
    let streams = engine_traffic::minutes_since(&state.pool, Purpose::Stream, since).await?;

    let mut accounts: BTreeMap<String, Account> = BTreeMap::new();
    let today = now.date();
    fold(
        engine_traffic::account_bytes_since(&state.pool, today - Duration::days(ACCOUNT_DAYS - 1))
            .await?,
        &mut accounts,
        |a| &mut a.last_30_days,
    );
    fold(
        engine_traffic::account_bytes_since(&state.pool, today).await?,
        &mut accounts,
        |a| &mut a.today,
    );

    let live = match state.debrid_providers.usenet_engine() {
        Some(engine) => engine.status().await.ok(),
        None => None,
    };
    let engine = live.as_ref().map(|status| {
        let mut totals = Totals::default();
        for t in &status.traffic {
            let account = accounts
                .entry(t.server_id.clone())
                .or_insert_with(|| Account {
                    server_id: t.server_id.clone(),
                    ..Account::default()
                });
            account.host = Some(t.host.clone());
            account.since_start = Some(Totals::of(t));
            account.quota_used_bytes = i64::try_from(t.quota_used_bytes).ok();
            let of = Totals::of(t);
            totals.download_bytes += of.download_bytes;
            totals.stream_bytes += of.stream_bytes;
            totals.background_bytes += of.background_bytes;
        }
        EngineTotals {
            started_at: OffsetDateTime::from_unix_timestamp(status.started_at).unwrap_or(now),
            totals,
        }
    });

    for server in usenet_servers::list(&state.pool).await? {
        if let Some(account) = accounts.get_mut(&server.id.to_string()) {
            account.name = Some(server.name);
            account.host.get_or_insert(server.host);
        }
    }

    Ok(Traffic {
        range,
        downloads: speed_chart::series(&downloads, since, now),
        streams: speed_chart::series(&streams, since, now),
        engine,
        accounts: accounts.into_values().collect(),
    })
}

pub async fn traffic(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<TrafficQuery>,
) -> Response {
    if let Err(code) = require_auth(&state, &headers).await {
        return code.into_response();
    }
    match build(&state, query.range).await {
        Ok(traffic) => Json(traffic).into_response(),
        Err(error) => {
            tracing::warn!(%error, "Failed to build the usenet traffic history");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
    }
}
