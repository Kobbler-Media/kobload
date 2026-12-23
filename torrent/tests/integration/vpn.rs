use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use kobload_torrent::Engine;
use torrent_proto::{AddRequest, EngineConfig, EngineStatus};

use crate::seeder::{PIECE, Seeder, bytes};
use crate::support::{Service, options};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_leaves_without_a_vpn() {
    let seeder = Seeder::new(vec![("a.mkv", bytes(PIECE, 1))]).await;
    for wireguard in [None, Some("[Interface]".to_owned())] {
        let dir = Arc::new(tempfile::tempdir().unwrap());
        let config = EngineConfig {
            wireguard,
            ..EngineConfig::default()
        };
        let engine = Engine::start(options(&dir), config).await.unwrap();
        let service = Service::around(engine, dir);
        let (status, body) = service
            .add(&AddRequest {
                info_hash: seeder.info_hash.clone(),
                magnet: Some(seeder.magnet()),
                ..AddRequest::default()
            })
            .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(String::from_utf8_lossy(&body).contains("vpn_down"));

        // Nor for a torrent that needs no metadata.
        let added = service
            .add(&AddRequest {
                info_hash: seeder.info_hash.clone(),
                torrent_base64: Some(base64::Engine::encode(
                    &base64::engine::general_purpose::STANDARD,
                    &seeder.torrent,
                )),
                category: Some("movies".to_owned()),
                ..AddRequest::default()
            })
            .await;
        assert_eq!(added.0, StatusCode::OK);
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert_eq!(*seeder.connections.lock().unwrap(), 0);

        let health = Request::builder()
            .uri("/healthz")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            service.call(health).await.0,
            StatusCode::SERVICE_UNAVAILABLE
        );
        let (_, body) = service.control("GET", "/v1/status", "").await;
        let status: EngineStatus = serde_json::from_slice(&body).unwrap();
        assert!(!status.vpn.connected);
        assert!(status.vpn.reason.is_some());
    }
}
