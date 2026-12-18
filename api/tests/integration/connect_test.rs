//! The Add sheet's check signs in with what was typed and says what it learned; Save keeps it.

use std::time::Duration;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::common::TestServer;
use crate::common::debrid_mock::MockDebrid;
use crate::common::provider_fakes::{self, NEWZNAB_KEY, SAB_KEY};
use kobload_api::debrid::DebridAccountStatus;

const CHECK: &str = "/api/v1/connect/check";
const PASSWORD: &str = "nntp-password-under-test";

async fn check(server: &TestServer, body: Value) -> Value {
    let resp = server.admin_client().post_json(CHECK, &body).await;
    assert!(resp.status.is_success(), "{}: {}", resp.status, resp.text());
    resp.json()
}

fn titles(result: &Value) -> Vec<String> {
    result["ticks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["title"].as_str().unwrap().to_string())
        .collect()
}

fn nntp_fields(port: u16, password: Option<&str>) -> Value {
    json!({ "host": "127.0.0.1", "port": port, "tls": false, "username": "alice",
            "password": password })
}

#[tokio::test]
async fn usenet_check_signs_in_times_a_download_and_reuses_a_saved_password_only_for_its_server() {
    let server = TestServer::start().await;
    let port = provider_fakes::nntp(PASSWORD).await;

    let anon = server
        .anon_client()
        .post_json(CHECK, &json!({ "kind": "usenet", "fields": {} }))
        .await;
    assert_eq!(anon.status, reqwest::StatusCode::UNAUTHORIZED);

    let good = check(
        &server,
        json!({ "kind": "usenet", "fields": nntp_fields(port, Some(PASSWORD)) }),
    )
    .await;
    assert_eq!(good["ok"], true, "{good}");
    let ticks = titles(&good);
    assert!(ticks[0].starts_with("Signed in"), "{good}");
    assert!(ticks[1].starts_with("Test download:"), "{good}");
    assert!(
        good["detected"]["test_speed_bps"].as_u64().unwrap() > 0,
        "{good}"
    );
    assert!(!good.to_string().contains(PASSWORD));

    let bad = check(
        &server,
        json!({ "kind": "usenet", "fields": nntp_fields(port, Some("wrong")) }),
    )
    .await;
    assert_eq!(bad["ok"], false, "{bad}");
    assert!(
        bad["ticks"][0]["body"].as_str().unwrap().contains("481"),
        "{bad}"
    );

    let mut saved = nntp_fields(port, Some(PASSWORD));
    saved["name"] = json!("Primary");
    saved["connections"] = json!(10);
    saved["backbone"] = json!("Omicron");
    let resp = server
        .admin_client()
        .post_json("/api/v1/admin/usenet/servers", &saved)
        .await;
    resp.assert_ok();
    let id = resp.json::<Value>()["id"].as_str().unwrap().to_string();

    let reused = check(
        &server,
        json!({ "kind": "usenet", "existing_id": id,
        "fields": nntp_fields(port, None) }),
    )
    .await;
    assert_eq!(reused["ok"], true, "the saved password is used: {reused}");

    let moved = check(
        &server,
        json!({ "kind": "usenet", "existing_id": id,
        "fields": nntp_fields(port + 1, None) }),
    )
    .await;
    assert_eq!(moved["ok"], false, "{moved}");
    assert_eq!(moved["ticks"][0]["title"], "Enter the password again");

    let mut second = nntp_fields(port, Some(PASSWORD));
    second["backbone"] = json!("omicron");
    let same = check(&server, json!({ "kind": "usenet", "fields": second })).await;
    assert!(
        titles(&same).iter().any(|t| t == "Same network as Primary"),
        "{same}"
    );
    assert_eq!(same["detected"]["same_network_as"], json!(["Primary"]));
    server.cleanup().await;
}

#[tokio::test]
async fn indexer_check_reads_caps_and_limits_and_caps_arrive_on_create() {
    let server = TestServer::start().await;
    let site = provider_fakes::newznab().await;

    let good = check(
        &server,
        json!({ "kind": "indexer", "catalog_id": "nzbfinder",
        "fields": { "base_url": site, "api_key": NEWZNAB_KEY } }),
    )
    .await;
    assert_eq!(good["ok"], true, "{good}");
    assert_eq!(good["detected"]["api_limits"]["used"], 12, "{good}");
    assert_eq!(good["detected"]["api_limits"]["max"], 1000, "{good}");
    assert_eq!(
        good["detected"]["caps"]["movie_search"]["available"], true,
        "{good}"
    );
    let ticks = titles(&good);
    assert!(ticks.iter().any(|t| t.contains("TV by TVDB id")), "{good}");
    assert!(
        ticks.iter().any(|t| t == "Used 12 of 1000 searches today"),
        "{good}"
    );

    let refused = check(
        &server,
        json!({ "kind": "indexer",
        "fields": { "base_url": site, "api_key": "wrong" } }),
    )
    .await;
    assert_eq!(refused["ok"], false, "{refused}");
    assert!(
        titles(&refused).contains(&"The API key was refused".to_string()),
        "{refused}"
    );

    let resp = server
        .admin_client()
        .post_json(
            "/api/v1/indexer-sources",
            &json!({
                "name": "Finder", "handler_type": "newznab", "enabled": true, "priority": 0,
                "handler_config": { "base_url": site, "api_key": NEWZNAB_KEY }
            }),
        )
        .await;
    resp.assert_ok();
    let created: Value = resp.json();
    assert_eq!(
        created["capabilities"]["tv_search"]["available"], true,
        "{created}"
    );
    let id: Uuid = created["id"].as_str().unwrap().parse().unwrap();

    let tested = check(
        &server,
        json!({ "kind": "indexer", "existing_id": id,
        "fields": {} }),
    )
    .await;
    assert_eq!(tested["ok"], true, "the saved key is used: {tested}");
    let (limit, used): (Option<i32>, i32) = sqlx::query_as(
        "SELECT api_limit_daily, api_calls_today FROM indexer_sources WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&server.pool)
    .await
    .unwrap();
    assert_eq!((limit, used), (Some(1000), 12));
    server.cleanup().await;
}

#[tokio::test]
async fn debrid_check_reports_the_plan_and_keeps_it_for_a_saved_account() {
    let mock = MockDebrid::new(Duration::ZERO);
    let server = TestServer::start_with_debrid(mock.resolver()).await;
    mock.set_account(Some(DebridAccountStatus {
        provider: "Real-Debrid".into(),
        username: Some("someone".into()),
        expiration: Some("2027-01-31T00:00:00Z".into()),
        premium: true,
        remaining_traffic: None,
    }));
    let good = check(
        &server,
        json!({ "kind": "debrid", "catalog_id": "real_debrid",
        "fields": { "api_key": "rd-key" } }),
    )
    .await;
    assert_eq!(good["ok"], true, "{good}");
    assert_eq!(
        titles(&good),
        ["Signed in as someone", "Premium until 31 Jan 2027"]
    );
    assert_eq!(good["detected"]["expires_at"], "2027-01-31T00:00:00Z");

    let resp = server
        .admin_client()
        .post_json(
            "/api/v1/admin/debrid/providers",
            &json!({ "name": "RD", "provider_type": "real_debrid", "api_key": "rd-key" }),
        )
        .await;
    let id = resp.json::<Value>()["id"].as_str().unwrap().to_string();
    mock.set_account(Some(DebridAccountStatus {
        provider: "Real-Debrid".into(),
        username: None,
        expiration: None,
        premium: false,
        remaining_traffic: None,
    }));
    let lapsed = check(
        &server,
        json!({ "kind": "debrid", "existing_id": id, "fields": {} }),
    )
    .await;
    assert_eq!(lapsed["ok"], false, "{lapsed}");
    let listed: Value = server
        .admin_client()
        .get("/api/v1/admin/debrid/providers")
        .await
        .json();
    assert_eq!(listed[0]["account"]["premium"], false, "{listed}");
    server.cleanup().await;
}

#[tokio::test]
async fn app_check_reaches_the_app_and_reads_its_version() {
    let server = TestServer::start().await;
    let sab = provider_fakes::sabnzbd().await;
    let good = check(
        &server,
        json!({ "kind": "app", "catalog_id": "sabnzbd",
        "fields": { "base_url": sab, "api_key": SAB_KEY } }),
    )
    .await;
    assert_eq!(good["ok"], true, "{good}");
    assert_eq!(good["detected"]["version"], "4.3.2");
    assert_eq!(titles(&good), ["Reached SABnzbd 4.3.2"]);

    let refused = check(
        &server,
        json!({ "kind": "app", "catalog_id": "sabnzbd",
        "fields": { "base_url": sab, "api_key": "wrong" } }),
    )
    .await;
    assert_eq!(refused["ok"], false, "{refused}");

    let transmission = provider_fakes::transmission().await;
    let good = check(
        &server,
        json!({ "kind": "app", "catalog_id": "transmission",
        "fields": { "base_url": transmission } }),
    )
    .await;
    assert_eq!(good["ok"], true, "{good}");
    assert_eq!(good["detected"]["version"], "4.0.6 (38c164933e)");
    server.cleanup().await;
}

#[tokio::test]
async fn sabnzbd_servers_are_offered_then_copied_with_the_typed_password() {
    let server = TestServer::start().await;
    let sab = provider_fakes::sabnzbd().await;
    let client_id: Uuid = sqlx::query_scalar(
        "INSERT INTO download_clients (id, name, client_type, protocol, base_url, api_key, enabled)
         VALUES (gen_random_uuid(), 'SAB', 'sabnzbd', 'usenet', $1, $2, false) RETURNING id",
    )
    .bind(&sab)
    .bind(SAB_KEY)
    .fetch_one(&server.pool)
    .await
    .unwrap();
    let import = "/api/v1/connect/import/sabnzbd";

    let offers: Value = server
        .admin_client()
        .post_json(import, &json!({ "client_id": client_id }))
        .await
        .json();
    let servers = offers["servers"].as_array().unwrap();
    assert_eq!(servers.len(), 2, "{offers}");
    assert_eq!(servers[0]["name"], "Eweka");
    assert_eq!(servers[0]["tls"], true);
    assert_eq!(servers[0]["connections"], 40);
    assert_eq!(servers[0]["already_added"], false);
    assert_eq!(servers[1]["port"], 119);
    assert_eq!(servers[1]["tls"], false);
    assert_eq!(servers[1]["enabled"], false);

    let resp = server
        .admin_client()
        .post_json(
            import,
            &json!({ "client_id": client_id,
            "servers": [{ "host": "news.eweka.nl", "password": "typed-secret" }] }),
        )
        .await;
    resp.assert_ok();
    let created: Value = resp.json();
    assert_eq!(created["created"], 1, "{created}");
    assert!(created.get("errors").is_none(), "{created}");

    let (host, port, tls, username, password, connections, expires): (
        String,
        i32,
        bool,
        String,
        String,
        i32,
        Option<time::Date>,
    ) = sqlx::query_as(
        "SELECT host, port, tls, username, password, connections, expires_on FROM usenet_servers",
    )
    .fetch_one(&server.pool)
    .await
    .unwrap();
    assert_eq!(
        (
            host.as_str(),
            port,
            tls,
            username.as_str(),
            password.as_str(),
            connections
        ),
        ("news.eweka.nl", 563, true, "alice", "typed-secret", 40)
    );
    assert_eq!(
        expires.map(|d| d.to_string()).as_deref(),
        Some("2027-03-01")
    );

    let again: Value = server
        .admin_client()
        .post_json(import, &json!({ "client_id": client_id }))
        .await
        .json();
    assert_eq!(again["servers"][0]["already_added"], true, "{again}");
    let repeat: Value = server
        .admin_client()
        .post_json(
            import,
            &json!({ "client_id": client_id,
            "servers": [{ "host": "news.eweka.nl", "password": "x" }] }),
        )
        .await
        .json();
    assert_eq!(repeat["created"], 0, "{repeat}");
    assert!(
        repeat["errors"][0]
            .as_str()
            .unwrap()
            .starts_with("news.eweka.nl"),
        "{repeat}"
    );

    let missing = server
        .admin_client()
        .post_json(import, &json!({ "client_id": Uuid::new_v4() }))
        .await;
    assert_eq!(missing.status, reqwest::StatusCode::NOT_FOUND);
    server.cleanup().await;
}
