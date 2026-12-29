//! Which of kobload's own requests leave through the VPN. The torrent engine holds the tunnel
//! and proxies into it; while the tunnel is down it refuses, so nothing falls back to the
//! direct route.

use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use reqwest::redirect::Policy;
use reqwest::{Client, ClientBuilder, Proxy};

use crate::payload_fetch::PayloadClients;
use crate::redirect_guard::internal;

/// Where traffic that must use the VPN goes when no engine is there to carry it: nowhere.
const NO_ENGINE: &str = "http://vpn-engine-not-configured.invalid";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Traffic {
    /// Searches, feeds, and the .torrent and .nzb files they link to.
    Indexers,
    /// Debrid accounts, and downloads from them. Players fetch their streams themselves.
    Debrid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tunnel {
    pub proxy_url: String,
    pub key: String,
}

#[derive(Default)]
struct Routes {
    indexers: Option<Client>,
    debrid: Option<Client>,
    payloads: Option<Arc<PayloadClients>>,
    sites: Option<Client>,
}

static ROUTES: LazyLock<RwLock<Routes>> = LazyLock::new(RwLock::default);

/// New clients each time: an idle connection of an old one could predate the change.
pub fn route(tunnel: Option<Tunnel>, indexers: bool, debrid: bool) {
    let tunnel = tunnel.unwrap_or_else(|| Tunnel {
        proxy_url: NO_ENGINE.to_string(),
        key: String::new(),
    });
    let proxied = || {
        crate::http::builder()
            .user_agent("Kobload/1.0")
            .proxy(proxy(&tunnel, true))
    };
    let client = || proxied().build().expect("Failed to create HTTP client");
    let routes = Routes {
        indexers: indexers.then(client),
        debrid: debrid.then(client),
        sites: indexers.then(|| for_sites(proxied())),
        payloads: indexers.then(|| {
            Arc::new(PayloadClients::proxied(
                &proxy(&tunnel, true),
                &proxy(&tunnel, false),
            ))
        }),
    };
    *ROUTES.write().unwrap_or_else(PoisonError::into_inner) = routes;
}

/// The client for this kind of traffic: `direct`, unless it is switched to the VPN.
pub fn via(traffic: Traffic, direct: &Client) -> Client {
    let routes = ROUTES.read().unwrap_or_else(PoisonError::into_inner);
    match traffic {
        Traffic::Indexers => routes.indexers.as_ref(),
        Traffic::Debrid => routes.debrid.as_ref(),
    }
    .unwrap_or(direct)
    .clone()
}

pub fn payload_clients() -> Arc<PayloadClients> {
    static DIRECT: LazyLock<Arc<PayloadClients>> =
        LazyLock::new(|| Arc::new(PayloadClients::build(|b| b)));
    let routes = ROUTES.read().unwrap_or_else(PoisonError::into_inner);
    Arc::clone(routes.payloads.as_ref().unwrap_or(&DIRECT))
}

/// For sites read by the Cardigann engine, which follows redirects itself.
pub fn site_client() -> Client {
    static DIRECT: LazyLock<Client> =
        LazyLock::new(|| for_sites(crate::http::builder().user_agent("Kobload/1.0")));
    let routes = ROUTES.read().unwrap_or_else(PoisonError::into_inner);
    routes.sites.as_ref().unwrap_or(&DIRECT).clone()
}

fn for_sites(builder: ClientBuilder) -> Client {
    builder
        .redirect(Policy::none())
        .build()
        .expect("Failed to create HTTP client")
}

/// `local_direct`: the tunnel cannot reach the local network, where Prowlarr usually is.
fn proxy(tunnel: &Tunnel, local_direct: bool) -> Proxy {
    let url = tunnel.proxy_url.clone();
    Proxy::custom(move |target| (!local_direct || !internal(target)).then(|| url.clone()))
        .basic_auth("kobload", &tunnel.key)
}
