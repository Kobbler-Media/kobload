use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use engine_kit::{Throttle, write_private};
use tokio::sync::Notify;
use torrent_proto::EngineConfig;

use crate::engine::Engine;

const TIMEOUT: Duration = Duration::from_secs(15);
const PULL_EVERY: Duration = Duration::from_secs(60);
const RETRY_EVERY: Duration = Duration::from_secs(5);
const WARN_EVERY: Duration = Duration::from_secs(60);

#[derive(Debug, thiserror::Error)]
enum PullError {
    #[error("fetching: {0}")]
    Fetch(#[from] reqwest::Error),
    #[error("storing: {0}")]
    Store(#[from] io::Error),
}

/// Keeps the engine on the configuration kobload serves, and the last one on disk, so a
/// restart need not wait for kobload.
pub struct ConfigPull {
    http: reqwest::Client,
    url: String,
    control_key: String,
    stored: PathBuf,
    applied: EngineConfig,
}

impl ConfigPull {
    #[must_use]
    pub fn new(kobload_url: &str, control_key: &str, data_dir: &Path) -> Self {
        let stored = data_dir.join("config.json");
        let applied = std::fs::read(&stored)
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok())
            .unwrap_or_default();
        Self {
            http: reqwest::Client::builder()
                .timeout(TIMEOUT)
                .build()
                .unwrap_or_default(),
            url: format!(
                "{}/api/v1/torrent/engine-config",
                kobload_url.trim_end_matches('/')
            ),
            control_key: control_key.to_owned(),
            stored,
            applied,
        }
    }

    /// The configuration of the last run.
    #[must_use]
    pub const fn stored(&self) -> &EngineConfig {
        &self.applied
    }

    async fn tick(&mut self, engine: &Engine) -> Result<(), PullError> {
        let config: EngineConfig = self
            .http
            .get(&self.url)
            .bearer_auth(&self.control_key)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if config == self.applied {
            return Ok(());
        }
        engine.reconfigure(config.clone());
        tracing::info!(?config, "engine config applied");
        let body = serde_json::to_vec(&config).map_err(io::Error::from)?;
        self.applied = config;
        Ok(write_private(&self.stored, &body)?)
    }

    pub async fn run(mut self, engine: Arc<Engine>, refresh: Arc<Notify>) {
        let warned = Throttle::new(WARN_EVERY);
        loop {
            let wait = match self.tick(&engine).await {
                Ok(()) => PULL_EVERY,
                Err(error) => {
                    if warned.due(Instant::now()).is_some() {
                        tracing::warn!(%error, "engine config pull failed");
                    }
                    RETRY_EVERY
                }
            };
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                () = refresh.notified() => {}
            }
        }
    }
}
