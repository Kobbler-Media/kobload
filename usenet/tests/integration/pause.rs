use std::time::Duration;

use axum::http::StatusCode;
use kob_usenet::vendor::testkit::LoopbackServer;
use kob_usenet::{Engine, EngineConfig, JobSpec, ServerConfig};
use kobload_usenet::{AppState, router};
use usenet_proto::{JobState, JobStatus, Purpose};

use crate::support::{
    CONTROL, Fixture, Harness, SECRET, collect, json, output, quick_retries, server, token,
};

const QUIET: Duration = Duration::from_millis(400);

impl Harness {
    async fn pause(&self, uri: &str) -> StatusCode {
        self.control("POST", uri, None).await.status()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_paused_job_takes_no_new_segments_and_finishes_once_resumed() {
    let fixture = Fixture::feature();
    let nntp = LoopbackServer::start(fixture.articles()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let harness = Harness::new(dir.path(), &nntp).await;
    let (arrived, release) = nntp.hold_article(fixture.message_id(0, 30));

    harness.add_job("dl-pause", &fixture).await;
    arrived.await.unwrap();
    let response = harness
        .control("POST", "/v1/jobs/dl-pause/pause", None)
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let paused: JobStatus = json(response).await;
    assert_eq!(paused.state, JobState::Paused);

    drop(release);
    // Requests the client had already queued on a connection still go out.
    tokio::time::sleep(QUIET).await;
    let asked = nntp.body_commands();
    tokio::time::sleep(QUIET).await;
    assert_eq!(
        nntp.body_commands(),
        asked,
        "no segment requested while paused"
    );
    let still = harness.job("dl-pause").await;
    assert_eq!(still.state, JobState::Paused);
    assert!(still.progress < 1.0, "{still:?}");

    assert_eq!(
        harness.pause("/v1/jobs/dl-pause/resume").await,
        StatusCode::OK
    );
    let done = harness.finished("dl-pause").await;
    assert_eq!(done.state, JobState::Completed, "{done:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pausing_every_job_holds_new_jobs_too_and_resuming_starts_them() {
    let fixture = Fixture::feature();
    let nntp = LoopbackServer::start(fixture.articles()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let harness = Harness::new(dir.path(), &nntp).await;

    assert_eq!(
        harness.pause("/v1/jobs/pause").await,
        StatusCode::NO_CONTENT
    );
    let added = harness.add_job("dl-held", &fixture).await;
    assert_eq!(added.state, JobState::Paused);
    tokio::time::sleep(QUIET).await;
    assert_eq!(nntp.body_commands(), 0, "a job added while paused waits");

    assert_eq!(
        harness.pause("/v1/jobs/resume").await,
        StatusCode::NO_CONTENT
    );
    let done = harness.finished("dl-held").await;
    assert_eq!(done.state, JobState::Completed, "{done:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pause_and_resume_answer_unknown_jobs_with_not_found() {
    let fixture = Fixture::feature();
    let nntp = LoopbackServer::start(fixture.articles()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let harness = Harness::new(dir.path(), &nntp).await;
    for uri in ["/v1/jobs/nope/pause", "/v1/jobs/nope/resume"] {
        assert_eq!(harness.pause(uri).await, StatusCode::NOT_FOUND, "{uri}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn streams_play_while_every_job_is_paused() {
    let fixture = Fixture::feature();
    let nntp = LoopbackServer::start(fixture.articles()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let harness = Harness::new(dir.path(), &nntp).await;
    assert_eq!(
        harness.pause("/v1/jobs/pause").await,
        StatusCode::NO_CONTENT
    );

    let release = harness.import(&fixture, "idx:paused").await;
    let index = output(&release, "Feature.2026.mkv");
    let token = token(&release.release_key, index, Purpose::Play);
    let response = harness.stream("GET", &token, Some("bytes=0-99")).await;
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    let (body, error) = collect(response).await;
    assert_eq!(error, None);
    assert_eq!(body, fixture.data(0)[..100]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_paused_job_stays_paused_across_a_restart() {
    let fixture = Fixture::feature();
    let nntp = LoopbackServer::start(fixture.articles()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let config = || {
        let mut config = EngineConfig::new(dir.path().to_path_buf(), vec![server("a", &nntp)]);
        config.download = quick_retries(1);
        config
    };
    let (arrived, release) = nntp.hold_article(fixture.message_id(0, 20));
    {
        let engine = Engine::new(config()).await.unwrap();
        engine
            .add_job(JobSpec {
                id: "dl-restart".to_owned(),
                name: "Feature.2026.1080p".to_owned(),
                category: "kobload".to_owned(),
                nzb: fixture.nzb(),
                password: None,
                dest_dir: dir.path().join("downloads"),
            })
            .await
            .unwrap();
        arrived.await.unwrap();
        engine.pause_job("dl-restart").await.unwrap();
    }
    drop(release);
    // The server counts what the first engine had pipelined behind the held article only now.
    tokio::time::sleep(QUIET).await;

    let asked = nntp.body_commands();
    let engine = Engine::new(config()).await.unwrap();
    tokio::time::sleep(QUIET).await;
    assert_eq!(
        nntp.body_commands(),
        asked,
        "a paused job does not resume on its own"
    );
    assert_eq!(
        engine.job("dl-restart").unwrap().state,
        kob_usenet::JobState::Paused
    );
    engine.resume_job("dl-restart").await.unwrap();
    tokio::time::timeout(Duration::from_secs(30), async {
        while engine.job("dl-restart").unwrap().state != kob_usenet::JobState::Completed {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the resumed job completes");
}

impl Harness {
    async fn with_connections(
        dir: &std::path::Path,
        nntp: &LoopbackServer,
        connections: usize,
    ) -> Self {
        let mut config = EngineConfig::new(
            dir.join("engine"),
            vec![ServerConfig {
                connections,
                ..server("a", nntp)
            }],
        );
        config.download = quick_retries(12);
        let engine = std::sync::Arc::new(Engine::new(config).await.unwrap());
        let downloads = dir.join("downloads");
        let state = AppState::new(std::sync::Arc::clone(&engine), CONTROL, SECRET)
            .with_download_dir(&downloads);
        state.configured().set();
        let hosts = state.provider_hosts();
        Self {
            app: router(state),
            engine,
            downloads,
            hosts,
        }
    }

    async fn first_bytes(&self, fixture: &Fixture, cache_key: &str) -> Vec<u8> {
        let release = self.import(fixture, cache_key).await;
        let index = output(&release, "Feature.2026.mkv");
        let token = token(&release.release_key, index, Purpose::Play);
        let response = tokio::time::timeout(
            STREAM_DEADLINE,
            self.stream("GET", &token, Some("bytes=0-99")),
        )
        .await
        .expect("the stream answers while the job is paused");
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        let (body, error) = tokio::time::timeout(STREAM_DEADLINE, collect(response))
            .await
            .expect("the stream's bytes arrive while the job is paused");
        assert_eq!(error, None);
        body
    }
}

const STREAM_DEADLINE: Duration = Duration::from_secs(10);

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pausing_a_job_mid_segment_gives_its_only_connection_back_to_streams() {
    let fixture = Fixture::feature();
    let nntp = LoopbackServer::start(fixture.articles()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let harness = Harness::with_connections(dir.path(), &nntp, 1).await;
    let (arrived, release) = nntp.hold_article(fixture.message_id(0, 30));
    harness.add_job("dl-busy", &fixture).await;
    arrived.await.unwrap();

    assert_eq!(
        harness.pause("/v1/jobs/pause").await,
        StatusCode::NO_CONTENT
    );
    drop(release);
    let body = harness.first_bytes(&fixture, "idx:busy").await;
    assert_eq!(body, fixture.data(0)[..100]);
    assert_eq!(harness.job("dl-busy").await.state, JobState::Paused);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_plays_while_a_paused_job_still_waits_on_a_stalled_segment() {
    let fixture = Fixture::feature();
    let nntp = LoopbackServer::start(fixture.articles()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let harness = Harness::with_connections(dir.path(), &nntp, 2).await;
    let (arrived, release) = nntp.hold_article(fixture.message_id(0, 30));
    harness.add_job("dl-stalled", &fixture).await;
    arrived.await.unwrap();

    assert_eq!(
        harness
            .control("POST", "/v1/jobs/dl-stalled/pause", None)
            .await
            .status(),
        StatusCode::OK
    );
    let body = harness.first_bytes(&fixture, "idx:stalled").await;
    assert_eq!(body, fixture.data(0)[..100]);
    drop(release);
}
