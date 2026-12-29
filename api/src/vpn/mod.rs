mod outbound;
mod settings;

pub use outbound::{Traffic, Tunnel, payload_clients, route, site_client, via};
pub use settings::VpnSettings;

use crate::debrid::DebridProviderResolver;

/// Sends the kinds of traffic that are switched on through the VPN from here on.
pub fn apply(settings: &VpnSettings, engines: &dyn DebridProviderResolver) {
    let tunnel = engines.torrent_engine().map(|e| e.tunnel());
    if tunnel.is_none() && (settings.indexers || settings.debrid) {
        tracing::error!(
            "Traffic is set to use the VPN, but no torrent engine is configured to carry it; it will fail"
        );
    }
    route(tunnel, settings.indexers, settings.debrid);
}
