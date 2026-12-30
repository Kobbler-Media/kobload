use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::hash_sources::EztvClient;
use crate::hash_sources::catalog::{Catalog, PirateBay, Yts};
use crate::hash_sources::eztv;
use crate::jobs::JobError;
use crate::jobs::worker::JobHandler;
use crate::repositories::hash_index;
use crate::services::catalog_sync::{CatalogSync, Site};
use crate::services::index_settings::IndexSettings;
use crate::vpn::{Traffic, via};

const PAUSE: Duration = Duration::from_secs(1);
/// Well inside the hour between runs.
const TIME: Duration = Duration::from_secs(20 * 60);

pub struct CatalogAddresses {
    pub yts: String,
    pub pirate_bay: String,
    pub eztv: String,
}

impl Default for CatalogAddresses {
    fn default() -> Self {
        Self {
            yts: "https://movies-api.accel.li".to_string(),
            pirate_bay: "https://apibay.org".to_string(),
            eztv: eztv::ADDRESS.to_string(),
        }
    }
}

/// Fills the hash index from the sites that let their whole list be read.
pub struct IndexCatalogsHandler {
    pool: PgPool,
    http_client: reqwest::Client,
    addresses: CatalogAddresses,
    pause: Duration,
}

impl IndexCatalogsHandler {
    pub fn new(pool: PgPool, http_client: reqwest::Client) -> Self {
        Self::reading(pool, http_client, CatalogAddresses::default(), PAUSE)
    }

    pub fn reading(
        pool: PgPool,
        http_client: reqwest::Client,
        addresses: CatalogAddresses,
        pause: Duration,
    ) -> Self {
        Self {
            pool,
            http_client,
            addresses,
            pause,
        }
    }

    fn sites(&self) -> [Site; 3] {
        let client = via(Traffic::Indexers, &self.http_client);
        let pirate_bay = PirateBay::CATEGORIES.map(|category| {
            Box::new(PirateBay {
                client: client.clone(),
                address: self.addresses.pirate_bay.clone(),
                category,
            }) as Box<dyn Catalog>
        });
        let yts = Yts {
            client: client.clone(),
            address: self.addresses.yts.clone(),
        };
        let eztv = || EztvClient::at(client.clone(), &self.addresses.eztv);
        [
            Site {
                pause: self.pause,
                lists: vec![Box::new(yts)],
                by_show: None,
            },
            Site {
                // At one a second it answers 429 after some hundreds.
                pause: self.pause * 4,
                lists: pirate_bay.into(),
                by_show: None,
            },
            Site {
                pause: self.pause,
                lists: vec![Box::new(eztv())],
                by_show: Some(eztv()),
            },
        ]
    }
}

#[async_trait]
impl JobHandler for IndexCatalogsHandler {
    fn job_type(&self) -> &'static str {
        "index_catalogs"
    }

    fn max_concurrent(&self) -> usize {
        1
    }

    async fn execute(
        &self,
        _job_id: Uuid,
        _payload: Value,
        cancel: CancellationToken,
    ) -> Result<Value, JobError> {
        let used = hash_index::is_used(&self.pool)
            .await
            .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
        if !used {
            return Ok(json!({ "skipped": "nothing plays torrents" }));
        }
        let settings = IndexSettings::load(&self.pool)
            .await
            .map_err(|e| JobError::ExecutionFailed(e.to_string()))?;
        if !settings.public_lists {
            return Ok(json!({ "skipped": "switched off" }));
        }
        let sync = CatalogSync {
            pool: &self.pool,
            until: Instant::now() + TIME,
        };
        let sites = self.sites();
        let reading = futures::future::join_all(sites.iter().map(|site| sync.read(site)));
        cancel.run_until_cancelled(reading).await;
        nats_jobs::check_cancelled(&cancel)?;
        Ok(json!({ "sites": sites.len() }))
    }
}
