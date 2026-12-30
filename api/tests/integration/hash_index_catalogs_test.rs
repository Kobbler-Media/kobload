//! Public catalogues are read into the hash index: all of them once, then only what is new.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderName, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::common::stream_fixtures::create_provider;
use crate::common::{TestServer, local_only_http_client};
use kobload_api::jobs::handlers::{CatalogAddresses, IndexCatalogsHandler};
use kobload_api::jobs::worker::JobHandler;
use kobload_api::repositories::hash_index;
use kobload_api::services::catalog_sync::Covered;

type Params = Query<HashMap<String, String>>;

/// Newest first. A film's number is its hash too.
#[derive(Clone, Default)]
struct Sites {
    films: Arc<Mutex<Vec<u32>>>,
    asked: Arc<Mutex<Vec<String>>>,
    /// The Pirate Bay has had enough.
    limited: Arc<AtomicBool>,
    /// The next answer about films is an error.
    stumbles: Arc<AtomicBool>,
}

fn hash(number: u32) -> String {
    format!("{number:040}")
}

impl Sites {
    fn note(&self, asked: String) {
        self.asked.lock().unwrap().push(asked);
    }

    fn take_asked(&self, site: &str) -> Vec<String> {
        let mut asked = std::mem::take(&mut *self.asked.lock().unwrap());
        asked.retain(|a| a.starts_with(site));
        asked
    }

    async fn serve(&self) -> String {
        let app = Router::new()
            .route("/api/v2/list_movies.json", get(yts))
            .route("/q.php", get(pirate_bay))
            .route("/api/get-torrents", get(eztv))
            .with_state(self.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        url
    }
}

/// Two films to a page, and no films past the end.
async fn yts(State(sites): State<Sites>, Query(params): Params) -> Result<Json<Value>, StatusCode> {
    if sites.stumbles.swap(false, Ordering::SeqCst) {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    let page: usize = params["page"].parse().unwrap();
    sites.note(format!("yts {page}"));
    let films = sites.films.lock().unwrap();
    let movies: Vec<Value> = films
        .chunks(2)
        .nth(page - 1)
        .unwrap_or_default()
        .iter()
        .map(|n| {
            json!({
                "imdb_code": format!("tt{n:07}"), "title": format!("Film {n}"), "year": 2001,
                "torrents": [{
                    "hash": hash(*n), "quality": "1080p", "type": "bluray", "video_codec": "x264",
                    "size_bytes": 1000, "seeds": 5,
                }],
            })
        })
        .collect();
    let data = if movies.is_empty() {
        json!({ "movie_count": films.len() })
    } else {
        json!({ "movies": movies })
    };
    Ok(Json(json!({ "status": "ok", "data": data })))
}

/// One page in one category, given again past the end.
async fn pirate_bay(
    State(sites): State<Sites>,
    Query(params): Params,
) -> Result<Json<Value>, (StatusCode, [(HeaderName, &'static str); 1])> {
    sites.note(format!("tpb {}", params["q"]));
    if sites.limited.load(Ordering::SeqCst) {
        return Err((StatusCode::TOO_MANY_REQUESTS, [(RETRY_AFTER, "2")]));
    }
    let row = if params["q"].starts_with("category:208:") {
        json!({
            "name": "Some.Show.S01E02.1080p.WEB.x264-GRP", "info_hash": hash(900),
            "seeders": "0", "size": "77", "imdb": "tt0000900",
        })
    } else {
        json!({ "name": "No results returned", "info_hash": "0".repeat(40), "imdb": null })
    };
    Ok(Json(json!([row])))
}

async fn eztv(State(sites): State<Sites>, Query(params): Params) -> Json<Value> {
    let page: u32 = params["page"].parse().unwrap();
    let show = params.get("imdb_id").map(String::as_str);
    sites.note(format!("eztv {} {page}", show.unwrap_or("new")));
    let torrent = |n: u32, episode: u32| {
        json!({
            "hash": hash(n), "title": format!("Some Show S01E{episode:02} EZTV"),
            "imdb_id": "0000900", "seeds": 3, "size_bytes": "88",
        })
    };
    Json(match (show, page) {
        (None, 1) => json!({ "torrents": [torrent(901, 3)] }),
        (Some("0000900"), 1) => {
            let all: Vec<Value> = (0..100).map(|n| torrent(1000 + n, 4)).collect();
            json!({ "torrents": all })
        }
        (Some("0000900"), 2) => json!({ "torrents": [torrent(1100, 5)] }),
        _ => json!({ "torrents_count": 0 }),
    })
}

async fn read(server: &TestServer, url: &str) {
    let addresses = CatalogAddresses {
        yts: url.to_string(),
        pirate_bay: url.to_string(),
        eztv: url.to_string(),
    };
    IndexCatalogsHandler::reading(
        server.pool.clone(),
        local_only_http_client(),
        addresses,
        Duration::ZERO,
    )
    .execute(Uuid::now_v7(), json!({}), CancellationToken::new())
    .await
    .unwrap();
}

async fn count(server: &TestServer, source: &str) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM torrent_hash_index WHERE source = $1")
        .bind(source)
        .fetch_one(&server.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn catalogues_are_read_whole_once_and_then_only_for_what_is_new() {
    let server = TestServer::start().await;
    let sites = Sites::default();
    *sites.films.lock().unwrap() = (1..=5).rev().collect();
    let url = sites.serve().await;

    read(&server, &url).await;
    assert_eq!(sites.take_asked(""), [""; 0], "nothing plays torrents");

    create_provider(&server.pool, "real_debrid").await;
    sites.stumbles.store(true, Ordering::SeqCst);
    read(&server, &url).await;
    assert_eq!(count(&server, "yts").await, 5);
    assert_eq!(count(&server, "tpb").await, 1);
    let films = hash_index::search_by_imdb(&server.pool, "tt0000003", None, None)
        .await
        .unwrap();
    assert_eq!(
        films[0].original_title,
        "Film 3 2001 1080p BluRay x264 AAC-YTS"
    );
    let hour_ago = time::OffsetDateTime::now_utc() - time::Duration::hours(1);
    let fresh = hash_index::search_since(&server.pool, hour_ago)
        .await
        .unwrap();
    assert!(fresh.is_empty(), "old torrents passed for new: {fresh:?}");
    sites.take_asked("");

    *sites.films.lock().unwrap() = (1..=8).rev().collect();
    read(&server, &url).await;
    assert_eq!(count(&server, "yts").await, 8);
    assert_eq!(sites.take_asked("yts"), ["yts 1", "yts 2", "yts 3"]);
    assert!(Covered::load(&server.pool).await.yts);
    server.cleanup().await;
}

#[tokio::test]
async fn lists_are_read_until_that_is_switched_off() {
    const SETTINGS: &str = "/api/v1/admin/debrid/hash-index/settings";
    let server = TestServer::start().await;
    let admin = server.admin_client();
    let sites = Sites::default();
    let url = sites.serve().await;
    create_provider(&server.pool, "real_debrid").await;

    let settings: Value = admin.get(SETTINGS).await.json();
    assert_eq!(settings, json!({ "public_lists": true }));
    for on in [false, true] {
        let body = json!({ "public_lists": on });
        let saved = admin.put_json(SETTINGS, &body).await;
        saved.assert_ok();
        let shown: Value = admin.get(SETTINGS).await.json();
        assert_eq!(shown, body);
        read(&server, &url).await;
        assert_eq!(!sites.take_asked("").is_empty(), on, "on: {on}");
    }
    server.cleanup().await;
}

#[tokio::test]
async fn every_show_in_the_index_is_looked_up_whole() {
    let server = TestServer::start().await;
    let sites = Sites::default();
    let url = sites.serve().await;
    create_provider(&server.pool, "torrent").await;

    // The other sites are read at the same time, so the first run may miss their shows.
    read(&server, &url).await;
    assert_eq!(count(&server, "eztv").await, 102);
    let asked = sites.take_asked("eztv 0000900");
    assert_eq!(asked, ["eztv 0000900 1", "eztv 0000900 2"]);

    read(&server, &url).await;
    assert_eq!(sites.take_asked("eztv"), ["eztv new 1"]);
    let all = Covered {
        yts: false,
        eztv: true,
    };
    assert_eq!(Covered::load(&server.pool).await, all);
    server.cleanup().await;
}

#[tokio::test]
async fn a_site_that_wants_fewer_requests_is_left_alone_for_as_long_as_it_says() {
    let server = TestServer::start().await;
    let sites = Sites::default();
    sites.limited.store(true, Ordering::SeqCst);
    let url = sites.serve().await;
    create_provider(&server.pool, "real_debrid").await;

    read(&server, &url).await;
    assert_eq!(sites.take_asked("tpb").len(), 1);

    sites.limited.store(false, Ordering::SeqCst);
    read(&server, &url).await;
    assert_eq!(sites.take_asked("tpb"), [""; 0], "it said to wait");

    tokio::time::sleep(Duration::from_secs(2)).await;
    read(&server, &url).await;
    assert_eq!(count(&server, "tpb").await, 1);
    server.cleanup().await;
}
