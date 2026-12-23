//! Whether a Torznab site is public: what the owner says, else what its feed says, else yes.

use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::common::TestServer;
use crate::common::local_only_http_client;
use kobload_api::indexers::cardigann::DefinitionCache;
use kobload_api::indexers::{
    Access, DefaultIndexerResolver, IndexerContext, IndexerResolver, IndexerSearchRequest,
    SearchType,
};
use kobload_api::repositories::watch::{
    IndexerSourceRow, get_indexer_source_by_id, list_indexer_sources_by_type,
};
use kobload_api::torrents::access;
use kobload_api::watch::prowlarr_sync::sync_prowlarr_indexers;

const PROWLARR_PRIVATE: &str = r#"<prowlarrindexer id="3" type="private">Site</prowlarrindexer>"#;
const PROWLARR_PUBLIC: &str = r#"<prowlarrindexer id="3" type="public">Site</prowlarrindexer>"#;
const JACKETT_SEMI: &str =
    r#"<jackettindexer id="site">Site</jackettindexer><type>semi-private</type>"#;
const JACKETT_PUBLIC: &str =
    r#"<jackettindexer id="site">Site</jackettindexer><type>public</type>"#;

async fn feed(items: &[&str]) -> String {
    let items: String = items
        .iter()
        .enumerate()
        .map(|(i, extra)| {
            format!(
                r#"<item><title>Film 2026 1080p {i}</title><guid>g{i}</guid>{extra}
                <enclosure url="http://site.test/{i}.torrent" length="1000" type="application/x-bittorrent"/>
                </item>"#
            )
        })
        .collect();
    let body = format!(r#"<rss><channel>{items}</channel></rss>"#);
    let app = Router::new().route("/api", get(move || async move { body }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

async fn add_site(server: &TestServer, handler_type: &str, config: Value) -> Uuid {
    let created = server
        .admin_client()
        .post_json(
            "/api/v1/indexer-sources",
            &json!({
                "name": format!("Site {}", Uuid::now_v7()), "handler_type": handler_type,
                "handler_config": config, "category_ids": null, "media_type_ids": [],
                "enabled": true,
            }),
        )
        .await;
    created.assert_ok();
    created.json::<Value>()["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}

async fn row(server: &TestServer, id: Uuid) -> IndexerSourceRow {
    get_indexer_source_by_id(&server.pool, id)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn a_torznab_site_is_public_unless_its_feed_or_its_owner_says_otherwise() {
    use Access::{Private, Public};
    let server = TestServer::start().await;
    let http = local_only_http_client();
    let resolver = DefaultIndexerResolver::new(DefinitionCache::default());
    let ctx = IndexerContext::new(&server.pool, &http);
    type Case = (
        &'static str,
        &'static [&'static str],
        Option<&'static str>,
        Option<Access>,
        Option<&'static str>,
    );
    let cases: [Case; 9] = [
        ("torznab", &[""], None, Some(Public), None),
        (
            "torznab",
            &[PROWLARR_PUBLIC],
            None,
            Some(Public),
            Some("public"),
        ),
        (
            "torznab",
            &[JACKETT_PUBLIC],
            None,
            Some(Public),
            Some("public"),
        ),
        (
            "torznab",
            &[PROWLARR_PRIVATE],
            None,
            Some(Private),
            Some("private"),
        ),
        (
            "torznab",
            &[JACKETT_SEMI],
            None,
            Some(Private),
            Some("private"),
        ),
        (
            "torznab",
            &[JACKETT_PUBLIC, JACKETT_SEMI],
            None,
            Some(Private),
            Some("private"),
        ),
        (
            "torznab",
            &[PROWLARR_PRIVATE],
            Some("public"),
            Some(Public),
            Some("private"),
        ),
        (
            "torznab",
            &[PROWLARR_PUBLIC],
            Some("private"),
            Some(Private),
            Some("public"),
        ),
        ("newznab", &[PROWLARR_PUBLIC], None, None, None),
    ];
    for (handler_type, items, chosen, expected, said) in cases {
        let url = feed(items).await;
        for rss in [false, true] {
            let id = add_site(
                &server,
                handler_type,
                json!({ "base_url": url, "access": chosen }),
            )
            .await;
            let handler = resolver.get(handler_type).unwrap();
            let source = row(&server, id).await;
            let releases = if rss {
                handler.rss(&ctx, &source).await
            } else {
                let request = IndexerSearchRequest {
                    query: "Film".to_string(),
                    categories: vec![],
                    limit: None,
                    offset: None,
                    external_ids: vec![],
                    search_type: SearchType::Generic,
                    season: None,
                    episode: None,
                };
                handler.search(&ctx, Some(&source), request).await
            };
            assert_eq!(releases.unwrap().len(), items.len());
            let source = row(&server, id).await;
            let case = format!("{handler_type} {items:?} {chosen:?} rss {rss}");
            assert_eq!(access(&resolver, "Site", Some(&source)), expected, "{case}");
            assert_eq!(source.tracker_access.as_deref(), said, "{case}");
        }
    }
    server.cleanup().await;
}

#[tokio::test]
async fn pointing_a_site_elsewhere_forgets_what_the_old_feed_said() {
    let server = TestServer::start().await;
    let id = add_site(&server, "torznab", json!({ "base_url": "http://old.test" })).await;
    let listed = async || {
        let response = server.admin_client().get("/api/v1/indexer-sources").await;
        let sites: Vec<Value> = response.json();
        let site = sites.iter().find(|s| s["id"] == id.to_string()).unwrap();
        site["tracker_access"].clone()
    };
    sqlx::query("UPDATE indexer_sources SET tracker_access = 'private' WHERE id = $1")
        .bind(id)
        .execute(&server.pool)
        .await
        .unwrap();
    for (config, expected) in [
        (
            json!({ "base_url": "http://old.test", "api_key": "new" }),
            json!("private"),
        ),
        (json!({ "base_url": "http://new.test" }), Value::Null),
    ] {
        server
            .admin_client()
            .put_json(
                &format!("/api/v1/indexer-sources/{id}"),
                &json!({
                    "name": "Site", "handler_type": "torznab", "handler_config": config,
                    "category_ids": null, "enabled": true,
                }),
            )
            .await
            .assert_ok();
        assert_eq!(listed().await, expected, "{config}");
    }
    server.cleanup().await;
}

#[tokio::test]
async fn syncing_prowlarr_learns_which_of_its_sites_are_private() {
    let server = TestServer::start().await;
    let site = |id: i32, privacy: &str| {
        json!({
            "id": id, "name": format!("Site {id}"), "enable": true, "protocol": "torrent",
            "priority": 25, "supportsRss": true, "privacy": privacy,
        })
    };
    let sites = json!([
        site(1, "public"),
        site(2, "private"),
        site(3, "semiPrivate")
    ]);
    let app = Router::new().route(
        "/api/v1/indexer",
        get(move || async move { Json(sites.clone()) }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    // Straight into the table: adding it through the API starts a sync of its own.
    let prowlarr = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO indexer_sources (id, name, handler_type, handler_config)
         VALUES ($1, 'Prowlarr', 'prowlarr', $2)",
    )
    .bind(prowlarr)
    .bind(json!({ "base_url": url, "api_key": "k" }))
    .execute(&server.pool)
    .await
    .unwrap();

    let resolver = DefaultIndexerResolver::new(DefinitionCache::default());
    // Twice: the first creates the feeds, the second updates them.
    for _ in 0..2 {
        sync_prowlarr_indexers(&server.pool, &local_only_http_client(), prowlarr)
            .await
            .unwrap();
        let mut feeds = list_indexer_sources_by_type(&server.pool, "prowlarr_rss")
            .await
            .unwrap();
        feeds.sort_by(|a, b| a.name.cmp(&b.name));
        let known: Vec<_> = feeds
            .iter()
            .map(|feed| access(&resolver, &feed.name, Some(feed)))
            .collect();
        let expected = [Access::Public, Access::Private, Access::Private];
        assert_eq!(known, expected.map(Some));
        sqlx::query(
            "UPDATE indexer_sources SET tracker_access = NULL WHERE handler_type = 'prowlarr_rss'",
        )
        .execute(&server.pool)
        .await
        .unwrap();
    }
    server.cleanup().await;
}
