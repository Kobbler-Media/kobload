use std::sync::Arc;
use std::time::Duration;

use kob_torrent::net::{
    ConnectionState, IncomingConfig, Lease, NetError, Network, NetworkConfig, NetworkMode,
    NetworkOptions, PublicIp, WireGuardConfig,
};
use kob_torrent::swarm::{Swarm, SwarmConfig};
use tokio::net::TcpStream;
use torrent_proto::{AddRequest, EngineConfig, EngineStatus, VpnStatus};

use crate::entry::Entry;
use crate::error::Error;
use crate::library::{Library, LibraryOptions, Swarms};

const PEER_LIMIT: usize = 80;
/// Most addresses in a public swarm are dead, and playback waits for the first live ones.
const DIALS_AT_ONCE: usize = 48;
const DIAL_TIMEOUT: Duration = Duration::from_secs(15);
const PROXY_TIMEOUT: Duration = Duration::from_secs(60);
const TEND_EVERY: Duration = Duration::from_secs(5);
const SAVE_EVERY: u32 = 12;
/// How long an add waits for a tunnel that is still connecting.
const CONNECT_WAIT: Duration = Duration::from_secs(15);

/// The torrents, and the two connections they use.
pub struct Engine {
    /// The tunnel, which carries everything but `direct`'s torrents.
    network: Network,
    /// The server's own connection, for private torrents that skip the VPN.
    direct: Network,
    direct_port: u16,
    pub library: Library,
    /// Reaches public addresses only, through the tunnel.
    pub(crate) http: reqwest::Client,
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
        let direct = Network::start(NetworkConfig::default(), NetworkOptions::default()).await?;
        Self::start_on(network, direct, options, config, |_| {}).await
    }

    /// Starts on networks made elsewhere, with a chance to adjust each swarm: for tests.
    pub async fn start_on(
        network: Network,
        direct: Network,
        options: LibraryOptions,
        config: EngineConfig,
        adjust: impl Fn(&mut SwarmConfig),
    ) -> Result<Self, Error> {
        let direct_port = options.direct_port;
        let swarm = |network: &Network| {
            let mut swarm = SwarmConfig::new(options.download_dir.clone());
            swarm.network = Some(network.clone());
            swarm.enable_utp = true;
            swarm.accept_incoming = true;
            swarm.peer_limit = PEER_LIMIT;
            swarm.max_connecting = DIALS_AT_ONCE;
            swarm
        };
        let mut tunnelled = swarm(&network);
        tunnelled.enable_dht = true;
        adjust(&mut tunnelled);
        let mut skipping = swarm(&direct);
        skipping.announce_port = direct_port;
        adjust(&mut skipping);
        // Only the site's own tracker may bring others to the server's address.
        skipping.enable_dht = false;
        skipping.enable_web_seeds = false;
        let vpn = Swarm::start(tunnelled).await?;
        let swarms = Swarms {
            direct: Swarm::start_beside(skipping, &vpn).await?,
            vpn,
        };
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(PROXY_TIMEOUT);
        // On loopback, for tests, there is no public address to reach.
        let http = if network.loopback_only() {
            network.configure_http(http)?
        } else {
            network.configure_http_public(http)?
        }
        .build()
        .map_err(|e| NetError::Http(e.to_string()))?;
        let library = Library::open(swarms, options, config.clone())?;
        library.reconfigure(config);
        let engine = Self {
            network,
            direct,
            direct_port,
            library,
            http,
        };
        engine.listen_directly(engine.library.any_direct());
        Ok(engine)
    }

    pub const fn direct_port(&self) -> u16 {
        self.direct_port
    }

    /// The server's own port is open only while a torrent needs it.
    fn listen_directly(&self, enabled: bool) {
        self.direct.set_incoming(IncomingConfig {
            enabled,
            port: self.direct_port,
            upnp: false,
        });
    }

    pub async fn add(&self, request: &AddRequest) -> Result<Arc<Entry>, Error> {
        let known = self.library.get(&request.info_hash).is_ok();
        if !known && request.torrent_base64.is_none() && !request.direct {
            self.connected().await?;
        }
        let entry = self.library.add(request).await?;
        if entry.record().direct {
            self.listen_directly(true);
        }
        Ok(entry)
    }

    /// Whether it can do what it is there for: a server with only private torrents that skip
    /// the VPN needs none.
    pub fn healthy(&self) -> Result<(), String> {
        let vpn = self.vpn();
        if vpn.connected || (!vpn.configured && self.library.any_direct()) {
            return Ok(());
        }
        Err(vpn.reason.unwrap_or_default())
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

    /// A connection through the tunnel, to a public address.
    pub(crate) async fn dial(&self, host: &str, port: u16) -> Result<(TcpStream, Lease), NetError> {
        let dialled = async {
            if self.network.loopback_only() {
                self.network.connect_host(host, port).await
            } else {
                self.network.connect_host_public(host, port).await
            }
        };
        tokio::time::timeout(DIAL_TIMEOUT, dialled)
            .await
            .map_err(|_| NetError::Timeout)?
    }

    /// The address peers see.
    pub async fn public_ip(&self) -> Result<PublicIp, NetError> {
        self.network.check_public_ip().await
    }

    /// What `elapsed` since the last call changes.
    pub fn upkeep(&self, elapsed: Duration) {
        self.library.set_vpn_up(self.vpn().connected);
        self.library.tend(elapsed);
        self.library.count_stalls(elapsed);
        self.listen_directly(self.library.any_direct());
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
                engine.upkeep(TEND_EVERY);
                if tick.is_multiple_of(SAVE_EVERY) {
                    engine.library.save();
                }
            });
            if let Err(error) = tended.await {
                tracing::error!(%error, "upkeep failed");
            }
        }
    }

    /// Says goodbye to trackers, then closes the connections.
    pub async fn shutdown(&self) {
        self.library.shutdown().await;
        self.network.shutdown();
        self.direct.shutdown();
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
