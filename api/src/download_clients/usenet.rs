use std::sync::Arc;

use async_trait::async_trait;
use axum::http::StatusCode;
use base64::Engine as _;
use usenet_proto::{JobFailure, JobRequest, JobState, JobStatus};

use super::registry::{DownloadClientCapabilities, DownloadClientHandler, NewDownload};
use super::storage::scan_storage_path;
use super::{DownloadClientError, PollResult};
use crate::types::{DownloadClientConfig, TestConnectionResult};
use crate::usenet::{EngineError, UsenetEngine};

pub struct UsenetHandler {
    engine: Option<Arc<UsenetEngine>>,
}

impl UsenetHandler {
    pub fn new(engine: Option<Arc<UsenetEngine>>) -> Self {
        Self { engine }
    }

    fn engine(&self) -> Result<&UsenetEngine, DownloadClientError> {
        self.engine.as_deref().ok_or_else(|| {
            DownloadClientError::Transient(
                "the usenet engine is not configured (USENET_ENGINE_URL)".to_string(),
            )
        })
    }
}

impl From<EngineError> for DownloadClientError {
    fn from(err: EngineError) -> Self {
        match err {
            EngineError::Request(e) => DownloadClientError::Request(e),
            EngineError::Unavailable(_) => {
                DownloadClientError::Status(StatusCode::SERVICE_UNAVAILABLE)
            }
            EngineError::Status(code, _) if code >= 500 => DownloadClientError::Status(
                StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_GATEWAY),
            ),
            EngineError::Status(401 | 403, _) => DownloadClientError::Transient(format!(
                "{err}: USENET_CONTROL_KEY differs between kobload and the engine"
            )),
            // The next reconcile finds the job missing from the engine's list and requeues it.
            EngineError::UnknownJob(_) => DownloadClientError::Transient(err.to_string()),
            e => DownloadClientError::Message(e.to_string()),
        }
    }
}

fn client_data(job: &JobStatus) -> serde_json::Value {
    let left = job.total_bytes.saturating_sub(job.downloaded_bytes);
    let eta_time = job.speed_bps.filter(|&s| s > 0 && left > 0).and_then(|s| {
        let at = time::OffsetDateTime::now_utc()
            + time::Duration::seconds(i64::try_from(left.div_ceil(s)).ok()?);
        at.format(&time::format_description::well_known::Rfc3339)
            .ok()
    });
    serde_json::json!({
        "eta_time": eta_time,
        "download_rate": job.speed_bps,
        "providers": job.providers,
        "total_size": job.total_bytes,
        "job_id": job.id,
        "state": job.state,
        "progress": job.progress,
        "downloaded_bytes": job.downloaded_bytes,
        "storage": job.storage,
        "error": job.error,
        "failure": job.failure,
    })
}

async fn poll_result(job: &JobStatus) -> PollResult {
    let data = client_data(job);
    let progress = Some(job.progress.clamp(0.0, 1.0));
    match (job.state, job.failure) {
        (JobState::Completed, _) => {
            let scan = scan_storage_path(job.storage.as_deref().unwrap_or_default()).await;
            match scan.error {
                Some(error) => PollResult::completed_scan_error(error, data),
                None => PollResult::completed_with_data(scan.files, data),
            }
        }
        (JobState::Failed, Some(JobFailure::Content)) => {
            let error = job
                .error
                .clone()
                .unwrap_or_else(|| "usenet engine job failed".to_string());
            let mut result = PollResult::failed(error, progress);
            result.client_data = Some(data);
            result
        }
        // `usenet::reconcile_jobs` runs before every poll and owns every failure not known to
        // be the content's: it releases the job and requeues the download, so the release is
        // never excluded on an unknown cause.
        _ => {
            let mut result = PollResult::downloading(progress);
            result.client_data = Some(data);
            result
        }
    }
}

#[async_trait]
impl DownloadClientHandler for UsenetHandler {
    fn client_type(&self) -> &'static str {
        "usenet"
    }

    fn capabilities(&self) -> DownloadClientCapabilities {
        DownloadClientCapabilities {
            supports_add_url: false,
            supports_add_bytes: true,
        }
    }

    async fn add_url(
        &self,
        _http_client: &reqwest::Client,
        _client: &DownloadClientConfig,
        _url: &str,
        _download: &NewDownload<'_>,
    ) -> Result<String, DownloadClientError> {
        Err(DownloadClientError::Message(
            "the usenet engine needs an NZB file, not a URL".to_string(),
        ))
    }

    async fn add_bytes(
        &self,
        _http_client: &reqwest::Client,
        client: &DownloadClientConfig,
        bytes: &[u8],
        download: &NewDownload<'_>,
    ) -> Result<String, DownloadClientError> {
        let category = client
            .category
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .ok_or_else(|| {
                DownloadClientError::Message("the usenet client has no category".to_string())
            })?;
        let job = JobRequest {
            id: download.id.to_string(),
            name: download.title.to_string(),
            category: category.to_string(),
            nzb_base64: base64::engine::general_purpose::STANDARD.encode(bytes),
            password: download.password.map(str::to_string),
        };
        let engine = self.engine()?;
        match engine.add_job(&job).await {
            Ok(added) => Ok(added.id),
            // An earlier add that timed out on our side may still have reached the engine.
            Err(EngineError::Status(409, code)) if code == "duplicate_job" => {
                Ok(engine.job(&job.id).await?.id)
            }
            Err(e) => Err(e.into()),
        }
    }

    async fn poll(
        &self,
        _http_client: &reqwest::Client,
        _client: &DownloadClientConfig,
        external_id: &str,
    ) -> Result<PollResult, DownloadClientError> {
        let job = self.engine()?.job(external_id).await?;
        Ok(poll_result(&job).await)
    }

    async fn remove(
        &self,
        _http_client: &reqwest::Client,
        _client: &DownloadClientConfig,
        external_id: &str,
        delete_data: bool,
    ) -> Result<(), DownloadClientError> {
        Ok(self.engine()?.delete_job(external_id, delete_data).await?)
    }

    async fn set_paused(
        &self,
        _http_client: &reqwest::Client,
        _client: &DownloadClientConfig,
        external_id: &str,
        paused: bool,
    ) -> Result<(), DownloadClientError> {
        self.engine()?.set_job_paused(external_id, paused).await?;
        Ok(())
    }

    async fn test_connection(
        &self,
        _http_client: &reqwest::Client,
        _client: &DownloadClientConfig,
    ) -> TestConnectionResult {
        let result = match self.engine() {
            Ok(engine) => engine.health().await.map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        match result {
            Ok(()) => TestConnectionResult {
                success: true,
                message: "Connected to the usenet engine".to_string(),
            },
            Err(message) => TestConnectionResult {
                success: false,
                message,
            },
        }
    }
}
