//! The bug-report zip carries health, events and settings, and never a secret.

use std::io::Read;

use serde_json::Value;

use crate::common::TestServer;
use crate::health_test::stuck_delivery;

const SECRETS: [&str; 7] = [
    "client-apikey-1111",
    "client-password-2222",
    "indexer-apikey-3333",
    "usenet-password-4444",
    "debrid-token-5555",
    "webhook-secret-6666",
    "watch-token-7777",
];

#[tokio::test]
async fn the_bundle_holds_health_events_and_settings_without_secrets() {
    let server = TestServer::start().await;
    let pool = &server.pool;
    let download = stuck_delivery(&server).await;
    for sql in [
        format!("INSERT INTO download_clients (id, name, client_type, protocol, base_url, api_key, username, password, enabled)
                 VALUES (gen_random_uuid(), 'SAB', 'sabnzbd', 'usenet', 'http://sab.test', '{}', 'me', '{}', false)", SECRETS[0], SECRETS[1]),
        format!("INSERT INTO indexer_sources (name, handler_type, handler_config, enabled)
                 VALUES ('Finder', 'newznab', '{{\"base_url\": \"https://finder.test\", \"api_key\": \"{}\"}}', true)", SECRETS[2]),
        format!("INSERT INTO usenet_servers (name, host, port, connections, username, password)
                 VALUES ('Eweka', 'news.eweka.nl', 563, 10, 'u', '{}')", SECRETS[3]),
        format!("INSERT INTO debrid_providers (name, provider_type, api_key) VALUES ('RD', 'real_debrid', '{}')", SECRETS[4]),
        format!("INSERT INTO status_webhooks (url, secret) VALUES ('https://hook.test', '{}')", SECRETS[5]),
        format!("INSERT INTO download_events (download_id, event_type, message, details)
                 VALUES ('{download}', 'grabbed', 'GET https://finder.test/api?t=get&apikey={} done',
                         '{{\"note\": \"used {}\", \"url\": \"https://me:{}@sab.test/x\"}}')", SECRETS[2], SECRETS[4], SECRETS[1]),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(pool).await.unwrap();
    }
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO watch_directories (path, name, callback_url, auth_token)
         VALUES ('/tmp/watch', 'Books', 'https://kobbler.test/hook', '{}')",
        SECRETS[6]
    )))
    .execute(pool)
    .await
    .unwrap();

    let anon = server.anon_client().get("/api/v1/diagnostics/bundle").await;
    assert_eq!(anon.status, reqwest::StatusCode::UNAUTHORIZED);
    let resp = server
        .admin_client()
        .get("/api/v1/diagnostics/bundle")
        .await;
    resp.assert_ok();
    assert_eq!(resp.headers["content-type"], "application/zip");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(resp.bytes().to_vec())).unwrap();
    let mut files = std::collections::HashMap::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let mut text = String::new();
        file.read_to_string(&mut text).unwrap();
        files.insert(file.name().unwrap().to_string(), text);
    }
    let mut names: Vec<&str> = files.keys().map(String::as_str).collect();
    names.sort();
    assert_eq!(
        names,
        ["about.json", "events.json", "health.json", "settings.json"]
    );
    for (name, text) in &files {
        for secret in SECRETS {
            assert!(
                !text.contains(secret),
                "{name} leaks {secret}:
{text}"
            );
        }
    }
    let settings: Value = serde_json::from_str(&files["settings.json"]).unwrap();
    assert_eq!(settings["usenet_servers"][0]["host"], "news.eweka.nl");
    assert_eq!(settings["usenet_servers"][0]["password"], "[removed]");
    assert_eq!(
        settings["indexer_sources"][0]["handler_config"]["base_url"],
        "https://finder.test"
    );
    let events: Value = serde_json::from_str(&files["events.json"]).unwrap();
    assert_eq!(events[0]["event_type"], "grabbed");
    let health: Value = serde_json::from_str(&files["health.json"]).unwrap();
    assert!(health["checks"].as_array().is_some_and(|c| !c.is_empty()));
    server.cleanup().await;
}
