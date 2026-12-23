use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use torrent_proto::VpnStatus;

use crate::auth::require_auth;
use crate::repositories::RepositoryError;
use crate::routes::patch::present;
use crate::state::AppState;
use crate::vpn::{self, VpnSettings};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/admin/vpn", get(show).put(update))
        .route("/api/v1/admin/vpn/test", post(test))
}

#[derive(Serialize)]
struct VpnView {
    configured: bool,
    endpoint: Option<String>,
    listen_port: Option<u16>,
    indexers: bool,
    debrid: bool,
    #[serde(flatten)]
    engine: EngineView,
}

#[derive(Serialize)]
#[serde(tag = "engine", rename_all = "snake_case")]
enum EngineView {
    NotConfigured,
    Unavailable,
    Available { status: VpnStatus },
}

#[derive(Deserialize)]
struct VpnUpdate {
    /// Absent keeps the saved file, null removes it.
    #[serde(default, deserialize_with = "present")]
    wireguard: Option<Option<String>>,
    listen_port: Option<u16>,
    indexers: bool,
    debrid: bool,
}

fn failed(error: &RepositoryError) -> Response {
    tracing::warn!(%error, "VPN settings failed");
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

async fn view(state: &AppState, settings: &VpnSettings) -> VpnView {
    let engine = match state.debrid_providers.torrent_engine() {
        None => EngineView::NotConfigured,
        Some(engine) => match engine.status().await {
            Ok(status) => EngineView::Available { status: status.vpn },
            Err(error) => {
                tracing::debug!(%error, "torrent engine status unavailable");
                EngineView::Unavailable
            }
        },
    };
    VpnView {
        configured: settings.wireguard.is_some(),
        endpoint: settings.endpoint().map(str::to_string),
        listen_port: settings.listen_port,
        indexers: settings.indexers,
        debrid: settings.debrid,
        engine,
    }
}

async fn show(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(code) = require_auth(&state, &headers).await {
        return code.into_response();
    }
    match VpnSettings::load(&state.pool).await {
        Ok(settings) => Json(view(&state, &settings).await).into_response(),
        Err(e) => failed(&e),
    }
}

async fn update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<VpnUpdate>,
) -> Response {
    if let Err(code) = require_auth(&state, &headers).await {
        return code.into_response();
    }
    let saved = match VpnSettings::load(&state.pool).await {
        Ok(settings) => settings,
        Err(e) => return failed(&e),
    };
    let settings = VpnSettings {
        wireguard: match body.wireguard {
            None => saved.wireguard,
            Some(file) => file.filter(|f| !f.trim().is_empty()),
        },
        listen_port: body.listen_port.filter(|p| *p != 0),
        indexers: body.indexers,
        debrid: body.debrid,
    };
    let engine = state.debrid_providers.torrent_engine();
    let refusal = settings.refusal().or_else(|| {
        (engine.is_none() && (settings.indexers || settings.debrid))
            .then_some("The torrent engine carries VPN traffic, and it isn't set up")
    });
    if let Some(refusal) = refusal {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": refusal })),
        )
            .into_response();
    }
    if let Err(e) = settings.save(&state.pool).await {
        return failed(&e);
    }
    vpn::apply(&settings, state.debrid_providers.as_ref());
    if let Some(engine) = engine {
        engine.refresh_config().await;
    }
    Json(view(&state, &settings).await).into_response()
}

async fn test(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(code) = require_auth(&state, &headers).await {
        return code.into_response();
    }
    let Some(engine) = state.debrid_providers.torrent_engine() else {
        return Json(serde_json::json!({
            "success": false,
            "message": "The torrent engine carries VPN traffic, and it isn't set up",
        }))
        .into_response();
    };
    Json(match engine.public_ip().await {
        Ok(ip) => serde_json::json!({
            "success": true,
            "message": format!("Connected. Others see this traffic come from {ip}"),
            "ip": ip,
        }),
        Err(e) => serde_json::json!({ "success": false, "message": e.to_string() }),
    })
    .into_response()
}
