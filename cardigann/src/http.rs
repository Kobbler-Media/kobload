//! One site's requests, with whatever signs them in.

use std::time::Duration;

use reqwest::{Client, StatusCode, Url};

use crate::definition::{Definition, IndexInputs, StringOrVec};
use crate::engine::EngineError;
use crate::template::{render, render_url, Vars};

pub struct Session<'a> {
    client: &'a Client,
    headers: Vec<(String, String)>,
}

pub struct Page {
    pub url: Url,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub url: Url,
    pub post: bool,
    pub inputs: Vec<(String, String)>,
}

impl<'a> Session<'a> {
    pub fn new(client: &'a Client, def: &Definition, vars: &Vars, cookie: Option<String>) -> Self {
        let mut headers: Vec<(String, String)> = def
            .search
            .headers
            .iter()
            .map(|(name, value)| (name.clone(), render(StringOrVec::as_str(value), vars)))
            .filter(|(_, value)| !value.trim().is_empty())
            .collect();
        if let Some(cookie) = cookie {
            headers.retain(|(name, _)| !name.eq_ignore_ascii_case("cookie"));
            headers.push(("Cookie".to_string(), cookie));
        }
        Self { client, headers }
    }

    pub async fn send(&self, request: &Request) -> Result<Page, EngineError> {
        let mut builder = if request.post {
            self.client.post(request.url.clone()).form(&request.inputs)
        } else {
            let mut url = request.url.clone();
            if !request.inputs.is_empty() {
                url.query_pairs_mut().extend_pairs(&request.inputs);
            }
            self.client.get(url)
        };
        for (name, value) in &self.headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        let resp = builder.send().await.map_err(network)?;

        let status = resp.status();
        let url = resp.url().clone();
        let challenged = resp.headers().contains_key("cf-mitigated");
        let retry_after = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok()?.parse().ok());
        if status == StatusCode::TOO_MANY_REQUESTS {
            return Err(EngineError::RateLimited(retry_after));
        }
        let body = resp.text().await.map_err(network)?;
        if !status.is_success() {
            let host = url.host_str().unwrap_or_default();
            return Err(if challenged || body.contains("<title>Just a moment...") {
                EngineError::Blocked(host.to_string())
            } else {
                EngineError::Network(format!("{host} answered HTTP {}", status.as_u16()))
            });
        }
        Ok(Page { url, body })
    }
}

/// Addresses can carry a passkey, and errors are shown and logged.
pub fn network(error: reqwest::Error) -> EngineError {
    let error = error.without_url();
    let mut message = error.to_string();
    let mut source = std::error::Error::source(&error);
    while let Some(cause) = source {
        message = format!("{message}: {cause}");
        source = cause.source();
    }
    EngineError::Network(message)
}

/// `path` may be a whole address or relative to the site.
pub fn address(site: &str, path: &str, vars: &Vars) -> Result<Url, EngineError> {
    let path = render_url(path, vars);
    let url = if path.contains("://") {
        Url::parse(&path)
    } else {
        Url::parse(site).and_then(|site| site.join(&path))
    };
    url.map_err(|e| EngineError::Definition(format!("bad address '{path}': {e}")))
}

/// Empty inputs are left out. `$raw` holds a ready-made query string.
pub fn inputs(inputs: &IndexInputs, vars: &Vars) -> Vec<(String, String)> {
    let mut rendered = Vec::new();
    for (name, value) in inputs {
        if name == "$raw" {
            let raw = render_url(value, vars);
            rendered.extend(
                url::form_urlencoded::parse(raw.trim_start_matches('&').as_bytes()).into_owned(),
            );
            continue;
        }
        let value = render(value, vars);
        if !value.is_empty() {
            rendered.push((name.clone(), value));
        }
    }
    rendered
}

const LONGEST_DELAY: f64 = 5.0;

pub async fn wait_between_requests(def: &Definition) {
    if let Some(seconds) = def.request_delay {
        tokio::time::sleep(Duration::from_secs_f64(seconds.clamp(0.0, LONGEST_DELAY))).await;
    }
}
