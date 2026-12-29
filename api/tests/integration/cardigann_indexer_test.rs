//! A torrent site described by a definition, from its saved settings to a usable download link.

use axum::Router;
use axum::extract::RawQuery;
use axum::http::StatusCode;
use axum::routing::get;
use serde_json::{Value, json};
use uuid::Uuid;

use kobload_api::indexers::cardigann::DefinitionCache;
use kobload_api::indexers::{
    DefaultIndexerResolver, IndexerContext, IndexerResolver, IndexerSearchRequest,
};
use kobload_api::repositories::watch::{IndexerSourceRow, get_indexer_source_by_id};

use crate::common::TestServer;
use crate::common::local_only_http_client;

const HASH: &str = "45fa4233ef87c58f5f8b4817e4d50c9f5363caef";

async fn site() -> String {
    let feed = |RawQuery(query): RawQuery| async move {
        let rows = json!([
            { "name": "Night Train S01E01", "hash": HASH.to_uppercase(), "page": null },
            { "name": "Night Train S01E02", "hash": null, "page": "/release/2" },
        ]);
        if query.unwrap_or_default().contains("group=ann") {
            Ok(rows.to_string())
        } else {
            Err(StatusCode::NOT_FOUND)
        }
    };
    let page = format!(r#"<a href="magnet:?xt=urn:btih:{HASH}">get</a>"#);
    let app = Router::new()
        .route("/feed", get(feed))
        .route("/release/2", get(move || async move { page }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

fn definitions(url: &str) -> DefinitionCache {
    let yaml = r#"
id: site
name: Site
type: public
links: [SITE/]
settings:
  - {name: group, type: text, label: Group}
download:
  selectors:
    - {selector: "a[href^=\"magnet:\"]", attribute: href}
search:
  paths:
    - path: feed
      response: {type: json}
  inputs: {group: "{{ .Config.group }}"}
  rows: {selector: $}
  fields:
    title: {selector: name}
    infohash: {selector: hash, optional: true}
    download: {selector: page, optional: true}
"#;
    let cache = DefinitionCache::default();
    let def = cardigann::load_definition(&yaml.replace("SITE", url)).unwrap();
    cache.insert("site".to_string(), def);
    cache
}

async fn saved(server: &TestServer, group: &str) -> IndexerSourceRow {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO indexer_sources (id, name, handler_type, handler_config)
         VALUES ($1, 'Site', 'cardigann', $2)",
    )
    .bind(id)
    .bind(json!({ "definition": "site", "settings": { "group": group } }))
    .execute(&server.pool)
    .await
    .unwrap();
    get_indexer_source_by_id(&server.pool, id)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn saved_settings_are_used_and_every_result_can_be_downloaded() {
    let server = TestServer::start().await;
    let resolver = DefaultIndexerResolver::new(definitions(&site().await));
    let handler = resolver.get("cardigann").unwrap();
    let source = saved(&server, "ann").await;
    let ctx = IndexerContext::new(&server.pool, &local_only_http_client());

    let request = IndexerSearchRequest {
        query: "night train".to_string(),
        categories: Vec::new(),
        limit: None,
        offset: None,
        external_ids: Vec::new(),
        search_type: Default::default(),
        season: None,
        episode: None,
    };
    let found = handler.search(&ctx, Some(&source), request).await.unwrap();
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|release| release.protocol == "torrent"));

    assert_eq!(found[0].info_hash.as_deref(), Some(HASH));
    let magnet = found[0].magnet_url.as_deref().unwrap();
    assert!(magnet.contains(HASH) && magnet.contains("&tr="), "{magnet}");

    let link = found[1].download_url.as_deref().unwrap();
    let resolved = handler.prepare_download(&ctx, &source, link).await.unwrap();
    assert_eq!(resolved, format!("magnet:?xt=urn:btih:{HASH}"));
    server.cleanup().await;
}

#[tokio::test]
async fn checking_a_site_runs_a_real_search() {
    let server = TestServer::start().await;
    for entry in definitions(&site().await).iter() {
        server
            .app_state
            .definitions
            .insert(entry.key().clone(), entry.value().clone());
    }
    for (group, ok, says) in [("ann", true, "2 releases"), ("bob", false, "404")] {
        let source = saved(&server, group).await;
        let body = json!({ "kind": "torrent_site", "existing_id": source.id,
            "fields": { "definition": "site" } });
        let resp = server
            .admin_client()
            .post_json("/api/v1/connect/check", &body)
            .await;
        resp.assert_ok();
        let result: Value = resp.json();
        assert_eq!(result["ok"], ok, "{result}");
        assert!(result["ticks"].to_string().contains(says), "{result}");
    }
    server.cleanup().await;
}
