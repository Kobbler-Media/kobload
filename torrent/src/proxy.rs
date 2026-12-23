//! An HTTP proxy into the tunnel, for the kinds of traffic kobload is told to send through the VPN.

use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::header::{
    CONNECTION, HOST, PROXY_AUTHENTICATE, PROXY_AUTHORIZATION, TRANSFER_ENCODING, UPGRADE,
};
use axum::http::{HeaderMap, HeaderName, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse as _, Response};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hyper_util::rt::TokioIo;
use torrent_proto::keys_match;

use crate::state::AppState;

const BODY_LIMIT: usize = 16 << 20;
const PROXY_CONNECTION: HeaderName = HeaderName::from_static("proxy-connection");
const KEEP_ALIVE: HeaderName = HeaderName::from_static("keep-alive");

/// Only a proxy is sent a CONNECT, or a request that names its host in the request line.
pub async fn intercept(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let connect = request.method() == Method::CONNECT;
    if !connect && request.uri().scheme().is_none() {
        return next.run(request).await;
    }
    if !authorized(request.headers(), &state.control_key) {
        return (
            StatusCode::PROXY_AUTHENTICATION_REQUIRED,
            [(PROXY_AUTHENTICATE, "Basic realm=\"kobload\"")],
        )
            .into_response();
    }
    if let Err(down) = state.engine.connected().await {
        return down.into_response();
    }
    if connect {
        tunnel(&state, request).await
    } else {
        forward(&state, request).await
    }
}

fn authorized(headers: &HeaderMap, key: &str) -> bool {
    headers
        .get(PROXY_AUTHORIZATION)
        .and_then(|value| value.to_str().ok()?.strip_prefix("Basic "))
        .and_then(|login| String::from_utf8(STANDARD.decode(login).ok()?).ok())
        .and_then(|login| Some(keys_match(login.split_once(':')?.1, key)))
        .unwrap_or(false)
}

fn unreachable(error: &dyn std::error::Error) -> Response {
    tracing::debug!(%error, "proxied request failed");
    StatusCode::BAD_GATEWAY.into_response()
}

async fn tunnel(state: &AppState, mut request: Request) -> Response {
    let Some((host, port)) = request
        .uri()
        .authority()
        .and_then(|target| Some((target.host().to_owned(), target.port_u16()?)))
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let (mut upstream, mut lease) = match state.engine.dial(&host, port).await {
        Ok(connection) => connection,
        Err(error) => return unreachable(&error),
    };
    let upgrade = hyper::upgrade::on(&mut request);
    tokio::spawn(async move {
        let Ok(client) = upgrade.await else { return };
        let mut client = TokioIo::new(client);
        tokio::select! {
            _ = tokio::io::copy_bidirectional(&mut client, &mut upstream) => {}
            () = lease.revoked() => {}
        }
    });
    StatusCode::OK.into_response()
}

async fn forward(state: &AppState, request: Request) -> Response {
    let (mut parts, body) = request.into_parts();
    let Ok(body) = to_bytes(body, BODY_LIMIT).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    drop_hop_headers(&mut parts.headers);
    parts.headers.remove(HOST);
    let sent = state
        .engine
        .http
        .request(parts.method, parts.uri.to_string())
        .headers(parts.headers)
        .body(body)
        .send()
        .await;
    match sent {
        Ok(response) => {
            let mut response = axum::http::Response::from(response).map(Body::new);
            drop_hop_headers(response.headers_mut());
            response
        }
        Err(error) => unreachable(&error.without_url()),
    }
}

fn drop_hop_headers(headers: &mut HeaderMap) {
    for name in [
        CONNECTION,
        KEEP_ALIVE,
        PROXY_AUTHORIZATION,
        PROXY_CONNECTION,
        TRANSFER_ENCODING,
        UPGRADE,
    ] {
        headers.remove(name);
    }
}
