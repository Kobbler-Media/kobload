//! One indexer hears from one kobload: whoever it tells to slow down, everyone does.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::http::StatusCode;
use axum::http::header::RETRY_AFTER;
use serde_json::json;
use uuid::Uuid;

use crate::common::{TestServer, local_only_http_client};
use kobload_api::indexers::newznab::NewznabIndexer;
use kobload_api::indexers::{IndexerContext, IndexerHandler, IndexerSearchRequest};
use kobload_api::payload_fetch::{PayloadClients, PayloadError, PayloadGet};
use kobload_api::redirect_guard::Origin;
use kobload_api::repositories::watch::get_indexer_source_by_id;

#[tokio::test]
async fn an_indexer_that_refuses_a_feed_is_not_searched_or_grabbed_from() {
    let server = TestServer::start().await;
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = asked.clone();
    let app = Router::new().fallback(move || {
        counted.fetch_add(1, Ordering::SeqCst);
        async { (StatusCode::TOO_MANY_REQUESTS, [(RETRY_AFTER, "300")]) }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO indexer_sources (name, handler_type, handler_config)
         VALUES ('Busy', 'newznab', $1) RETURNING id",
    )
    .bind(json!({ "base_url": url }))
    .fetch_one(&server.pool)
    .await
    .unwrap();
    let source = get_indexer_source_by_id(&server.pool, id)
        .await
        .unwrap()
        .unwrap();
    let ctx = IndexerContext::new(&server.pool, &local_only_http_client());

    let feed = NewznabIndexer.rss(&ctx, &source).await.unwrap_err();
    assert_eq!(feed.retry_after_seconds, Some(300));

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
    let search = NewznabIndexer.search(&ctx, Some(&source), request).await;
    let left = search.unwrap_err().retry_after_seconds.unwrap();
    assert!((290..=300).contains(&left), "{left}");

    let grab = PayloadClients::build(|b| b)
        .get(PayloadGet {
            url: &format!("{url}/get/1.nzb"),
            origin: Origin::indexer(Some(&url)),
            ..Default::default()
        })
        .await;
    assert!(matches!(grab, Err(PayloadError::Paused(_))), "{grab:?}");
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    server.cleanup().await;
}
