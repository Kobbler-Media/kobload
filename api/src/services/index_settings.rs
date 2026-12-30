//! What fills the hash index besides the sites someone added.

use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use crate::repositories::{Result, app_settings};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexSettings {
    /// Reads the lists of YTS, EZTV and The Pirate Bay, whether those sites were added or not.
    pub public_lists: bool,
}

impl Default for IndexSettings {
    fn default() -> Self {
        Self { public_lists: true }
    }
}

impl IndexSettings {
    pub async fn load(pool: &PgPool) -> Result<Self> {
        app_settings::get_as(pool, app_settings::keys::HASH_INDEX).await
    }

    pub async fn save(&self, pool: &PgPool) -> Result<()> {
        app_settings::set_as(pool, app_settings::keys::HASH_INDEX, self).await
    }
}
