use std::sync::Arc;
use std::time::Duration;

use engine_kit::Throttle;
use tokio::sync::Notify;

use crate::engine::Engine;

/// A swarm may need this long for a seek target nobody was asked for yet.
const BYTE_GAP: Duration = Duration::from_secs(30);
const REFUSAL_WARN_EVERY: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct AppState {
    pub(crate) engine: Arc<Engine>,
    pub(crate) control_key: Arc<str>,
    pub(crate) stream_secret: Arc<[u8]>,
    pub(crate) byte_gap: Duration,
    pub(crate) refresh: Arc<Notify>,
    pub(crate) refused_tokens: Arc<Throttle>,
}

impl AppState {
    #[must_use]
    pub fn new(engine: Arc<Engine>, control_key: &str, stream_secret: &str) -> Self {
        Self {
            engine,
            control_key: control_key.into(),
            stream_secret: stream_secret.as_bytes().into(),
            byte_gap: BYTE_GAP,
            refresh: Arc::default(),
            refused_tokens: Arc::new(Throttle::new(REFUSAL_WARN_EVERY)),
        }
    }

    #[must_use]
    pub const fn with_byte_gap(mut self, byte_gap: Duration) -> Self {
        self.byte_gap = byte_gap;
        self
    }

    #[must_use]
    pub fn refresh(&self) -> Arc<Notify> {
        Arc::clone(&self.refresh)
    }
}
