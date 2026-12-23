use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use crate::repositories::{Result, app_settings};

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VpnSettings {
    /// A `wg-quick` file. It holds a private key, so it is never sent back to a browser.
    pub wireguard: Option<String>,
    pub listen_port: Option<u16>,
    pub indexers: bool,
    pub debrid: bool,
}

impl std::fmt::Debug for VpnSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VpnSettings")
            .field("wireguard", &self.wireguard.is_some())
            .field("listen_port", &self.listen_port)
            .field("indexers", &self.indexers)
            .field("debrid", &self.debrid)
            .finish()
    }
}

impl VpnSettings {
    pub async fn load(pool: &PgPool) -> Result<Self> {
        app_settings::get_as(pool, app_settings::keys::VPN).await
    }

    pub async fn save(&self, pool: &PgPool) -> Result<()> {
        app_settings::set_as(pool, app_settings::keys::VPN, self).await
    }

    pub fn endpoint(&self) -> Option<&str> {
        value(self.wireguard.as_deref()?, "Endpoint")
    }

    /// The engine checks the file in full; this catches a paste that is not one.
    pub fn refusal(&self) -> Option<&'static str> {
        let Some(text) = &self.wireguard else {
            return (self.indexers || self.debrid)
                .then_some("Add a WireGuard configuration before sending traffic through it");
        };
        ["PrivateKey", "PublicKey", "Endpoint", "Address"]
            .iter()
            .any(|key| value(text, key).is_none())
            .then_some(
                "That is not a complete WireGuard configuration: it needs PrivateKey, Address, PublicKey and Endpoint",
            )
    }
}

fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case(key))
        .map(|(_, value)| value.trim())
        .filter(|value| !value.is_empty())
}
