//! Small stand-ins for the services an Add sheet checks: an NNTP server, a newznab index,
//! SABnzbd and Transmission. Each answers just enough of its protocol for the check.

use std::collections::HashMap;

use axum::extract::Query;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

async fn serve(app: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.ok() });
    url
}

/// An NNTP server that accepts one password and holds one 200 kB article in alt.binaries.test.
pub async fn nntp(password: &'static str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let (read, mut write) = socket.into_split();
                let mut lines = BufReader::new(read).lines();
                write.write_all(b"200 fake news ready\r\n").await.ok();
                while let Ok(Some(line)) = lines.next_line().await {
                    let reply: Vec<u8> = if line.starts_with("AUTHINFO USER") {
                        b"381 password please\r\n".to_vec()
                    } else if let Some(given) = line.strip_prefix("AUTHINFO PASS ") {
                        if given == password {
                            b"281 welcome\r\n".to_vec()
                        } else {
                            b"481 refused\r\n".to_vec()
                        }
                    } else if line == "GROUP alt.binaries.test" {
                        b"211 10 1 10 alt.binaries.test\r\n".to_vec()
                    } else if line == "BODY 10" {
                        let mut body = b"222 10 <a@b>\r\n".to_vec();
                        for _ in 0..200 {
                            body.extend(std::iter::repeat_n(b'y', 998));
                            body.extend(b"\r\n");
                        }
                        body.extend(b".\r\n");
                        body
                    } else if line == "QUIT" {
                        write.write_all(b"205 bye\r\n").await.ok();
                        break;
                    } else {
                        b"500 what\r\n".to_vec()
                    };
                    if write.write_all(&reply).await.is_err() {
                        break;
                    }
                }
            });
        }
    });
    port
}

pub const NEWZNAB_KEY: &str = "newznab-key-under-test";

const CAPS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<caps>
  <searching>
    <search available="yes" supportedParams="q"/>
    <tv-search available="yes" supportedParams="q,tvdbid,season,ep"/>
    <movie-search available="yes" supportedParams="q,imdbid"/>
    <book-search available="no" supportedParams=""/>
    <audio-search available="no" supportedParams=""/>
  </searching>
</caps>"#;

const SEARCH: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:newznab="http://www.newznab.com/DTD/2010/feeds/attributes/">
<channel>
<newznab:apilimits apicurrent="12" apimax="1000" grabcurrent="1" grabmax="100"/>
</channel>
</rss>"#;

/// A newznab index whose caps are public and whose searches need `NEWZNAB_KEY`.
pub async fn newznab() -> String {
    async fn api(Query(q): Query<HashMap<String, String>>) -> Response {
        match q.get("t").map(String::as_str) {
            Some("caps") => CAPS.into_response(),
            Some("search") if q.get("apikey").map(String::as_str) == Some(NEWZNAB_KEY) => {
                SEARCH.into_response()
            }
            Some("search") => {
                r#"<?xml version="1.0"?><error code="100" description="Incorrect user credentials"/>"#
                    .into_response()
            }
            _ => StatusCode::NOT_FOUND.into_response(),
        }
    }
    serve(Router::new().route("/api", get(api))).await
}

pub const SAB_KEY: &str = "sab-key-under-test";

/// SABnzbd with two usenet servers in its settings; it masks their passwords, as SAB does.
pub async fn sabnzbd() -> String {
    async fn api(Query(q): Query<HashMap<String, String>>) -> Response {
        if q.get("apikey").map(String::as_str) != Some(SAB_KEY) {
            return (StatusCode::FORBIDDEN, "API Key Incorrect").into_response();
        }
        match q.get("mode").map(String::as_str) {
            Some("version") => Json(json!({ "version": "4.3.2" })).into_response(),
            Some("get_config") => Json(json!({ "config": { "servers": [
                { "name": "news.eweka.nl", "displayname": "Eweka", "host": "news.eweka.nl",
                  "port": 563, "ssl": 1, "ssl_verify": 2, "username": "alice",
                  "password": "**********", "connections": 40, "priority": 0,
                  "retention": 0, "expire_date": "2027-03-01", "enable": 1 },
                { "name": "block", "displayname": "", "host": "usnews.blocknews.net",
                  "port": "119", "ssl": "0", "ssl_verify": "0", "username": "bob",
                  "password": "**********", "connections": "8", "priority": "1",
                  "retention": "3000", "expire_date": "", "enable": "0" }
            ] } }))
            .into_response(),
            Some("queue") => Json(json!({ "queue": { "slots": [] } })).into_response(),
            _ => Json(json!({})).into_response(),
        }
    }
    serve(Router::new().route("/api", get(api))).await
}

/// Transmission's RPC, including its 409 session-id handshake.
pub async fn transmission() -> String {
    async fn rpc(headers: HeaderMap, Json(_): Json<Value>) -> Response {
        if headers.get("X-Transmission-Session-Id").is_none() {
            let mut resp = StatusCode::CONFLICT.into_response();
            resp.headers_mut()
                .insert("X-Transmission-Session-Id", "session-1".parse().unwrap());
            return resp;
        }
        Json(json!({ "result": "success", "arguments": { "version": "4.0.6 (38c164933e)" } }))
            .into_response()
    }
    serve(Router::new().route("/transmission/rpc", post(rpc))).await
}
