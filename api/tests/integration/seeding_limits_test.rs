//! An indexer's seeding rules, from the grab to the torrent stopping: the ratio is Transmission's
//! to enforce, the seeding time is ours because Transmission can only limit idle time.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use kobload_api::jobs::handlers::SeedingLimitsHandler;
use kobload_api::jobs::worker::JobHandler;
use kobload_api::repositories::{
    clients as clients_repo, downloads as downloads_repo, watch as watch_repo,
};
use kobload_api::services::downloads::{
    DownloadServiceContext, DownloadSubmission, DownloadUrlContext, submit_download,
};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use uuid::Uuid;

use crate::common::TestServer;

const HASH: &str = "aaf840d62ec159122abc0804c18324768b807b80";

#[derive(Default)]
struct Transmission {
    calls: Mutex<Vec<(String, Value)>>,
    seconds_seeding: Mutex<HashMap<String, i64>>,
}

impl Transmission {
    fn calls_to(&self, method: &str) -> Vec<Value> {
        let calls = self.calls.lock().unwrap();
        calls
            .iter()
            .filter(|(m, _)| m == method)
            .map(|(_, args)| args.clone())
            .collect()
    }
}

async fn rpc(State(mock): State<Arc<Transmission>>, Json(body): Json<Value>) -> Json<Value> {
    let method = body["method"].as_str().unwrap().to_string();
    let args = body["arguments"].clone();
    let reply = match method.as_str() {
        "torrent-add" => json!({ "torrent-added": { "hashString": HASH } }),
        "torrent-get" => {
            let seeding = mock.seconds_seeding.lock().unwrap();
            let torrents: Vec<Value> = args["ids"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|id| {
                    let seconds = seeding.get(id.as_str()?)?;
                    Some(json!({ "hashString": id, "secondsSeeding": seconds }))
                })
                .collect();
            json!({ "torrents": torrents })
        }
        _ => json!({}),
    };
    mock.calls.lock().unwrap().push((method, args));
    Json(json!({ "result": "success", "arguments": reply }))
}

struct Fx {
    server: TestServer,
    transmission: Arc<Transmission>,
    client_id: Uuid,
}

impl Fx {
    async fn start() -> Self {
        let transmission = Arc::new(Transmission::default());
        let app = Router::new()
            .route("/transmission/rpc", post(rpc))
            .with_state(transmission.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.ok() });

        let server = TestServer::start().await;
        let client_id = clients_repo::create_client(
            &server.pool,
            clients_repo::DownloadClientInput {
                name: "Transmission".to_string(),
                client_type: "transmission".to_string(),
                protocol: "torrent".to_string(),
                base_url,
                is_default: true,
                enabled: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        Self {
            server,
            transmission,
            client_id,
        }
    }

    async fn indexer(&self, ratio: Option<f64>, minutes: Option<i32>) -> Uuid {
        watch_repo::create_indexer_source(
            &self.server.pool,
            watch_repo::IndexerSourceInput {
                name: "Private".to_string(),
                handler_type: "newznab".to_string(),
                handler_config: json!({ "base_url": "http://localhost:9998" }),
                category_ids: None,
                media_type_ids: vec![],
                enabled: true,
                priority: 0,
                seed_ratio: ratio,
                seed_time_minutes: minutes,
                search_mode: None,
                auto_throttle: None,
                api_limit_daily: None,
                debrid_mode: None,
                download_client_id: None,
                skip_vpn: false,
            },
        )
        .await
        .unwrap()
    }

    async fn grab(&self, indexer: Uuid) -> Uuid {
        let url_context = kobload_api::helpers::download_url_context_for_indexer_source(
            &self.server.pool,
            Some(indexer),
        )
        .await
        .unwrap();
        self.grab_with(indexer, url_context).await
    }

    async fn watch_grab(&self, indexer: Uuid) -> Uuid {
        self.grab_with(indexer, Default::default()).await
    }

    async fn grab_with(&self, indexer: Uuid, url_context: DownloadUrlContext) -> Uuid {
        let state = &self.server.app_state;
        let ctx = DownloadServiceContext {
            pool: &self.server.pool,
            http_client: &state.http_client,
            download_events: &state.download_events,
            download_clients: state.download_clients.as_ref(),
            indexers: state.indexers.as_ref(),
        };
        let submission = DownloadSubmission {
            source: "test".to_string(),
            protocol: "torrent".to_string(),
            name: "Film.2026.1080p.WEB-DL-GRP".to_string(),
            download_url: format!("magnet:?xt=urn:btih:{HASH}"),
            download_client_id: None,
            callback_url: Some(String::new()),
            auth_token: None,
            metadata: json!({}),
            release_payload: None,
            api_key_id: None,
            url_context,
            indexer_source_id: Some(indexer),
            quality_profile_id: None,
            media_kind: None,
            skip_duplicate_url: false,
        };
        submit_download(&ctx, submission).await.unwrap().id
    }

    async fn retried_grab(&self, indexer: Uuid) -> Uuid {
        let id = downloads_repo::create_download(
            &self.server.pool,
            downloads_repo::DownloadInput {
                source: "test".to_string(),
                protocol: "torrent".to_string(),
                name: "Film.2026.1080p.WEB-DL-GRP".to_string(),
                download_url: format!("magnet:?xt=urn:btih:{HASH}"),
                download_client_id: self.client_id,
                callback_url: Some(String::new()),
                metadata: Some(json!({})),
                status: "pending_retry".to_string(),
                release_payload: Some(json!({ "indexer_source_id": indexer })),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        sqlx::query("UPDATE downloads SET submission_last_attempt_at = NULL WHERE id = $1")
            .bind(id)
            .execute(&self.server.pool)
            .await
            .unwrap();
        kobload_api::polling::poll_once(&self.server.app_state).await;
        id
    }

    async fn sweep_at(&self, seconds: i64) {
        self.transmission
            .seconds_seeding
            .lock()
            .unwrap()
            .insert(HASH.to_string(), seconds);
        SeedingLimitsHandler::new(
            self.server.pool.clone(),
            self.server.app_state.http_client.clone(),
            self.server.app_state.download_clients.clone(),
        )
        .execute(
            Uuid::now_v7(),
            json!({}),
            tokio_util::sync::CancellationToken::new(),
        )
        .await
        .unwrap();
    }

    fn stops(&self) -> usize {
        self.transmission.calls_to("torrent-stop").len()
    }
}

#[tokio::test]
async fn transmission_gets_the_ratio_and_never_an_idle_limit() {
    let fx = Fx::start().await;
    let cases = [
        (
            Some(1.5),
            None,
            json!({ "seedRatioMode": 1, "seedRatioLimit": 1.5 }),
        ),
        (None, Some(4320), json!({ "seedRatioMode": 2 })),
        (
            Some(2.0),
            Some(60),
            json!({ "seedRatioMode": 1, "seedRatioLimit": 2.0 }),
        ),
    ];
    for (ratio, minutes, mut expected) in cases {
        expected["seedIdleMode"] = json!(2);
        expected["ids"] = json!([HASH]);
        let indexer = fx.indexer(ratio, minutes).await;
        fx.transmission.calls.lock().unwrap().clear();
        fx.grab(indexer).await;
        assert_eq!(fx.transmission.calls_to("torrent-set"), [expected.clone()]);
        fx.transmission.calls.lock().unwrap().clear();
        fx.watch_grab(indexer).await;
        assert_eq!(
            fx.transmission.calls_to("torrent-set"),
            [expected.clone()],
            "by a watch"
        );
        fx.transmission.calls.lock().unwrap().clear();
        fx.retried_grab(indexer).await;
        assert_eq!(
            fx.transmission.calls_to("torrent-set"),
            [expected],
            "retried"
        );
    }

    let no_rules = fx.indexer(None, None).await;
    fx.transmission.calls.lock().unwrap().clear();
    fx.grab(no_rules).await;
    assert!(fx.transmission.calls_to("torrent-set").is_empty());
    fx.server.cleanup().await;
}

#[tokio::test]
async fn a_torrent_stops_once_it_has_seeded_long_enough() {
    for retried in [false, true] {
        let fx = Fx::start().await;
        let indexer = fx.indexer(None, Some(60)).await;
        if retried {
            fx.retried_grab(indexer).await;
        } else {
            fx.grab(indexer).await;
        }

        fx.sweep_at(3599).await;
        assert_eq!(fx.stops(), 0, "retried: {retried}");
        fx.sweep_at(3600).await;
        assert_eq!(
            fx.transmission.calls_to("torrent-stop"),
            [json!({ "ids": [HASH] })],
            "retried: {retried}"
        );
        fx.sweep_at(7200).await;
        assert_eq!(fx.stops(), 1, "a torrent restarted by hand is left alone");
        fx.server.cleanup().await;
    }
}

#[tokio::test]
async fn a_torrent_grabbed_twice_seeds_for_the_longer_rule() {
    let fx = Fx::start().await;
    fx.grab(fx.indexer(None, Some(60)).await).await;
    fx.grab(fx.indexer(None, Some(120)).await).await;

    fx.sweep_at(3600).await;
    assert_eq!(fx.stops(), 0);
    fx.sweep_at(7200).await;
    assert_eq!(fx.stops(), 1);
    fx.server.cleanup().await;
}
