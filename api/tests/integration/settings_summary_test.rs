//! The Settings hub loads every card's rows, each with one line and one pill, in one request.

use serde_json::Value;

use crate::common::TestServer;

fn section<'a>(summary: &'a Value, id: &str) -> &'a [Value] {
    summary["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .and_then(|s| s["rows"].as_array())
        .map(Vec::as_slice)
        .unwrap_or_else(|| panic!("no {id} section: {summary}"))
}

#[tokio::test]
async fn the_hub_lists_sources_downloaders_rules_and_connections() {
    let server = TestServer::start().await;
    let pool = &server.pool;
    for sql in [
        "INSERT INTO indexer_sources (name, handler_type, handler_config, enabled, api_limit_daily, api_calls_today)
         VALUES ('NZBFinder', 'newznab', '{}', true, 1000, 412)",
        "INSERT INTO indexer_sources (name, handler_type, handler_config, enabled, auth_failed_at)
         VALUES ('Locked', 'cardigann', '{}', true, NOW())",
        "INSERT INTO usenet_servers (name, host, port, connections, username, password, backbone, expires_on)
         VALUES ('Eweka', 'news.eweka.nl', 563, 30, 'u', 'p', 'Omicron', CURRENT_DATE - 1)",
        "INSERT INTO debrid_providers (name, provider_type, api_key, account_premium, account_expires_at, account_checked_at)
         VALUES ('RD', 'real_debrid', 'k', true, NOW() + INTERVAL '40 days', NOW())",
        "INSERT INTO download_clients (id, name, client_type, protocol, base_url, enabled)
         VALUES (gen_random_uuid(), 'SAB', 'sabnzbd', 'usenet', 'http://sab.test', false)",
        "INSERT INTO status_webhooks (url, events) VALUES ('https://hooks.example.test/x', '{completed,failed}')",
        "INSERT INTO quality_profiles (id, name, media_kind, max_resolution) VALUES (gen_random_uuid(), 'TV HD', 'tv', '1080p')",
    ] {
        sqlx::query(sql).execute(pool).await.unwrap();
    }

    let anon = server.anon_client().get("/api/v1/settings/summary").await;
    assert_eq!(anon.status, reqwest::StatusCode::UNAUTHORIZED);
    let resp = server.admin_client().get("/api/v1/settings/summary").await;
    resp.assert_ok();
    let summary: Value = resp.json();

    let sources = section(&summary, "sources");
    let finder = sources.iter().find(|r| r["title"] == "NZBFinder").unwrap();
    assert_eq!(finder["sub"], "Usenet index · 412 of 1000 searches today");
    assert_eq!(finder["usage"]["used"], 412);
    assert_eq!(finder["usage"]["max"], 1000);
    assert_eq!(finder["pill"]["label"], "Working");
    assert!(
        finder["href"]
            .as_str()
            .unwrap()
            .starts_with("/settings/sources")
    );
    let locked = sources.iter().find(|r| r["title"] == "Locked").unwrap();
    assert_eq!(locked["pill"]["tone"], "err");

    let downloaders = section(&summary, "downloaders");
    let eweka = downloaders.iter().find(|r| r["title"] == "Eweka").unwrap();
    assert_eq!(eweka["sub"], "Omicron · 30 connections · main account");
    assert_eq!(eweka["pill"]["label"], "Expired");
    let rd = downloaders.iter().find(|r| r["title"] == "RD").unwrap();
    assert!(
        rd["sub"].as_str().unwrap().starts_with("Premium until"),
        "{rd}"
    );
    assert_eq!(rd["pill"]["tone"], "ok");
    let sab = downloaders.iter().find(|r| r["title"] == "SAB").unwrap();
    assert_eq!(sab["pill"]["label"], "Off");

    let rules = section(&summary, "rules");
    let tv = rules.iter().find(|r| r["title"] == "TV HD").unwrap();
    assert_eq!(tv["sub"], "TV · up to 1080p", "{tv}");
    let connections = section(&summary, "connections");
    let titles: Vec<&str> = connections
        .iter()
        .map(|r| r["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["People", "API keys", "hooks.example.test"]);
    assert_eq!(connections[0]["sub"], "1 person can sign in");
    assert_eq!(connections[2]["sub"], "Webhook · 2 events");

    for s in summary["sections"].as_array().unwrap() {
        for r in s["rows"].as_array().unwrap() {
            let want = format!(
                "/settings/{}?id={}",
                s["id"].as_str().unwrap(),
                r["id"].as_str().unwrap()
            );
            assert_eq!(
                r["href"],
                want.as_str(),
                "a row opens its own section's page"
            );
        }
    }
    server.cleanup().await;
}
