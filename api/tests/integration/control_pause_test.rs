//! Pausing downloads: the global pause (for a while or until resumed) and per-download
//! pause/resume. New grabs queue in kobload while paused; downloads
//! already at a client are paused there (natively for Transmission, SABnzbd and the usenet
//! engine; debrid downloads by not being fetched); every change is an event on the download.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tokio::net::TcpListener;
use usenet_proto::JobState;
use uuid::Uuid;

use crate::common::sab::SabFixture;
use crate::common::usenet_jobs::EngineFixture;
use crate::common::{TestServer, TestServerOptions};
use kobload_api::download_clients::{
    DownloadClientCapabilities, DownloadClientError, DownloadClientHandler, DownloadClientResolver,
    NewDownload, PollResult,
};
use kobload_api::repositories::downloads as downloads_repo;
use kobload_api::types::{DownloadClientConfig, TestConnectionResult};

#[derive(Default)]
struct Recorder {
    added: Mutex<Vec<String>>,
    polled: Mutex<Vec<String>>,
    paused: Mutex<Vec<(String, bool)>>,
}

#[async_trait]
impl DownloadClientHandler for Recorder {
    fn client_type(&self) -> &'static str {
        "debrid"
    }

    fn capabilities(&self) -> DownloadClientCapabilities {
        DownloadClientCapabilities {
            supports_add_url: true,
            supports_add_bytes: false,
        }
    }

    async fn add_url(
        &self,
        _: &reqwest::Client,
        _: &DownloadClientConfig,
        url: &str,
        _: &NewDownload<'_>,
    ) -> Result<String, DownloadClientError> {
        let mut added = self.added.lock().unwrap();
        added.push(url.to_string());
        Ok(format!("ext-{}", added.len()))
    }

    async fn add_bytes(
        &self,
        _: &reqwest::Client,
        _: &DownloadClientConfig,
        _: &[u8],
        _: &NewDownload<'_>,
    ) -> Result<String, DownloadClientError> {
        Err(DownloadClientError::UnsupportedClient)
    }

    async fn poll(
        &self,
        _: &reqwest::Client,
        _: &DownloadClientConfig,
        external_id: &str,
    ) -> Result<PollResult, DownloadClientError> {
        self.polled.lock().unwrap().push(external_id.to_string());
        Ok(PollResult::downloading(Some(0.5)))
    }

    async fn remove(
        &self,
        _: &reqwest::Client,
        _: &DownloadClientConfig,
        _: &str,
        _: bool,
    ) -> Result<(), DownloadClientError> {
        Ok(())
    }

    async fn set_paused(
        &self,
        _: &reqwest::Client,
        _: &DownloadClientConfig,
        external_id: &str,
        paused: bool,
    ) -> Result<(), DownloadClientError> {
        self.paused
            .lock()
            .unwrap()
            .push((external_id.to_string(), paused));
        Ok(())
    }

    async fn test_connection(
        &self,
        _: &reqwest::Client,
        _: &DownloadClientConfig,
    ) -> TestConnectionResult {
        TestConnectionResult {
            success: true,
            message: String::new(),
        }
    }
}

struct Resolver(Arc<Recorder>);

impl DownloadClientResolver for Resolver {
    fn get(&self, _: &str) -> Option<Arc<dyn DownloadClientHandler>> {
        Some(self.0.clone())
    }
}

struct Fx {
    server: TestServer,
    client: Arc<Recorder>,
}

impl Fx {
    async fn start() -> Self {
        let client = Arc::new(Recorder::default());
        let server = TestServer::start_with_options(TestServerOptions {
            download_clients: Arc::new(Resolver(client.clone())),
            ..TestServerOptions::default()
        })
        .await;
        sqlx::query(
            "INSERT INTO download_clients (id, name, client_type, protocol, base_url, enabled, is_default)
             VALUES ($1, 'Debrid', 'debrid', 'torrent', '', true, true)",
        )
        .bind(Uuid::now_v7())
        .execute(&server.pool)
        .await
        .unwrap();
        Self { server, client }
    }

    async fn grab(&self, n: u8) -> Uuid {
        let resp = self
            .server
            .admin_client()
            .post_json(
                "/api/v1/downloads",
                &json!({
                    "source": "test",
                    "protocol": "torrent",
                    "name": format!("Show.S01E0{n}.1080p.WEB-DL-GRP"),
                    "download_url": format!("magnet:?xt=urn:btih:{}", format!("{n}").repeat(40)),
                    "callback_url": "",
                    "metadata": {},
                }),
            )
            .await;
        assert_eq!(resp.status, 200, "{}", resp.text());
        resp.json::<Value>()["id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap()
    }

    async fn post(&self, path: &str, body: Value) -> Value {
        let resp = self.server.admin_client().post_json(path, &body).await;
        assert_eq!(resp.status, 200, "{path}: {}", resp.text());
        resp.json()
    }

    async fn poll(&self) {
        kobload_api::polling::poll_once(&self.server.app_state).await;
    }

    fn added(&self) -> usize {
        self.client.added.lock().unwrap().len()
    }

    fn paused(&self) -> Vec<(String, bool)> {
        self.client.paused.lock().unwrap().clone()
    }

    fn polled(&self) -> Vec<String> {
        std::mem::take(&mut *self.client.polled.lock().unwrap())
    }

    async fn status(&self, id: Uuid) -> String {
        status(&self.server.pool, id).await
    }

    async fn events(&self, id: Uuid) -> Vec<String> {
        events(&self.server.pool, id).await
    }

    async fn pause_state(&self) -> Value {
        let resp = self
            .server
            .admin_client()
            .get("/api/v1/downloads/pause")
            .await;
        assert_eq!(resp.status, 200, "{}", resp.text());
        resp.json()
    }
}

async fn status(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT status FROM downloads WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn events(pool: &sqlx::PgPool, id: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT event_type FROM download_events
         WHERE download_id = $1 AND event_type IN ('paused', 'resumed') ORDER BY created_at",
    )
    .bind(id)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn rfc3339(at: OffsetDateTime) -> String {
    at.format(&Rfc3339).unwrap()
}

#[tokio::test]
async fn the_pause_routes_need_a_token_and_reject_a_time_already_past() {
    let fx = Fx::start().await;
    let anon = fx.server.anon_client();
    assert_eq!(anon.get("/api/v1/downloads/pause").await.status, 401);
    for path in [
        "/api/v1/downloads/pause",
        "/api/v1/downloads/resume",
        &format!("/api/v1/downloads/{}/pause", Uuid::now_v7()),
        &format!("/api/v1/downloads/{}/resume", Uuid::now_v7()),
    ] {
        assert_eq!(anon.post_json(path, &json!({})).await.status, 401, "{path}");
    }
    let past = rfc3339(OffsetDateTime::now_utc() - time::Duration::minutes(1));
    let resp = fx
        .server
        .admin_client()
        .post_json("/api/v1/downloads/pause", &json!({ "until": past }))
        .await;
    assert_eq!(resp.status, 400, "{}", resp.text());
    let resp = fx
        .server
        .admin_client()
        .post_json(
            &format!("/api/v1/downloads/{}/pause", Uuid::now_v7()),
            &json!({}),
        )
        .await;
    assert_eq!(resp.status, 404);
    assert_eq!(fx.pause_state().await, json!({ "paused": false }));
    fx.server.cleanup().await;
}

#[tokio::test]
async fn a_global_pause_queues_new_grabs_and_pauses_running_ones_until_resumed() {
    let fx = Fx::start().await;
    let running = fx.grab(1).await;
    assert_eq!(fx.added(), 1);

    let until = OffsetDateTime::now_utc() + time::Duration::hours(1);
    let state = fx
        .post(
            "/api/v1/downloads/pause",
            json!({ "until": rfc3339(until) }),
        )
        .await;
    assert_eq!(state["paused"], true);
    let shown = OffsetDateTime::parse(state["until"].as_str().unwrap(), &Rfc3339).unwrap();
    assert!((shown - until).abs() < time::Duration::seconds(1));
    assert_eq!(
        fx.paused(),
        vec![("ext-1".to_string(), true)],
        "paused at the client"
    );
    assert_eq!(fx.events(running).await, ["paused"]);

    let queued = fx.grab(2).await;
    assert_eq!(fx.added(), 1, "a new grab waits in kobload");
    assert_eq!(fx.status(queued).await, "pending_retry");
    assert_eq!(fx.events(queued).await, ["paused"]);

    fx.polled();
    fx.poll().await;
    assert!(fx.polled().is_empty(), "paused downloads are not fetched");
    assert_eq!(fx.added(), 1);
    assert_eq!(fx.paused().len(), 1, "applied once");
    assert_eq!(fx.pause_state().await["paused"], true);

    let state = fx.post("/api/v1/downloads/resume", json!({})).await;
    assert_eq!(state, json!({ "paused": false }));
    assert_eq!(fx.paused().last(), Some(&("ext-1".to_string(), false)));
    fx.poll().await;
    assert_eq!(fx.added(), 2, "the queued grab is sent");
    assert_eq!(fx.status(queued).await, "downloading");
    assert_eq!(fx.events(running).await, ["paused", "resumed"]);
    assert_eq!(fx.events(queued).await, ["paused", "resumed"]);
    fx.server.cleanup().await;
}

#[tokio::test]
async fn a_pause_with_a_time_resumes_by_itself_when_the_time_passes() {
    let fx = Fx::start().await;
    let id = fx.grab(1).await;
    fx.post("/api/v1/downloads/pause", json!({})).await;
    assert_eq!(fx.paused(), vec![("ext-1".to_string(), true)]);
    assert!(
        fx.pause_state().await.get("until").is_none(),
        "until I resume"
    );

    let past = rfc3339(OffsetDateTime::now_utc() - time::Duration::seconds(5));
    sqlx::query("UPDATE app_settings SET value = jsonb_set(value, '{until}', to_jsonb($1::text)) WHERE key = 'downloads_pause'")
        .bind(past)
        .execute(&fx.server.pool)
        .await
        .unwrap();
    fx.poll().await;
    assert_eq!(fx.paused().last(), Some(&("ext-1".to_string(), false)));
    assert_eq!(fx.pause_state().await, json!({ "paused": false }));
    assert_eq!(fx.events(id).await, ["paused", "resumed"]);
    fx.server.cleanup().await;
}

async fn pill_of(fx: &Fx, id: Uuid) -> (String, String) {
    let client = fx.server.admin_client();
    let list: Value = client.get("/api/v1/downloads").await.json();
    let listed = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id.to_string())
        .map(|i| i["pill"]["label"].as_str().unwrap().to_string())
        .unwrap();
    let detail: Value = client.get(&format!("/api/v1/downloads/{id}")).await.json();
    (
        listed,
        detail["pill"]["label"].as_str().unwrap().to_string(),
    )
}

async fn overview_paused(fx: &Fx) -> Value {
    let resp = fx.server.admin_client().get("/api/v1/overview").await;
    assert_eq!(resp.status, 200, "{}", resp.text());
    resp.json::<Value>()["paused"].clone()
}

#[tokio::test]
async fn the_lists_and_home_show_a_global_pause() {
    let fx = Fx::start().await;
    let running = fx.grab(1).await;
    assert_eq!(overview_paused(&fx).await, Value::Null);

    fx.post("/api/v1/downloads/pause", json!({})).await;
    let held = fx.grab(2).await;
    let paused = ("Paused".to_string(), "Paused".to_string());
    assert_eq!(pill_of(&fx, running).await, paused, "running when paused");
    assert_eq!(pill_of(&fx, held).await, paused, "held back at the grab");
    assert_eq!(overview_paused(&fx).await, json!({ "paused": true }));

    fx.post("/api/v1/downloads/resume", json!({})).await;
    fx.poll().await;
    assert_ne!(pill_of(&fx, running).await.0, "Paused");
    assert_ne!(pill_of(&fx, held).await.0, "Paused");
    assert_eq!(overview_paused(&fx).await, Value::Null);
    fx.server.cleanup().await;
}

#[tokio::test]
async fn one_download_pauses_and_resumes_on_its_own_and_through_a_global_pause() {
    let fx = Fx::start().await;
    let one = fx.grab(1).await;
    let two = fx.grab(2).await;

    fx.post(&format!("/api/v1/downloads/{one}/pause"), json!({}))
        .await;
    assert_eq!(fx.paused(), vec![("ext-1".to_string(), true)]);
    fx.polled();
    fx.poll().await;
    assert_eq!(fx.polled(), vec!["ext-2".to_string()]);

    fx.post("/api/v1/downloads/pause", json!({})).await;
    assert_eq!(fx.paused().last(), Some(&("ext-2".to_string(), true)));
    fx.post(&format!("/api/v1/downloads/{two}/resume"), json!({}))
        .await;
    assert_eq!(
        fx.paused().last(),
        Some(&("ext-2".to_string(), false)),
        "resumed on its own while everything else stays paused"
    );
    fx.poll().await;
    assert_eq!(fx.polled(), vec!["ext-2".to_string()]);

    fx.post("/api/v1/downloads/resume", json!({})).await;
    fx.poll().await;
    assert_eq!(
        fx.polled(),
        vec!["ext-2".to_string()],
        "a download paused on its own stays paused after a global resume"
    );
    fx.post(&format!("/api/v1/downloads/{one}/resume"), json!({}))
        .await;
    assert_eq!(fx.paused().last(), Some(&("ext-1".to_string(), false)));
    assert_eq!(fx.events(one).await, ["paused", "resumed"]);
    assert_eq!(fx.events(two).await, ["paused", "resumed"]);

    sqlx::query("UPDATE downloads SET status = 'completed' WHERE id = $1")
        .bind(one)
        .execute(&fx.server.pool)
        .await
        .unwrap();
    let resp = fx
        .server
        .admin_client()
        .post_json(&format!("/api/v1/downloads/{one}/pause"), &json!({}))
        .await;
    assert_eq!(resp.status, 409, "a finished download has nothing to pause");
    fx.server.cleanup().await;
}

#[tokio::test]
async fn the_usenet_engine_pauses_and_resumes_the_job() {
    let fx = EngineFixture::start().await;
    let client = fx.add_usenet_client(true).await;
    let id = fx.in_flight(client, "g-pause", "g-pause-job").await;
    fx.seed_job("g-pause-job", JobState::Downloading);
    let admin = fx.server.admin_client();

    let resp = admin
        .post_json(&format!("/api/v1/downloads/{id}/pause"), &json!({}))
        .await;
    assert_eq!(resp.status, 200, "{}", resp.text());
    assert_eq!(
        fx.engine.jobs.lock().unwrap()["g-pause-job"].state,
        JobState::Paused
    );
    fx.poll().await;
    assert_eq!(
        status(&fx.server.pool, id).await,
        "downloading",
        "a paused job stays"
    );

    admin
        .post_json(&format!("/api/v1/downloads/{id}/resume"), &json!({}))
        .await
        .assert_ok();
    assert_eq!(
        fx.engine.jobs.lock().unwrap()["g-pause-job"].state,
        JobState::Queued
    );
    assert_eq!(events(&fx.server.pool, id).await, ["paused", "resumed"]);
    fx.cleanup().await;
}

#[tokio::test]
async fn sabnzbd_pauses_and_resumes_the_job() {
    let fx = SabFixture::start(true).await;
    let id = fx.download("nzo_a,nzo_b", "downloading", json!({})).await;
    let admin = fx.server.admin_client();
    admin
        .post_json(&format!("/api/v1/downloads/{id}/pause"), &json!({}))
        .await
        .assert_ok();
    admin
        .post_json(&format!("/api/v1/downloads/{id}/resume"), &json!({}))
        .await
        .assert_ok();
    assert_eq!(
        fx.sab.queue_calls.lock().unwrap().clone(),
        [
            ("pause".to_string(), "nzo_a".to_string()),
            ("pause".to_string(), "nzo_b".to_string()),
            ("resume".to_string(), "nzo_a".to_string()),
            ("resume".to_string(), "nzo_b".to_string()),
        ]
    );
    assert_eq!(events(&fx.server.pool, id).await, ["paused", "resumed"]);
    fx.cleanup().await;
}

#[derive(Default)]
struct MockTransmission {
    calls: Mutex<Vec<(String, Value)>>,
}

async fn transmission_rpc(
    State(mock): State<Arc<MockTransmission>>,
    Json(body): Json<HashMap<String, Value>>,
) -> Json<Value> {
    let method = body["method"].as_str().unwrap_or_default().to_string();
    let ids = body
        .get("arguments")
        .and_then(|a| a.get("ids"))
        .cloned()
        .unwrap_or(Value::Null);
    mock.calls.lock().unwrap().push((method, ids));
    Json(json!({ "result": "success", "arguments": {} }))
}

#[tokio::test]
async fn transmission_stops_and_starts_the_torrent() {
    let mock = Arc::new(MockTransmission::default());
    let app = Router::new()
        .route("/transmission/rpc", post(transmission_rpc))
        .with_state(mock.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.ok() });

    let server = TestServer::start().await;
    let client_id: Uuid = sqlx::query_scalar(
        "INSERT INTO download_clients (id, name, client_type, protocol, base_url, enabled, is_default)
         VALUES ($1, 'Transmission', 'transmission', 'torrent', $2, true, true) RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(&url)
    .fetch_one(&server.pool)
    .await
    .unwrap();
    let id = downloads_repo::create_download(
        &server.pool,
        downloads_repo::DownloadInput {
            source: "test".to_string(),
            protocol: "torrent".to_string(),
            name: "Film.2026.1080p.WEB-DL-GRP".to_string(),
            download_url: "magnet:?xt=urn:btih:abc".to_string(),
            download_client_id: client_id,
            external_id: Some("abc".to_string()),
            callback_url: Some(String::new()),
            metadata: Some(json!({})),
            status: "downloading".to_string(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let admin = server.admin_client();
    admin
        .post_json(&format!("/api/v1/downloads/{id}/pause"), &json!({}))
        .await
        .assert_ok();
    admin
        .post_json(&format!("/api/v1/downloads/{id}/resume"), &json!({}))
        .await
        .assert_ok();
    assert_eq!(
        mock.calls.lock().unwrap().clone(),
        [
            ("torrent-stop".to_string(), json!(["abc"])),
            ("torrent-start".to_string(), json!(["abc"])),
        ]
    );
    assert_eq!(events(&server.pool, id).await, ["paused", "resumed"]);
    server.cleanup().await;
}

#[tokio::test]
async fn a_grab_removed_while_paused_never_starts() {
    let fx = Fx::start().await;
    fx.post("/api/v1/downloads/pause", json!({})).await;
    let cancelled = fx.grab(1).await;
    let removed = fx.grab(2).await;
    let cleared = fx.grab(3).await;

    let admin = fx.server.admin_client();
    for path in [
        format!("/api/v1/downloads/{cancelled}?cancel=true"),
        format!("/api/v1/downloads/{removed}"),
    ] {
        assert_eq!(admin.delete(&path).await.status, 204, "{path}");
    }
    assert_eq!(admin.delete("/api/v1/downloads").await.status, 200);

    fx.post("/api/v1/downloads/resume", json!({})).await;
    fx.poll().await;

    assert_eq!(fx.added(), 0, "nothing removed is sent to the client");
    for (how, id) in [
        ("cancelled", cancelled),
        ("removed", removed),
        ("cleared", cleared),
    ] {
        assert_eq!(fx.status(id).await, "cancelled", "{how}");
    }
    fx.grab(1).await;
    assert_eq!(fx.added(), 1, "the same release can be asked for again");
    fx.server.cleanup().await;
}

#[tokio::test]
async fn a_grab_removed_while_its_retry_is_being_sent_stays_removed() {
    let fx = Fx::start().await;
    fx.post("/api/v1/downloads/pause", json!({})).await;
    let id = fx.grab(1).await;
    let resp = fx
        .server
        .admin_client()
        .delete(&format!("/api/v1/downloads/{id}?cancel=true"))
        .await;
    assert_eq!(resp.status, 204);

    let _ = downloads_repo::mark_submission_success(&fx.server.pool, id, "ext-late").await;

    assert_eq!(fx.status(id).await, "cancelled");
    fx.server.cleanup().await;
}
