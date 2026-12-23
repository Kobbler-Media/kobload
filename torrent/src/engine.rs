use std::sync::Arc;
use std::time::Duration;

use kob_torrent::net::{
    ConnectionState, IncomingConfig, NetError, Network, NetworkConfig, NetworkMode, NetworkOptions,
    PublicIp, WireGuardConfig,
};
use kob_torrent::swarm::{Swarm, SwarmConfig};
use torrent_proto::{EngineConfig, EngineStatus, VpnStatus};

use crate::error::Error;
use crate::library::{Library, LibraryOptions};

const PEER_LIMIT: usize = 80;
const TEND_EVERY: Duration = Duration::from_secs(5);
const SAVE_EVERY: u32 = 12;
/// How long an add waits for a tunnel that is still connecting.
const CONNECT_WAIT: Duration = Duration::from_secs(15);

/// The swarm, and the tunnel all its traffic is confined to.
pub struct Engine {
    network: Network,
    pub library: Library,
}

fn held(reason: &str) -> NetworkConfig {
    NetworkConfig {
        hold: Some(reason.to_owned()),
        ..NetworkConfig::default()
    }
}

/// The network `config` asks for. Never the direct one: whatever is wrong, traffic is held.
fn network_config(config: &EngineConfig) -> NetworkConfig {
    let Some(text) = &config.wireguard else {
        return held("no VPN is set up");
    };
    match WireGuardConfig::parse(text) {
        Ok((wireguard, _)) => NetworkConfig {
            mode: NetworkMode::WireGuard(wireguard),
            ..NetworkConfig::default()
        },
        Err(error) => held(&format!("the VPN configuration is not usable: {error}")),
    }
}

fn incoming(config: &EngineConfig) -> IncomingConfig {
    IncomingConfig {
        enabled: config.listen_port.is_some(),
        port: config.listen_port.unwrap_or_default(),
        upnp: false,
    }
}

impl Engine {
    pub async fn start(options: LibraryOptions, config: EngineConfig) -> Result<Self, Error> {
        let network = Network::start(network_config(&config), NetworkOptions::default())
            .await
            .map_err(|e| Error::VpnDown(e.to_string()))?;
        network.set_incoming(incoming(&config));
        Self::start_on(network, options, config, |_| {}).await
    }

    /// Starts on a network made elsewhere, with a chance to adjust the swarm: for tests.
    pub async fn start_on(
        network: Network,
        options: LibraryOptions,
        config: EngineConfig,
        adjust: impl FnOnce(&mut SwarmConfig),
    ) -> Result<Self, Error> {
        let mut swarm = SwarmConfig::new(options.download_dir.clone());
        swarm.network = Some(network.clone());
        swarm.enable_dht = true;
        swarm.accept_incoming = true;
        swarm.peer_limit = PEER_LIMIT;
        adjust(&mut swarm);
        let swarm = Swarm::start(swarm).await?;
        let library = Library::open(swarm, options, config.clone())?;
        library.reconfigure(config);
        Ok(Self { network, library })
    }

    pub fn reconfigure(&self, config: EngineConfig) {
        self.network.set_incoming(incoming(&config));
        if let Err(error) = self.network.apply(network_config(&config)) {
            tracing::error!(%error, "could not change the network");
        }
        self.library.reconfigure(config);
    }

    pub fn vpn(&self) -> VpnStatus {
        let status = self.network.status();
        let reason = match &status.state {
            ConnectionState::Connected => None,
            ConnectionState::Error { reason } => Some(reason.clone()),
            other => Some(format!("{other:?}").to_lowercase()),
        };
        VpnStatus {
            configured: status.endpoint.is_some(),
            connected: status.traffic_allowed,
            endpoint: status.endpoint,
            reason,
        }
    }

    pub fn status(&self) -> EngineStatus {
        EngineStatus {
            vpn: self.vpn(),
            torrents: self.library.list(),
        }
    }

    /// Fails unless traffic flows, giving a tunnel that is connecting a moment.
    pub async fn connected(&self) -> Result<(), Error> {
        if self.network.policy().traffic_allowed
            || self.network.settled(CONNECT_WAIT).await.traffic_allowed
        {
            return Ok(());
        }
        Err(Error::VpnDown(self.vpn().reason.unwrap_or_default()))
    }

    /// The address peers see.
    pub async fn public_ip(&self) -> Result<PublicIp, NetError> {
        self.network.check_public_ip().await
    }

    pub async fn tend(self: Arc<Self>) {
        let mut ticks = tokio::time::interval(TEND_EVERY);
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut tick = 0_u32;
        loop {
            ticks.tick().await;
            tick = tick.wrapping_add(1);
            let engine = Arc::clone(&self);
            let tended = tokio::task::spawn_blocking(move || {
                engine.library.tend(TEND_EVERY);
                if tick.is_multiple_of(SAVE_EVERY) {
                    engine.library.save();
                }
            });
            if let Err(error) = tended.await {
                tracing::error!(%error, "upkeep failed");
            }
        }
    }

    /// Says goodbye to trackers, then closes the tunnel.
    pub async fn shutdown(&self) {
        self.library.shutdown().await;
        self.network.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traffic_is_held_without_a_usable_vpn() {
        for wireguard in [None, Some("not a config".to_owned())] {
            let config = network_config(&EngineConfig {
                wireguard,
                ..EngineConfig::default()
            });
            assert!(config.hold.is_some());
            assert!(config.is_protected());
        }
    }
}
