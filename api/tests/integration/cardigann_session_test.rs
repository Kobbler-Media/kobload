//! A site that wants a login or a browser check first, from its saved settings to the torrent file.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use base64::Engine as _;
use serde_json::{Value, json};
use uuid::Uuid;

use kobload_api::indexers::DefaultIndexerResolver;
use kobload_api::indexers::cardigann_sites::SolverSettings;
use kobload_api::repositories::clients as clients_repo;
use kobload_api::services::downloads::{
    DownloadServiceContext, DownloadSubmission, DownloadUrlContext, submit_download,
};

use crate::common::transmission::MockTransmission;
use crate::common::{TestServer, TestServerOptions};

const SOLVER: &str = "/api/v1/admin/solver";
const ROWS: &str = r#"<table><tr><td><a href="/get/1">Night Train</a></td></tr></table>"#;

const MEMBERS: &str = r#"
id: site
name: Site
type: private
links: [SITE/]
settings: [{name: username, type: text}, {name: password, type: password}]
login:
  path: login
  method: post
  inputs: {user: "{{ .Config.username }}", pass: "{{ .Config.password }}"}
  error: [{selector: .error}]
download: {method: post}
search:
  path: browse
  headers: {X-Reader: ["{{ .Config.username }}"]}
  rows: {selector: tr}
  fields:
    title: {selector: a}
    download: {selector: a, attribute: href}
"#;

const GUARDED: &str = r#"
id: site
name: Site
type: public
links: [SITE/]
search:
  path: browse
  rows: {selector: tr}
  fields:
    title: {selector: a}
    download: {selector: a, attribute: href}
"#;

async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

fn holds(headers: &HeaderMap, name: header::HeaderName, value: &str) -> bool {
    headers.get(name).is_some_and(|v| v == value)
}

/// Its torrent is unavailable the first time it is asked for.
async fn members_site() -> String {
    async fn login(body: String) -> Response {
        if body == "user=ann&pass=secret" {
            let to = [
                (header::SET_COOKIE, "uid=7; Path=/"),
                (header::LOCATION, "/browse"),
            ];
            (StatusCode::FOUND, to).into_response()
        } else {
            r#"<p class="error">Wrong password</p>"#.into_response()
        }
    }
    let asked = Arc::new(AtomicUsize::new(0));
    let members = |body: &'static str, status: StatusCode, headers: HeaderMap| {
        let reader = headers.get("x-reader").is_some_and(|v| v == "ann");
        if reader && holds(&headers, header::COOKIE, "uid=7") {
            (status, body)
        } else {
            (StatusCode::FORBIDDEN, "")
        }
    };
    let torrent = move |headers: HeaderMap| async move {
        let first = asked.fetch_add(1, Ordering::Relaxed) == 0;
        let status = if first {
            StatusCode::SERVICE_UNAVAILABLE
        } else {
            StatusCode::OK
        };
        members("torrent", status, headers)
    };
    let browse = move |headers: HeaderMap| async move { members(ROWS, StatusCode::OK, headers) };
    let app = Router::new()
        .route("/login", post(login))
        .route("/browse", get(browse))
        .route("/get/1", post(torrent));
    serve(app).await
}

async fn server_knowing(yaml: &str, site: &str) -> TestServer {
    let definitions = kobload_api::indexers::cardigann::DefinitionCache::default();
    let def = cardigann::load_definition(&yaml.replace("SITE", site)).unwrap();
    definitions.insert("site".to_string(), def.clone());
    let server = TestServer::start_with_options(TestServerOptions {
        indexers: Arc::new(DefaultIndexerResolver::new(definitions)),
        ..Default::default()
    })
    .await;
    server.app_state.definitions.insert("site".to_string(), def);
    server
}

async fn saved(server: &TestServer, site: &str, settings: Value) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO indexer_sources (id, name, handler_type, handler_config)
         VALUES ($1, 'Site', 'cardigann', $2)",
    )
    .bind(id)
    .bind(json!({ "definition": "site", "sitelink": site, "settings": settings }))
    .execute(&server.pool)
    .await
    .unwrap();
    id
}

async fn check(server: &TestServer, id: Uuid) -> Value {
    let body = json!({ "kind": "torrent_site", "existing_id": id,
        "fields": { "definition": "site" } });
    let resp = server
        .admin_client()
        .post_json("/api/v1/connect/check", &body)
        .await;
    resp.assert_ok();
    resp.json()
}

#[tokio::test]
async fn a_private_sites_torrent_is_fetched_with_the_session_that_signed_in() {
    let site = members_site().await;
    let server = server_knowing(MEMBERS, &site).await;
    let transmission = MockTransmission::start(&[("Film.mkv", 700_000)]).await;
    clients_repo::create_client(
        &server.pool,
        clients_repo::DownloadClientInput {
            name: "Transmission".to_string(),
            client_type: "transmission".to_string(),
            protocol: "torrent".to_string(),
            base_url: transmission.url.clone(),
            is_default: true,
            enabled: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let source = saved(
        &server,
        &site,
        json!({ "username": "ann", "password": "secret" }),
    )
    .await;

    let state = &server.app_state;
    let ctx = DownloadServiceContext {
        pool: &state.pool,
        http_client: &state.http_client,
        download_events: &state.download_events,
        download_clients: state.download_clients.as_ref(),
        indexers: state.indexers.as_ref(),
    };
    // As a watch submits it: without a context of its own.
    let context = DownloadUrlContext {
        origin: kobload_api::redirect_guard::Origin::indexer(Some(&site)),
        ..Default::default()
    };
    let submission = DownloadSubmission {
        source: "watch".to_string(),
        protocol: "torrent".to_string(),
        name: "Night Train".to_string(),
        download_url: format!("{site}/get/1"),
        download_client_id: None,
        callback_url: Some(String::new()),
        auth_token: None,
        metadata: json!({}),
        release_payload: Some(json!({ "indexer_source_id": source })),
        api_key_id: None,
        url_context: context,
        indexer_source_id: Some(source),
        quality_profile_id: None,
        media_kind: None,
        skip_duplicate_url: false,
    };
    let outcome = submit_download(&ctx, submission).await.unwrap();
    let error: String = sqlx::query_scalar("SELECT submission_error FROM downloads WHERE id = $1")
        .bind(outcome.id)
        .fetch_one(&server.pool)
        .await
        .unwrap();
    assert!(error.contains("503"), "signed in, but {error}");

    sqlx::query("UPDATE downloads SET submission_last_attempt_at = NULL")
        .execute(&server.pool)
        .await
        .unwrap();
    kobload_api::polling::poll_once(state).await;
    let added = transmission.calls_to("torrent-add");
    let torrent = base64::engine::general_purpose::STANDARD.encode("torrent");
    assert_eq!(added.len(), 1);
    assert_eq!(added[0]["metainfo"], torrent);
    server.cleanup().await;
}

#[tokio::test]
async fn a_refused_login_is_marked_as_one() {
    let site = members_site().await;
    let server = server_knowing(MEMBERS, &site).await;
    let source = saved(
        &server,
        &site,
        json!({ "username": "ann", "password": "guess" }),
    )
    .await;
    let row = kobload_api::repositories::watch::get_indexer_source_by_id(&server.pool, source)
        .await
        .unwrap()
        .unwrap();
    let state = &server.app_state;
    let ctx = kobload_api::indexers::IndexerContext::new(&state.pool, &state.http_client);
    let handler = state.indexers.get("cardigann").unwrap();
    let error = handler.rss(&ctx, &row).await.unwrap_err();
    assert!(error.auth_failed, "{error}");
    assert!(error.to_string().contains("Wrong password"), "{error}");

    let result = check(&server, source).await;
    assert_eq!(result["ok"], false);
    assert!(result.to_string().contains("Wrong password"), "{result}");
    server.cleanup().await;
}

#[tokio::test]
async fn a_solver_from_the_environment_holds_until_settings_say_otherwise() {
    let server = TestServer::start().await;
    let admin = server.admin_client();
    let start = |address: &'static str| SolverSettings::start_with(&server.pool, address);

    start(" ").await.unwrap();
    let shown: Value = admin.get(SOLVER).await.json();
    assert_eq!(shown["address"], Value::Null);
    start("http://byparr:8191").await.unwrap();
    let shown: Value = admin.get(SOLVER).await.json();
    assert_eq!(shown["address"], "http://byparr:8191");

    let removed = admin.put_json(SOLVER, &json!({ "address": null })).await;
    removed.assert_ok();
    start("http://byparr:8191").await.unwrap();
    let shown: Value = admin.get(SOLVER).await.json();
    assert_eq!(shown["address"], Value::Null, "removed stays removed");
    server.cleanup().await;
}

#[tokio::test]
async fn a_solver_gets_past_a_browser_check() {
    let site = serve(Router::new().route(
        "/browse",
        get(|headers: HeaderMap| async move {
            let passed = holds(&headers, header::COOKIE, "cf_clearance=ok")
                && holds(&headers, header::USER_AGENT, "Browser/1");
            if passed {
                ROWS.into_response()
            } else {
                (StatusCode::FORBIDDEN, [("cf-mitigated", "challenge")]).into_response()
            }
        }),
    ))
    .await;
    let solver = serve(Router::new().route(
        "/v1",
        post(|| async {
            axum::Json(json!({ "status": "ok", "message": "", "solution": {
                "status": 200, "response": "", "userAgent": "Browser/1",
                "cookies": [{ "name": "cf_clearance", "value": "ok" }] } }))
        }),
    ))
    .await;
    let server = server_knowing(GUARDED, &site).await;
    let admin = server.admin_client();
    let source = saved(&server, &site, json!({})).await;

    let blocked = check(&server, source).await;
    assert_eq!(blocked["ok"], false);
    assert!(blocked.to_string().contains("solver"), "{blocked}");
    let test = format!("{SOLVER}/test");
    let unset: Value = admin.post_json(&test, &json!({})).await.json();
    assert_eq!(unset["success"], false, "{unset}");

    for (address, status) in [
        ("byparr:8191", StatusCode::BAD_REQUEST),
        (solver.as_str(), StatusCode::OK),
    ] {
        let resp = admin.put_json(SOLVER, &json!({ "address": address })).await;
        assert_eq!(resp.status, status, "{address}");
    }
    let shown: Value = admin.get(SOLVER).await.json();
    assert_eq!(shown["address"], solver);
    let tested: Value = admin.post_json(&test, &json!({})).await.json();
    assert_eq!(tested["success"], true, "{tested}");
    let passed = check(&server, source).await;
    assert_eq!(passed["ok"], true, "{passed}");

    let resp = admin.put_json(SOLVER, &json!({ "address": " " })).await;
    let cleared: Value = resp.json();
    assert_eq!(cleared["address"], Value::Null);
    server.cleanup().await;
}
