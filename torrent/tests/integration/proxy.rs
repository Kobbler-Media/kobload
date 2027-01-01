use std::net::SocketAddr;

use axum::Router;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use kob_torrent::net::{Network, NetworkConfig, NetworkOptions};
use kobload_torrent::Engine;
use torrent_proto::EngineConfig;

use crate::support::{CONTROL, Service, options};

async fn serve(app: Router) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    addr
}

async fn site() -> SocketAddr {
    serve(
        Router::new()
            .route(
                "/healthz",
                get(|headers: HeaderMap| async move {
                    format!("site {}", headers.contains_key("proxy-authorization"))
                }),
            )
            .route("/echo", post(|body: String| async move { body })),
    )
    .await
}

fn client(proxy: SocketAddr, password: &str) -> reqwest::Client {
    let proxy = reqwest::Proxy::all(format!("http://{proxy}"))
        .unwrap()
        .basic_auth("kobload", password);
    reqwest::Client::builder().proxy(proxy).build().unwrap()
}

/// CONNECT, as a client opens it for an https site.
async fn connect(proxy: SocketAddr, target: SocketAddr, password: &str) -> String {
    use base64::Engine as _;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let login = base64::engine::general_purpose::STANDARD.encode(format!("kobload:{password}"));
    let mut stream = tokio::net::TcpStream::connect(proxy).await.unwrap();
    let hello = format!(
        "CONNECT {target} HTTP/1.1\r\nHost: {target}\r\nProxy-Authorization: Basic {login}\r\n\r\n"
    );
    stream.write_all(hello.as_bytes()).await.unwrap();
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(stream.read_u8().await.unwrap());
    }
    let head = String::from_utf8(head).unwrap();
    if !head.starts_with("HTTP/1.1 200") {
        return head;
    }
    stream
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: site\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut body = String::new();
    stream.read_to_string(&mut body).await.unwrap();
    body
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn proxies_with_the_control_key_only() {
    let service = Service::new().await;
    let (proxy, site) = (serve(service.app.clone()).await, site().await);

    let ours = client(proxy, CONTROL);
    let got = ours
        .get(format!("http://{site}/healthz"))
        .send()
        .await
        .unwrap();
    assert_eq!(got.text().await.unwrap(), "site false");
    let echoed = ours
        .post(format!("http://{site}/echo"))
        .body("hello")
        .send();
    assert_eq!(echoed.await.unwrap().text().await.unwrap(), "hello");
    assert!(connect(proxy, site, CONTROL).await.ends_with("site false"));

    let refused = client(proxy, "guess")
        .get(format!("http://{site}/healthz"))
        .send();
    assert_eq!(refused.await.unwrap().status(), 407);
    assert!(
        connect(proxy, site, "guess")
            .await
            .starts_with("HTTP/1.1 407")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn proxies_nothing_while_the_vpn_is_down() {
    let dir = std::sync::Arc::new(tempfile::tempdir().unwrap());
    let engine = Engine::start(options(&dir), EngineConfig::default())
        .await
        .unwrap();
    let service = Service::around(engine, dir);
    let (proxy, site) = (serve(service.app.clone()).await, site().await);
    let got = client(proxy, CONTROL)
        .get(format!("http://{site}/healthz"))
        .send();
    assert_eq!(got.await.unwrap().status(), 503);
    assert!(
        connect(proxy, site, CONTROL)
            .await
            .starts_with("HTTP/1.1 503")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn never_reaches_the_local_network() {
    let network = Network::start(NetworkConfig::default(), NetworkOptions::default())
        .await
        .unwrap();
    let dir = std::sync::Arc::new(tempfile::tempdir().unwrap());
    let (direct, config) = (network.clone(), EngineConfig::default());
    let engine = Engine::start_on(network, direct, options(&dir), config, |swarm| {
        swarm.enable_dht = false;
        swarm.enable_trackers = false;
    })
    .await
    .unwrap();
    let service = Service::around(engine, dir);
    let (proxy, site) = (serve(service.app.clone()).await, site().await);
    let got = client(proxy, CONTROL)
        .get(format!("http://{site}/healthz"))
        .send();
    assert_eq!(got.await.unwrap().status(), 502);
    assert!(
        connect(proxy, site, CONTROL)
            .await
            .starts_with("HTTP/1.1 502")
    );
}
