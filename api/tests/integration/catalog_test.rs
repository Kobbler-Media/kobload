//! The provider catalogue fills in what kobload can know so Add asks only for a login or key.

use serde_json::Value;

use crate::common::TestServer;

const PRIVATE_SITE: &str = r#"
id: privatesite
name: Private Site
description: "A private tracker for tests"
language: en-US
type: private
links:
  - https://private.example.test/
settings:
  - name: username
    type: text
    label: Username
  - name: password
    type: password
    label: Password
  - name: info_cookie
    type: info_cookie
  - name: freeleech
    type: checkbox
    label: Search freeleech only
search:
  paths:
    - path: browse.php
  rows:
    selector: tr
  fields:
    title:
      selector: a
"#;

async fn items(server: &TestServer, query: &str) -> Vec<Value> {
    let resp = server
        .admin_client()
        .get(&format!("/api/v1/catalog{query}"))
        .await;
    resp.assert_ok();
    resp.json::<Value>()["items"].as_array().unwrap().clone()
}

fn by_id<'a>(items: &'a [Value], id: &str) -> &'a Value {
    items
        .iter()
        .find(|i| i["id"] == id)
        .unwrap_or_else(|| panic!("{id} not in catalogue"))
}

#[tokio::test]
async fn each_kind_lists_its_providers_with_what_is_still_needed() {
    let server = TestServer::start().await;
    server.app_state.definitions.insert(
        "privatesite".to_string(),
        cardigann::load_definition(PRIVATE_SITE).unwrap(),
    );

    let anon = server.anon_client().get("/api/v1/catalog").await;
    assert_eq!(anon.status, reqwest::StatusCode::UNAUTHORIZED);
    let bad = server.admin_client().get("/api/v1/catalog?kind=nope").await;
    assert_eq!(bad.status, reqwest::StatusCode::BAD_REQUEST);

    let usenet = items(&server, "?kind=usenet").await;
    let eweka = by_id(&usenet, "eweka");
    assert_eq!(eweka["kind"], "usenet");
    assert_eq!(eweka["prefill"]["host"], "news.eweka.nl");
    assert_eq!(eweka["prefill"]["port"], 563);
    assert_eq!(eweka["prefill"]["tls"], true);
    assert_eq!(eweka["limits"]["connections"], 50);
    let needs: Vec<&str> = eweka["needs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["key"].as_str().unwrap())
        .collect();
    assert_eq!(needs, ["username", "password"]);
    assert_eq!(eweka["needs"][1]["secret"], true);
    assert!(eweka.get("unverified").is_none() && eweka.get("verify").is_none());
    assert_eq!(by_id(&usenet, "usenetexpress")["network"], "UsenetExpress");

    let indexers = items(&server, "?kind=indexer").await;
    let finder = by_id(&indexers, "nzbfinder");
    assert_eq!(finder["prefill"]["handler_type"], "newznab");
    assert_eq!(finder["prefill"]["base_url"], "https://nzbfinder.ws");
    assert_eq!(finder["needs"][0]["key"], "api_key");
    assert!(finder["needs"][0]["help_url"].is_string());

    let sites = items(&server, "?kind=torrent_site").await;
    let site = by_id(&sites, "privatesite");
    assert_eq!(site["access"], "private");
    assert_eq!(site["prefill"]["definition"], "privatesite");
    let site_needs: Vec<(&str, bool)> = site["needs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["key"].as_str().unwrap(), n["secret"].as_bool().unwrap()))
        .collect();
    assert_eq!(site_needs, [("username", false), ("password", true)]);
    assert!(
        site["blurb"].as_str().unwrap().contains("cookies"),
        "{site}"
    );

    let debrid = items(&server, "?kind=debrid").await;
    assert_eq!(
        by_id(&debrid, "real_debrid")["needs"][0]["help_url"],
        "https://real-debrid.com/apitoken"
    );
    let apps = items(&server, "?kind=app").await;
    assert_eq!(by_id(&apps, "sabnzbd")["prefill"]["client_type"], "sabnzbd");
    assert!(
        by_id(&apps, "usenet")["needs"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let everything = items(&server, "").await;
    assert_eq!(
        everything.len(),
        usenet.len() + indexers.len() + sites.len() + debrid.len() + apps.len()
    );
    server.cleanup().await;
}

// Contributors keep unconfirmed facts under `unverified`; a fact there must never also be
// offered as a prefilled value or a published limit.
#[test]
fn unverified_facts_stay_out_of_prefill_and_limits() {
    for (file, raw) in [
        ("usenet.json", include_str!("../../catalog/usenet.json")),
        ("indexers.json", include_str!("../../catalog/indexers.json")),
    ] {
        let parsed: Value = serde_json::from_str(raw).unwrap();
        for entry in parsed["entries"].as_array().unwrap() {
            let id = entry["id"].as_str().unwrap();
            assert!(
                entry["sources"].as_array().is_some_and(|s| !s.is_empty()),
                "{file} {id} has no sources"
            );
            let Some(unverified) = entry["unverified"].as_object() else {
                continue;
            };
            assert_eq!(entry["verify"], true, "{file} {id}");
            for key in unverified.keys() {
                assert!(
                    entry["prefill"].get(key).is_none(),
                    "{file} {id} prefills {key}"
                );
                assert!(
                    entry["limits"].get(key).is_none(),
                    "{file} {id} limits {key}"
                );
                assert!(entry.get(key).is_none(), "{file} {id} states {key}");
            }
        }
    }
}
