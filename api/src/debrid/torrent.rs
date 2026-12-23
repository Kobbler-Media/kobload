use std::sync::Arc;

use async_trait::async_trait;

use super::provider::DebridProvider;
use super::types::{DebridAccountStatus, DebridError, DebridProviderType};
use crate::torrents::TorrentEngine;

/// Our own torrent engine, listed beside the debrid accounts so it can be ranked and switched
/// off like one. Nothing is cached there to ask about, and it needs no API key.
pub struct TorrentProvider {
    engine: Option<Arc<TorrentEngine>>,
}

impl TorrentProvider {
    pub fn new(engine: Option<Arc<TorrentEngine>>) -> Self {
        Self { engine }
    }
}

#[async_trait]
impl DebridProvider for TorrentProvider {
    fn provider_type(&self) -> DebridProviderType {
        DebridProviderType::Torrent
    }

    async fn get_account_status(
        &self,
        _http_client: &reqwest::Client,
        _api_key: &str,
    ) -> Result<DebridAccountStatus, DebridError> {
        let failed = |message: String| DebridError::Other(message);
        let engine = self
            .engine
            .as_ref()
            .ok_or_else(|| failed("The torrent engine is not configured".to_string()))?;
        let vpn = engine
            .status()
            .await
            .map_err(|e| failed(e.to_string()))?
            .vpn;
        if !vpn.connected {
            return Err(failed(format!(
                "The VPN is not connected: {}",
                vpn.reason.unwrap_or_default()
            )));
        }
        Ok(DebridAccountStatus {
            provider: DebridProviderType::Torrent.display_name().to_string(),
            username: None,
            expiration: None,
            premium: true,
            remaining_traffic: None,
        })
    }
}
