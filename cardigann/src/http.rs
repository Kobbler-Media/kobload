//! One site's requests, with whatever signs them in.

use std::sync::Arc;
use std::time::Duration;

use encoding_rs::{Encoding, UTF_8};
use kob_pace::{host, rate_for, Pace, Paused, Rate};
use reqwest::cookie::CookieStore;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::header::{CONTENT_TYPE, LOCATION, REFERER, SET_COOKIE};
use reqwest::{Client, StatusCode, Url};

use crate::definition::{Definition, IndexInputs, StringOrVec};
use crate::encoding::encode;
use crate::engine::EngineError;
use crate::session::SiteSession;
use crate::solver::{is_check, Solver};
use crate::template::{render, render_url, Vars};

const MAX_REDIRECTS: usize = 10;

pub struct Session<'a> {
    client: &'a Client,
    pub state: &'a Arc<SiteSession>,
    solver: Option<&'a Solver>,
    headers: HeaderMap,
    encoding: &'static Encoding,
    rate: Rate,
}

pub struct Page {
    pub url: Url,
    pub status: StatusCode,
    pub body: String,
}

impl Page {
    pub fn check_status(&self) -> Result<(), EngineError> {
        if self.status.is_success() {
            return Ok(());
        }
        let host = self.url.host_str().unwrap_or_default();
        Err(EngineError::Network(format!(
            "{host} answered HTTP {}",
            self.status.as_u16()
        )))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub url: Url,
    pub post: bool,
    pub inputs: Vec<(String, String)>,
}

impl Request {
    pub fn get(url: Url) -> Self {
        Self {
            url,
            post: false,
            inputs: Vec::new(),
        }
    }
}

struct Exchange {
    page: Page,
    next: Option<Url>,
    challenged: bool,
}

impl<'a> Session<'a> {
    pub fn new(
        client: &'a Client,
        state: &'a Arc<SiteSession>,
        solver: Option<&'a Solver>,
        def: &Definition,
        vars: &Vars,
    ) -> Self {
        Self {
            client,
            state,
            solver,
            headers: headers(&def.search.headers, vars),
            encoding: vars.encoding,
            rate: rate(def),
        }
    }

    pub fn for_login(&self, def: &Definition, vars: &Vars) -> Self {
        let own = def.login.as_ref().and_then(|login| login.headers.as_ref());
        let mut headers = own.map_or_else(|| self.headers.clone(), |own| headers(own, vars));
        if let Ok(site) = HeaderValue::from_str(&vars.text("Config.sitelink")) {
            headers.entry(REFERER).or_insert(site);
        }
        Self { headers, ..*self }
    }

    /// For what follows from this page.
    pub fn following(&self, page: &Url) -> Self {
        let mut headers = self.headers.clone();
        if let Ok(page) = HeaderValue::from_str(page.as_str()) {
            headers.insert(REFERER, page);
        }
        Self { headers, ..*self }
    }

    pub async fn send(&self, request: &Request) -> Result<Page, EngineError> {
        let page = self.fetch(request).await?;
        page.check_status()?;
        Ok(page)
    }

    /// The page this leads to, whatever its status. Redirects are followed by hand, as the cookies
    /// a login needs are often set on one.
    pub async fn fetch(&self, request: &Request) -> Result<Page, EngineError> {
        let mut url = request.url.clone();
        let mut form = None;
        if request.post {
            form = Some(self.encode(&request.inputs));
        } else if !request.inputs.is_empty() {
            let before = url.query().filter(|q| !q.is_empty());
            let query = before.map(|q| format!("{q}&")).unwrap_or_default();
            url.set_query(Some(&(query + &self.encode(&request.inputs))));
        }
        Pace::shared()
            .turn(&host(&url), rate_for(&url, self.rate), Duration::ZERO)
            .await
            .map_err(limited)?;
        let host = url.host_str().map(str::to_string);
        for _ in 0..=MAX_REDIRECTS {
            let trusted = url.host_str() == host.as_deref();
            let Exchange { page, next, .. } =
                self.past_the_check(&url, form.as_deref(), trusted).await?;
            let Some(next) = next else {
                return Ok(page);
            };
            if !matches!(page.status.as_u16(), 307 | 308) {
                form = None;
            }
            url = next;
        }
        Err(EngineError::Network("too many redirects".to_string()))
    }

    async fn past_the_check(
        &self,
        url: &Url,
        form: Option<&str>,
        trusted: bool,
    ) -> Result<Exchange, EngineError> {
        let blocked = || EngineError::Blocked(url.host_str().unwrap_or_default().to_string());
        let mut seen = self.state.solves();
        let mut answer = self.exchange(url, form, trusted).await?;
        for _ in 0..2 {
            if !answer.challenged {
                return Ok(answer);
            }
            let solver = self.solver.ok_or_else(blocked)?;
            let front = url.join("/").unwrap_or_else(|_| url.clone());
            let ask = if form.is_some() { &front } else { url };
            let solved = self.state.pass_check(solver, ask, seen).await?;
            seen = self.state.solves();
            answer = self.exchange(url, form, trusted).await?;
            // The solver may reach the site from another address, where its cookie doesn't hold.
            if let Some(body) = solved.filter(|_| answer.challenged && form.is_none()) {
                return Ok(Exchange {
                    page: Page {
                        url: url.clone(),
                        status: StatusCode::OK,
                        body,
                    },
                    next: None,
                    challenged: false,
                });
            }
        }
        if answer.challenged {
            return Err(blocked());
        }
        Ok(answer)
    }

    async fn exchange(
        &self,
        url: &Url,
        form: Option<&str>,
        trusted: bool,
    ) -> Result<Exchange, EngineError> {
        let headers = if trusted {
            self.headers.clone()
        } else {
            HeaderMap::new()
        };
        let headers = self.state.dressed(headers, url);
        let request = match form {
            Some(form) => self
                .client
                .post(url.clone())
                .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(form.to_string()),
            None => self.client.get(url.clone()),
        };
        let response = request.headers(headers).send().await.map_err(network)?;

        let status = response.status();
        let url = response.url().clone();
        let set = response.headers().get_all(SET_COOKIE);
        self.state.jar.set_cookies(&mut set.iter(), &url);
        if let Some(paused) = Pace::shared().note(&host(&url), status, response.headers()) {
            return Err(limited(paused));
        }
        let marked = response.headers().contains_key("cf-mitigated");
        let next = response
            .headers()
            .get(LOCATION)
            .filter(|_| status.is_redirection())
            .and_then(|to| url.join(&String::from_utf8_lossy(to.as_bytes())).ok())
            .filter(|to| matches!(to.scheme(), "http" | "https"));
        let body = if self.encoding == UTF_8 {
            response.text().await.map_err(network)?
        } else {
            let bytes = response.bytes().await.map_err(network)?;
            self.encoding.decode(&bytes).0.into_owned()
        };
        Ok(Exchange {
            challenged: !status.is_success() && (marked || is_check(&body)),
            next,
            page: Page { url, status, body },
        })
    }

    fn encode(&self, inputs: &[(String, String)]) -> String {
        url::form_urlencoded::Serializer::new(String::new())
            .encoding_override(Some(&|text| encode(self.encoding, text)))
            .extend_pairs(inputs)
            .finish()
    }
}

fn limited(Paused(left): Paused) -> EngineError {
    EngineError::RateLimited(Some(left.as_secs()))
}

pub fn headers<'d>(
    headers: impl IntoIterator<Item = (&'d String, &'d StringOrVec)>,
    vars: &Vars,
) -> HeaderMap {
    headers
        .into_iter()
        .filter_map(|(name, value)| {
            let value = render(value.as_str(), vars);
            let value = Some(value.trim()).filter(|value| !value.is_empty())?;
            Some((
                HeaderName::try_from(name.as_str()).ok()?,
                HeaderValue::from_str(value).ok()?,
            ))
        })
        .collect()
}

/// Addresses can carry a passkey, and errors are shown and logged.
fn network(error: reqwest::Error) -> EngineError {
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
        // "find-night: train" would be read as an address with a scheme of its own.
        let has_colon = path.split('/').next().is_some_and(|p| p.contains(':'));
        let path = format!("{}{path}", if has_colon { "./" } else { "" });
        Url::parse(site).and_then(|site| site.join(&path))
    };
    url.map_err(|e| EngineError::Definition(format!("bad address '{path}': {e}")))
}

/// Empty inputs are left out unless the site wants them. `$raw` holds a ready-made query string.
pub fn inputs(inputs: &IndexInputs, vars: &Vars, keep_empty: bool) -> Vec<(String, String)> {
    let mut rendered = Vec::new();
    for (name, value) in inputs {
        if name == "$raw" {
            // Encoded for the site when sent.
            let raw = render_url(value, &vars.in_utf8());
            rendered.extend(
                url::form_urlencoded::parse(raw.trim_start_matches('&').as_bytes()).into_owned(),
            );
            continue;
        }
        let value = render(value, vars);
        if keep_empty || !value.is_empty() {
            rendered.push((name.clone(), value));
        }
    }
    rendered
}

const LONGEST_DELAY: f64 = 5.0;

/// What Prowlarr keeps to for a site that doesn't say.
const USUAL_DELAY: Duration = Duration::from_secs(2);

fn rate(def: &Definition) -> Rate {
    Rate::every(def.request_delay.map_or(USUAL_DELAY, |seconds| {
        Duration::from_secs_f64(seconds.clamp(0.0, LONGEST_DELAY))
    }))
}
