//! A debrid account's plan and expiry are kept from every check (the test button and the
//! daily job) and shown with the provider, so an account can be warned about before it lapses.

use std::time::Duration;

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::common::TestServer;
use crate::common::debrid_mock::MockDebrid;
use kobload_api::debrid::DebridAccountStatus;
use kobload_api::jobs::handlers::DebridAccountRefreshHandler;
use kobload_api::jobs::worker::JobHandler;

const PROVIDERS: &str = "/api/v1/admin/debrid/providers";

fn account(premium: bool, expiration: &str) -> DebridAccountStatus {
    DebridAccountStatus {
        provider: "Real-Debrid".to_string(),
        username: Some("someone".to_string()),
        expiration: Some(expiration.to_string()),
        premium,
        remaining_traffic: None,
    }
}

async fn listed(server: &TestServer) -> Value {
    let resp = server.admin_client().get(PROVIDERS).await;
    resp.assert_ok();
    resp.json::<Value>()[0]["account"].clone()
}

async fn run_job(server: &TestServer, mock: &std::sync::Arc<MockDebrid>) {
    DebridAccountRefreshHandler::new(
        server.pool.clone(),
        server.app_state.http_client.clone(),
        mock.resolver(),
    )
    .execute(uuid::Uuid::new_v4(), json!({}), CancellationToken::new())
    .await
    .unwrap();
}

#[tokio::test]
async fn the_test_button_and_the_daily_job_keep_the_account_status() {
    let mock = MockDebrid::new(Duration::ZERO);
    let server = TestServer::start_with_debrid(mock.resolver()).await;
    let resp = server
        .admin_client()
        .post_json(
            PROVIDERS,
            &json!({ "name": "RD", "provider_type": "real_debrid", "api_key": "rd-key" }),
        )
        .await;
    resp.assert_ok();
    let id = resp.json::<Value>()["id"].as_str().unwrap().to_string();

    let fresh = listed(&server).await;
    assert_eq!(fresh["premium"], Value::Null, "{fresh}");
    assert_eq!(fresh["checked_at"], Value::Null, "{fresh}");

    mock.set_account(Some(account(true, "2027-01-31T00:00:00Z")));
    let resp = server
        .admin_client()
        .post(&format!("{PROVIDERS}/{id}/test"))
        .await;
    resp.assert_ok();
    let after_test = listed(&server).await;
    assert_eq!(after_test["premium"], true, "{after_test}");
    assert_eq!(
        after_test["expires_at"], "2027-01-31T00:00:00Z",
        "{after_test}"
    );
    assert!(after_test["checked_at"].is_string(), "{after_test}");

    mock.set_account(Some(account(false, "2026-12-01T00:00:00Z")));
    run_job(&server, &mock).await;
    let lapsed = listed(&server).await;
    assert_eq!(lapsed["premium"], false, "{lapsed}");
    assert_eq!(lapsed["expires_at"], "2026-12-01T00:00:00Z", "{lapsed}");

    mock.set_account(None);
    run_job(&server, &mock).await;
    let failed = listed(&server).await;
    assert!(failed["error"].is_string(), "{failed}");
    assert_eq!(
        failed["expires_at"], "2026-12-01T00:00:00Z",
        "a failed check keeps the last known expiry: {failed}"
    );
    server.cleanup().await;
}
