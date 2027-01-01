//! What saving a site's settings keeps, changes and clears.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::common::TestServer;
use kobload_api::startup::ensure_torrent_client;

async fn engine(server: &TestServer) -> Uuid {
    ensure_torrent_client(&server.pool).await.unwrap();
    sqlx::query_scalar("SELECT id FROM download_clients WHERE client_type = 'torrent'")
        .fetch_one(&server.pool)
        .await
        .unwrap()
}

fn site(extra: &Value) -> Value {
    let mut site = json!({
        "name": "Site", "handler_type": "torrentday", "handler_config": {}, "enabled": true,
    });
    site.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    site
}

#[tokio::test]
async fn emptied_settings_are_cleared() {
    let server = TestServer::start().await;
    let set = json!({
        "category_ids": [5000],
        "seed_ratio": 1.5,
        "seed_time_minutes": 4320,
        "api_limit_daily": 100,
        "download_client_id": engine(&server).await,
    });
    let admin = server.admin_client();
    let created = admin
        .post_json("/api/v1/indexer-sources", &site(&set))
        .await
        .json::<Value>();
    let path = format!(
        "/api/v1/indexer-sources/{}",
        created["id"].as_str().unwrap()
    );
    let emptied = json!({ "category_ids": null });
    for (body, filled) in [(&set, true), (&emptied, false), (&set, true)] {
        let saved = admin.put_json(&path, &site(body)).await.json::<Value>();
        for (field, value) in set.as_object().unwrap() {
            assert_eq!(created[field], *value, "{field}");
            let expected = if filled { value } else { &Value::Null };
            assert_eq!(saved[field], *expected, "{field}");
        }
    }
    server.cleanup().await;
}

#[tokio::test]
async fn a_site_skips_the_vpn_only_while_its_settings_say_so() {
    let server = TestServer::start().await;
    let admin = server.admin_client();
    let skip = site(&json!({ "skip_vpn": true }));
    let created = admin.post_json("/api/v1/indexer-sources", &skip).await;
    let created = created.json::<Value>();
    assert_eq!(created["skip_vpn"], true);
    let path = format!(
        "/api/v1/indexer-sources/{}",
        created["id"].as_str().unwrap()
    );
    for (body, expected) in [(site(&json!({})), false), (skip, true)] {
        let saved = admin.put_json(&path, &body).await.json::<Value>();
        assert_eq!(saved["skip_vpn"], expected);
    }
    server.cleanup().await;
}

#[tokio::test]
async fn a_download_app_that_does_not_exist_is_refused() {
    let server = TestServer::start().await;
    let admin = server.admin_client();
    let good = site(&json!({}));
    let bad = site(&json!({ "download_client_id": Uuid::now_v7() }));
    let created = admin.post_json("/api/v1/indexer-sources", &bad).await;
    assert_eq!(created.status, 400, "{}", created.text());
    let kept = admin
        .post_json("/api/v1/indexer-sources", &good)
        .await
        .json::<Value>();
    let path = format!("/api/v1/indexer-sources/{}", kept["id"].as_str().unwrap());
    assert_eq!(admin.put_json(&path, &bad).await.status, 400);
    server.cleanup().await;
}
