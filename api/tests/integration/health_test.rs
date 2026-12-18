//! The Troubleshoot health check covers every subsystem, and each fix it offers works.

use std::time::Duration;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::common::TestServer;
use crate::common::debrid_mock::MockDebrid;
use kobload_api::debrid::DebridAccountStatus;
use kobload_api::repositories::downloads as downloads_repo;

pub async fn stuck_delivery(server: &TestServer) -> Uuid {
    let client_id: Uuid = sqlx::query_scalar(
        "INSERT INTO download_clients (id, name, client_type, protocol, base_url, enabled)
         VALUES (gen_random_uuid(), 'Off', 'sabnzbd', 'usenet', 'http://127.0.0.1:9', false) RETURNING id",
    )
    .fetch_one(&server.pool)
    .await
    .unwrap();
    let id = downloads_repo::create_download(
        &server.pool,
        downloads_repo::DownloadInput {
            source: "test".into(),
            protocol: "usenet".into(),
            name: "Show.S01E01.1080p.WEB-DL-GRP".into(),
            download_url: "http://example.com/x.nzb".into(),
            download_client_id: client_id,
            callback_url: Some("http://kobbler.test/callback".into()),
            status: "completed".into(),
            metadata: Some(serde_json::json!({})),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    sqlx::query("UPDATE downloads SET callback_attempts = 10, callback_last_attempt_at = NOW() WHERE id = $1")
        .bind(id)
        .execute(&server.pool)
        .await
        .unwrap();
    id
}

async fn report(server: &TestServer) -> Vec<Value> {
    let resp = server.admin_client().get("/api/v1/health").await;
    resp.assert_ok();
    let body: Value = resp.json();
    assert!(body["checked_at"].is_string(), "{body}");
    body["checks"].as_array().unwrap().clone()
}

fn find<'a>(checks: &'a [Value], title: &str) -> &'a Value {
    checks
        .iter()
        .find(|c| c["title"] == title)
        .unwrap_or_else(|| panic!("no check titled {title}: {checks:#?}"))
}

async fn fix(server: &TestServer, action: &str) -> reqwest::StatusCode {
    server
        .admin_client()
        .post_json("/api/v1/health/fix", &json!({ "action": action }))
        .await
        .status
}

#[tokio::test]
async fn health_names_each_problem_and_its_fix_works() {
    let mock = MockDebrid::new(Duration::ZERO);
    let server = TestServer::start_with_debrid(mock.resolver()).await;

    let live = server.anon_client().get("/health").await;
    live.assert_ok();
    assert_eq!(live.json::<Value>()["status"], "ok");
    let anon = server.anon_client().get("/api/v1/health").await;
    assert_eq!(anon.status, reqwest::StatusCode::UNAUTHORIZED);

    let source: Uuid = sqlx::query_scalar(
        "INSERT INTO indexer_sources (name, handler_type, handler_config, enabled, auth_failed_at)
         VALUES ('Finder', 'newznab', '{}', true, NOW()) RETURNING id",
    )
    .fetch_one(&server.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO debrid_providers (name, provider_type, api_key, account_premium, account_checked_at)
         VALUES ('RD', 'real_debrid', 'k', false, NOW())",
    )
    .execute(&server.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO usenet_servers (name, host, port, connections, username, password, expires_on)
         VALUES ('Eweka', 'news.eweka.nl', 563, 10, 'u', 'p', CURRENT_DATE + 5)",
    )
    .execute(&server.pool)
    .await
    .unwrap();
    let download = stuck_delivery(&server).await;

    let checks = report(&server).await;
    assert_eq!(find(&checks, "Database answering")["tone"], "ok");
    assert_eq!(find(&checks, "Message bus not connected")["tone"], "err");
    let login = find(&checks, "Finder refused the login");
    assert_eq!(login["area"], "sources");
    assert_eq!(login["fix"]["action"], format!("reset_indexer:{source}"));
    assert_eq!(find(&checks, "RD isn't premium")["tone"], "err");
    assert_eq!(find(&checks, "Eweka expires in 5 days")["tone"], "warn");
    let stuck = find(&checks, "1 download never reached Kobbler");
    assert_eq!(stuck["fix"]["action"], "resend_deliveries");

    assert!(
        fix(&server, &format!("reset_indexer:{source}"))
            .await
            .is_success()
    );
    let auth: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT auth_failed_at FROM indexer_sources WHERE id = $1")
            .bind(source)
            .fetch_one(&server.pool)
            .await
            .unwrap();
    assert!(auth.is_none());

    assert!(fix(&server, "resend_deliveries").await.is_success());
    let attempts: i32 = sqlx::query_scalar("SELECT callback_attempts FROM downloads WHERE id = $1")
        .bind(download)
        .fetch_one(&server.pool)
        .await
        .unwrap();
    assert_eq!(attempts, 0, "the delivery is back on the retry schedule");

    mock.set_account(Some(DebridAccountStatus {
        provider: "Real-Debrid".into(),
        username: None,
        expiration: Some("2099-01-01T00:00:00Z".into()),
        premium: true,
        remaining_traffic: None,
    }));
    assert!(fix(&server, "check_debrid").await.is_success());

    let after = report(&server).await;
    let titles: Vec<&str> = after.iter().map(|c| c["title"].as_str().unwrap()).collect();
    assert!(
        titles.contains(&"All 1 search site answering"),
        "{titles:?}"
    );
    assert!(titles.contains(&"1 debrid account premium"), "{titles:?}");
    assert!(
        titles.contains(&"Kobbler hears about every download"),
        "{titles:?}"
    );

    assert_eq!(
        fix(&server, "format_disk").await,
        reqwest::StatusCode::BAD_REQUEST
    );
    assert_eq!(
        fix(&server, &format!("reset_indexer:{}", Uuid::new_v4())).await,
        reqwest::StatusCode::NOT_FOUND
    );
    server.cleanup().await;
}
