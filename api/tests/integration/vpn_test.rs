//! The VPN setting: its key never comes back out, and the traffic switched to it goes through
//! the torrent engine or nowhere.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use kobload_api::debrid::DefaultDebridProviderResolver;
use kobload_api::engine_settings::{EngineSettings, TORRENT};
use kobload_api::indexers::IndexerContext;
use kobload_api::indexers::newznab::fetch_caps_at;
use kobload_api::payload_fetch::PayloadGet;
use kobload_api::redirect_guard::Origin;
use kobload_api::torrents::TorrentEngine;
use kobload_api::vpn::{payload_clients, site_client};
use serde_json::{Value, json};

use crate::common::{TestClient, TestServer, local_only_http_client};

const VPN: &str = "/api/v1/admin/vpn";
const TORRENTS: &str = "/api/v1/admin/torrents/settings";
const ENGINE_CONFIG: &str = "/api/v1/torrent/engine-config";
const CONTROL_KEY: &str = "torrent-control-key-torrent-control-key";
const WIREGUARD: &str = "[Interface]\nPrivateKey = c2VjcmV0LWtleQ==\nAddress = 10.14.0.2/16\n\n[Peer]\nPublicKey = cHVibGlj\nEndpoint = nl-ams.vpn.example:51820\nAllowedIPs = 0.0.0.0/0\n";

/// Notes the hosts it is asked to reach, and reaches none.
async fn engine(State(asked): State<Arc<Mutex<Vec<String>>>>, request: Request) -> Response {
    if let Some(host) = request.uri().host() {
        asked.lock().unwrap().push(host.to_string());
        return StatusCode::BAD_GATEWAY.into_response();
    }
    match request.uri().path() {
        "/v1/status" => axum::Json(json!({
            "vpn": { "configured": true, "connected": true, "endpoint": "nl-ams.vpn.example:51820" },
            "torrents": []
        }))
        .into_response(),
        "/v1/vpn/ip" => axum::Json(json!({ "ip": "203.0.113.7" })).into_response(),
        _ => StatusCode::NO_CONTENT.into_response(),
    }
}

/// The routes belong to the process, so these tests take turns.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn start() -> (TestServer, Arc<Mutex<Vec<String>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new().fallback(engine).with_state(asked.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.ok() });
    let settings = EngineSettings::from_lookup(&TORRENT, |name| {
        Some(match name {
            "TORRENT_CONTROL_KEY" => CONTROL_KEY.to_string(),
            "TORRENT_STREAM_SECRET" => "torrent-stream-secret-torrent-stream-secret".to_string(),
            _ => url.clone(),
        })
    })
    .unwrap()
    .unwrap();
    let engine = TorrentEngine::new(settings, local_only_http_client());
    let server = TestServer::start_with_debrid(Arc::new(
        DefaultDebridProviderResolver::with_torrents(Arc::new(engine)),
    ))
    .await;
    (server, asked)
}

async fn save(server: &TestServer, body: Value) -> Value {
    let resp = server.admin_client().put_json(VPN, &body).await;
    assert_eq!(resp.status, StatusCode::OK, "{}", resp.text());
    resp.json()
}

/// A search site's capabilities and feed, a debrid account test and a fetch of a listed release.
async fn reach_out(server: &TestServer) {
    let admin = server.admin_client();
    let http = &server.app_state.http_client;
    fetch_caps_at(http, "http://site.example", None)
        .await
        .unwrap_err();
    let indexer = IndexerContext::new(&server.pool, http).http_client;
    let _ = indexer.get("http://feed.example").send().await;
    let _ = site_client().get("http://tracker.example").send().await;
    let account = json!({ "provider_type": "real_debrid", "api_key": "k", "name": "RD" });
    admin
        .post_json("/api/v1/admin/debrid/providers/test", &account)
        .await;
    payload_clients()
        .get(PayloadGet {
            url: "http://127.0.0.1:9/x",
            origin: Origin::Operator,
            ..Default::default()
        })
        .await
        .unwrap_err();
}

#[tokio::test]
async fn only_switched_on_traffic_goes_through_the_vpn() {
    let _turn = TURN.lock().await;
    let (server, asked) = start().await;
    // The routes are the process's, so tests running beside this one use them too.
    let ours = [
        "site.example",
        "feed.example",
        "tracker.example",
        "files.example",
        "api.real-debrid.com",
    ];
    let taken = || {
        let mut hosts = std::mem::take(&mut *asked.lock().unwrap());
        hosts.retain(|h| ours.contains(&h.as_str()));
        hosts
    };
    save(
        &server,
        json!({ "wireguard": WIREGUARD, "indexers": false, "debrid": false }),
    )
    .await;
    reach_out(&server).await;
    assert_eq!(taken(), Vec::<String>::new());

    save(&server, json!({ "indexers": true, "debrid": false })).await;
    reach_out(&server).await;
    assert_eq!(taken(), ["site.example", "feed.example", "tracker.example"]);
    let release = PayloadGet {
        url: "http://files.example/1.torrent",
        origin: Origin::Indexer(None),
        ..Default::default()
    };
    let got = payload_clients().get(release).await.unwrap();
    assert_eq!(got.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(taken(), ["files.example"]);

    save(&server, json!({ "indexers": false, "debrid": true })).await;
    reach_out(&server).await;
    let hosts = taken();
    assert!(!hosts.is_empty());
    assert!(
        hosts.iter().all(|h| h == "api.real-debrid.com"),
        "{hosts:?}"
    );

    save(&server, json!({ "indexers": false, "debrid": false })).await;
    reach_out(&server).await;
    assert_eq!(taken(), Vec::<String>::new());
    server.cleanup().await;
}

#[tokio::test]
async fn the_private_key_goes_only_to_the_engine() {
    let _turn = TURN.lock().await;
    let (server, _) = start().await;
    let saved = save(
        &server,
        json!({ "wireguard": WIREGUARD, "listen_port": 51413, "indexers": false, "debrid": false }),
    )
    .await;
    assert_eq!(saved["configured"], true);
    assert_eq!(saved["endpoint"], "nl-ams.vpn.example:51820");
    assert_eq!(saved["status"]["connected"], true);
    let shown = server.admin_client().get(VPN).await.text();
    assert!(
        !shown.contains("PrivateKey") && !shown.contains("c2VjcmV0"),
        "{shown}"
    );

    let client = || TestClient::new(&server.api_url);
    for token in [server.admin_token.as_str(), "guess"] {
        let resp = client().with_auth(token).get(ENGINE_CONFIG).await;
        assert_eq!(resp.status, StatusCode::UNAUTHORIZED);
    }
    let torrents =
        json!({ "keep_days": 3, "seed_ratio": 1.5, "trackers": ["udp://t.example:80/announce"] });
    let resp = server.admin_client().put_json(TORRENTS, &torrents).await;
    assert_eq!(resp.status, StatusCode::OK, "{}", resp.text());
    let config: torrent_proto::EngineConfig = client()
        .with_auth(CONTROL_KEY)
        .get(ENGINE_CONFIG)
        .await
        .json();
    assert_eq!(config.wireguard.as_deref(), Some(WIREGUARD));
    assert_eq!(config.listen_port, Some(51413));
    assert_eq!((config.keep_days, config.seed_ratio), (3, Some(1.5)));
    assert_eq!(config.trackers, ["udp://t.example:80/announce"]);

    let tested: Value = server
        .admin_client()
        .post(&format!("{VPN}/test"))
        .await
        .json();
    assert_eq!(
        (&tested["success"], &tested["ip"]),
        (&json!(true), &json!("203.0.113.7"))
    );

    let cleared = save(
        &server,
        json!({ "wireguard": null, "indexers": false, "debrid": false }),
    )
    .await;
    assert_eq!(cleared["configured"], false);
    server.cleanup().await;
}

#[tokio::test]
async fn refuses_settings_that_could_not_work() {
    let _turn = TURN.lock().await;
    let (server, _) = start().await;
    let admin = server.admin_client();
    for body in [
        json!({ "wireguard": "hello", "indexers": false, "debrid": false }),
        json!({ "indexers": true, "debrid": false }),
    ] {
        let resp = admin.put_json(VPN, &body).await;
        assert_eq!(resp.status, StatusCode::BAD_REQUEST, "{body}");
    }
    for body in [
        json!({ "keep_days": 0 }),
        json!({ "seed_ratio": -1.0 }),
        json!({ "trackers": ["not a tracker"] }),
    ] {
        let resp = admin.put_json(TORRENTS, &body).await;
        assert_eq!(resp.status, StatusCode::BAD_REQUEST, "{body}");
    }
    let without = TestServer::start().await;
    let body = json!({ "wireguard": WIREGUARD, "indexers": true, "debrid": false });
    let resp = without.admin_client().put_json(VPN, &body).await;
    assert_eq!(resp.status, StatusCode::BAD_REQUEST);
    for path in [VPN, TORRENTS] {
        let resp = server.anon_client().get(path).await;
        assert_eq!(resp.status, StatusCode::UNAUTHORIZED);
    }
    without.cleanup().await;
    server.cleanup().await;
}
