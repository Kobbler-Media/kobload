//! What the Cardigann engine keeps for each site between searches: its session, and the solver
//! that gets past browser checks.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use cardigann::{CardigannEngine, SiteSession, Solver};
use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use super::cardigann::site_settings;
use crate::repositories::watch::IndexerSourceRow;
use crate::repositories::{Result, app_settings};
use crate::vpn::site_client;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SolverSettings {
    /// Where Byparr or FlareSolverr listens.
    pub address: Option<String>,
}

impl SolverSettings {
    pub async fn load(pool: &PgPool) -> Result<Self> {
        app_settings::get_as(pool, app_settings::keys::SOLVER).await
    }

    pub async fn save(&self, pool: &PgPool) -> Result<()> {
        app_settings::set_as(pool, app_settings::keys::SOLVER, self).await
    }

    /// Takes the address the environment gives, unless settings already say, if only "none".
    pub async fn start_with(pool: &PgPool, address: &str) -> Result<()> {
        let address = address.trim();
        if address.is_empty() {
            return Ok(());
        }
        let setting = serde_json::json!({ "address": address });
        app_settings::set_if_absent(pool, app_settings::keys::SOLVER, &setting).await
    }

    pub fn solver(&self) -> Option<Solver> {
        let address = self.address.as_deref()?;
        Some(Solver::new(crate::http::new_client(), address))
    }
}

struct Site {
    definition: String,
    settings: HashMap<String, String>,
    session: Arc<SiteSession>,
}

static SITES: LazyLock<DashMap<Uuid, Site>> = LazyLock::new(DashMap::new);

/// The session of a saved site. Changed settings start a new one.
pub fn session(source: &IndexerSourceRow) -> Arc<SiteSession> {
    let definition = source.handler_config["definition"]
        .as_str()
        .unwrap_or_default();
    let settings = site_settings(&source.handler_config);
    let fresh = || Site {
        definition: definition.to_string(),
        settings: settings.clone(),
        session: Arc::default(),
    };
    let mut site = SITES.entry(source.id).or_insert_with(fresh);
    if site.definition != definition || site.settings != settings {
        *site = fresh();
    }
    Arc::clone(&site.session)
}

pub async fn engine(pool: &PgPool) -> CardigannEngine {
    let solver = SolverSettings::load(pool)
        .await
        .inspect_err(|error| tracing::warn!(%error, "Couldn't read the solver settings"))
        .unwrap_or_default()
        .solver();
    CardigannEngine::new(site_client()).with_solver(solver)
}
