//! What a site has given us so far: its cookies, whether we are signed in, and a passed browser
//! check. Kept between searches, so a site sees one visitor and not a new login every time.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};

use reqwest::cookie::{CookieStore, Jar};
use reqwest::header::{HeaderMap, HeaderValue, COOKIE, USER_AGENT};
use reqwest::Url;

use crate::engine::EngineError;
use crate::login::LoginError;
use crate::solver::Solver;

/// Guessing again and again gets accounts and addresses banned.
const REFUSED_LOGIN_STANDS: Duration = Duration::from_secs(15 * 60);
const FAILED_SOLVE_STANDS: Duration = Duration::from_secs(60);

/// What the site expects of the request for a torrent.
#[derive(Debug, Clone, Default)]
pub struct Fetching {
    pub headers: HeaderMap,
    pub post: bool,
}

#[derive(Default)]
pub struct SiteSession {
    fetching: RwLock<Fetching>,
    pub(crate) jar: Jar,
    /// A passed browser check only holds for the browser that passed it.
    browser: RwLock<Option<String>>,
    solves: AtomicU64,
    failed_solve: Mutex<Option<(Instant, String)>>,
    solving: tokio::sync::Mutex<()>,
    pub(crate) sign_in: tokio::sync::Mutex<SignIn>,
    /// Search pages of some sites lack the mark that shows we are signed in.
    pub(crate) unmarked: AtomicBool,
}

#[derive(Default)]
pub(crate) struct SignIn {
    pub count: u64,
    refused: Option<(Instant, LoginError)>,
}

impl SignIn {
    pub fn still_refused(&self) -> Option<LoginError> {
        self.refused
            .as_ref()
            .filter(|(at, _)| at.elapsed() < REFUSED_LOGIN_STANDS)
            .map(|(_, error)| error.clone())
    }

    pub fn refuse(&mut self, error: &LoginError) {
        self.refused = Some((Instant::now(), error.clone()));
    }
}

impl std::fmt::Debug for SiteSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SiteSession").finish_non_exhaustive()
    }
}

impl SiteSession {
    /// These headers, and the cookies and browser the site knows us by.
    pub(crate) fn dressed(&self, mut headers: HeaderMap, url: &Url) -> HeaderMap {
        let cookies: Vec<String> = [headers.remove(COOKIE), self.jar.cookies(url)]
            .into_iter()
            .flatten()
            .filter_map(|value| Some(value.to_str().ok()?.to_string()))
            .collect();
        if let Ok(value) = HeaderValue::from_str(&cookies.join("; ")) {
            if !value.is_empty() {
                headers.insert(COOKIE, value);
            }
        }
        let browser = self.browser.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(Ok(browser)) = browser.as_deref().map(HeaderValue::from_str) {
            headers.insert(USER_AGENT, browser);
        }
        headers
    }

    /// How to ask for the torrent at this address, once the engine has resolved it.
    pub fn fetching(&self, url: &Url) -> Fetching {
        let known = self.fetching.read();
        let Fetching { headers, post } = known.unwrap_or_else(PoisonError::into_inner).clone();
        Fetching {
            headers: self.dressed(headers, url),
            post,
        }
    }

    pub(crate) fn fetch_with(&self, fetching: Fetching) {
        *self
            .fetching
            .write()
            .unwrap_or_else(PoisonError::into_inner) = fetching;
    }

    pub fn browser(&self) -> Option<String> {
        self.browser
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn add_cookies(&self, cookies: &str, url: &Url) {
        for pair in cookies.split(';').map(str::trim) {
            if pair.contains('=') {
                self.jar.add_cookie_str(&format!("{pair}; Path=/"), url);
            }
        }
    }

    pub(crate) fn solves(&self) -> u64 {
        self.solves.load(Ordering::Acquire)
    }

    /// Has the solver pass the site's browser check, unless that happened since `seen`. Gives
    /// the page the solver saw. Goes on when the caller stops waiting: the next search gains.
    pub(crate) async fn pass_check(
        self: &Arc<Self>,
        solver: &Solver,
        url: &Url,
        seen: u64,
    ) -> Result<Option<String>, EngineError> {
        let (session, solver, url) = (Arc::clone(self), solver.clone(), url.clone());
        let host = url.host_str().unwrap_or_default().to_string();
        tokio::spawn(async move { session.solve(&solver, &url, seen).await })
            .await
            .map_err(|e| e.to_string())
            .flatten()
            .map_err(|reason| EngineError::Unsolved { host, reason })
    }

    async fn solve(&self, solver: &Solver, url: &Url, seen: u64) -> Result<Option<String>, String> {
        let _one_at_a_time = self.solving.lock().await;
        if self.solves() > seen {
            return Ok(None);
        }
        if let Some((at, reason)) = &*self.failed() {
            if at.elapsed() < FAILED_SOLVE_STANDS {
                return Err(reason.clone());
            }
        }
        match solver.solve(url).await {
            Ok(solution) => {
                for (name, value) in &solution.cookies {
                    self.add_cookies(&format!("{name}={value}"), url);
                }
                *self.browser.write().unwrap_or_else(PoisonError::into_inner) =
                    Some(solution.browser);
                self.solves.fetch_add(1, Ordering::Release);
                Ok(solution.page)
            }
            Err(reason) => {
                *self.failed() = Some((Instant::now(), reason.clone()));
                Err(reason)
            }
        }
    }

    fn failed(&self) -> std::sync::MutexGuard<'_, Option<(Instant, String)>> {
        self.failed_solve
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}
