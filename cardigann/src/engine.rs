//! Runs searches and finds downloads as a loaded definition describes.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use dom_query::Document;

use crate::definition::{Definition, IndexInputs, SearchPathDef, SelectorBlock, SettingDef};
use crate::filters::apply_filters;
use crate::html::{self, Matchers};
use crate::http::{address, headers, inputs, Page, Request, Session};
use crate::login::LoginError;
use crate::session::{Fetching, SiteSession};
use crate::solver::Solver;
use crate::template::{render, Vars};
use crate::{categories, extract, login};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchType {
    Search,
    TvSearch,
    MovieSearch,
    BookSearch,
    MusicSearch,
}

impl SearchType {
    fn mode(self) -> &'static str {
        match self {
            Self::Search => "search",
            Self::TvSearch => "tv-search",
            Self::MovieSearch => "movie-search",
            Self::BookSearch => "book-search",
            Self::MusicSearch => "music-search",
        }
    }

    fn query_type(self) -> &'static str {
        match self {
            Self::Search => "search",
            Self::TvSearch => "tvsearch",
            Self::MovieSearch => "movie",
            Self::BookSearch => "book",
            Self::MusicSearch => "music",
        }
    }
}

/// Search request passed to the engine.
#[derive(Debug, Clone)]
pub struct SearchRequest {
    pub query: String,
    /// Newznab category ids.
    pub categories: Vec<i32>,
    pub search_type: SearchType,
    pub external_ids: HashMap<String, String>,
    pub limit: Option<usize>,
    pub season: Option<String>,
    pub episode: Option<String>,
}

/// A single result from a Cardigann search/RSS query.
#[derive(Debug, Clone)]
pub struct CardigannResult {
    pub title: String,
    pub download_url: Option<String>,
    pub magnet_url: Option<String>,
    pub size: i64,
    pub seeders: Option<i32>,
    pub leechers: Option<i32>,
    /// RFC 3339, or empty when the site gives none.
    pub publish_date: String,
    pub info_hash: Option<String>,
    pub category_ids: Vec<i32>,
    pub info_url: Option<String>,
    pub guid: String,
    pub files: Option<i32>,
    pub grabs: Option<i32>,
    pub external_ids: HashMap<String, String>,
    pub extra: HashMap<String, String>,
}

const OTHER_ADDRESSES: usize = 2;

pub struct CardigannEngine {
    client: reqwest::Client,
    session: Arc<SiteSession>,
    solver: Option<Solver>,
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("login error: {0}")]
    Login(#[from] login::LoginError),
    #[error("network error: {0}")]
    Network(String),
    #[error("{0} is behind a Cloudflare browser check, which takes a solver to pass (Settings, Where we look)")]
    Blocked(String),
    #[error(
        "{host} is behind a Cloudflare browser check, and the solver didn't get past it: {reason}"
    )]
    Unsolved { host: String, reason: String },
    #[error("the site is rate limiting us")]
    RateLimited(Option<u64>),
    #[error("the site answered: {0}")]
    Refused(String),
    #[error("parse error: {0}")]
    Parse(String),
    #[error("definition error: {0}")]
    Definition(String),
}

impl CardigannEngine {
    /// The client should leave redirects to the engine, or cookies set on one are lost.
    pub fn new(client: reqwest::Client) -> Self {
        Self {
            client,
            session: Arc::default(),
            solver: None,
        }
    }

    pub fn with_session(self, session: Arc<SiteSession>) -> Self {
        Self { session, ..self }
    }

    pub fn with_solver(self, solver: Option<Solver>) -> Self {
        Self { solver, ..self }
    }

    /// A public site hiding behind a browser check may still answer at another of its addresses.
    /// One that was signed in to, or whose address was chosen, is only ever asked there.
    pub async fn search(
        &self,
        def: &Definition,
        config: &HashMap<String, String>,
        req: SearchRequest,
    ) -> Result<Vec<CardigannResult>, EngineError> {
        let solver = self.solver.as_ref();
        let movable = def.site_type.as_deref() == Some("public")
            && def.login.is_none()
            && !config.contains_key("url")
            && !config.contains_key("sitelink");
        if !movable {
            return self.search_at(def, config, &req, solver).await;
        }
        let first = self.search_at(def, config, &req, None).await;
        if !matches!(first, Err(EngineError::Blocked(_))) {
            return first;
        }
        for link in def.links.iter().skip(1).take(OTHER_ADDRESSES) {
            let mut config = config.clone();
            config.insert("url".to_string(), link.clone());
            let found = self.search_at(def, &config, &req, None).await;
            if found.is_ok() {
                return found;
            }
        }
        // Solving takes ten seconds or more, so the other addresses go first.
        match solver {
            Some(_) => self.search_at(def, config, &req, solver).await,
            None => first,
        }
    }

    async fn search_at(
        &self,
        def: &Definition,
        config: &HashMap<String, String>,
        req: &SearchRequest,
        solver: Option<&Solver>,
    ) -> Result<Vec<CardigannResult>, EngineError> {
        let mut vars = site_vars(def, config);
        let session = Session::new(&self.client, &self.session, solver, def, &vars);
        let mut signed_in = login::sign_in(&session, def, &vars, 0).await?;
        let site_categories = categories::to_site(def, &req.categories);
        add_query(&mut vars, def, req, &site_categories);

        let mut results: Vec<CardigannResult> = Vec::new();
        let mut seen = HashSet::new();
        let mut last_page: Option<Request> = None;
        for (path, request) in &requests(def, &vars, &site_categories)? {
            if last_page
                .as_ref()
                .is_some_and(|last| pages_on(last, request))
            {
                continue;
            }
            let answer = self
                .answer(&session, def, path, request, &vars, &mut signed_in)
                .await;
            let found = match answer {
                Err(error) if !results.is_empty() => {
                    tracing::debug!(site = %def.name, %error, "Kept what came before a failed page");
                    break;
                }
                answer => answer?,
            };
            let before = results.len();
            results.extend(found.into_iter().filter(|r| seen.insert(r.guid.clone())));
            if results.len() == before {
                last_page = Some(request.clone());
            }
            if req.limit.is_some_and(|limit| results.len() >= limit) {
                break;
            }
        }
        results.truncate(req.limit.unwrap_or(usize::MAX));
        Ok(results)
    }

    async fn answer(
        &self,
        session: &Session<'_>,
        def: &Definition,
        path: &SearchPathDef,
        request: &Request,
        vars: &Vars,
        signed_in: &mut u64,
    ) -> Result<Vec<CardigannResult>, EngineError> {
        let ask = async || {
            let page = Arc::new(session.fetch(request).await?);
            let found = match page.check_status() {
                Ok(()) => parse(def, path, Arc::clone(&page), vars).await,
                Err(error) => Err(error),
            };
            Ok::<_, EngineError>((page, found))
        };
        let useful = |found: &Result<Vec<_>, _>| found.as_ref().is_ok_and(|f| !f.is_empty());

        let (page, found) = ask().await?;
        if useful(&found) || !login::signed_out(session, def, &page, &request.url, vars) {
            return found;
        }
        *signed_in = login::sign_in(session, def, vars, *signed_in).await?;
        let (page, found) = ask().await?;
        if !useful(&found) && login::still_signed_out(session, def, &page, &request.url, vars) {
            return Err(
                LoginError::LoginFailed("the site keeps asking us to sign in".to_string()).into(),
            );
        }
        found
    }

    /// Fetch RSS results (search with empty query).
    pub async fn rss(
        &self,
        def: &Definition,
        config: &HashMap<String, String>,
    ) -> Result<Vec<CardigannResult>, EngineError> {
        self.search(
            def,
            config,
            SearchRequest {
                query: String::new(),
                categories: Vec::new(),
                search_type: SearchType::Search,
                external_ids: HashMap::new(),
                limit: None,
                season: None,
                episode: None,
            },
        )
        .await
    }

    /// Many sites link a result to its page, and only that page to the torrent.
    pub async fn resolve_download(
        &self,
        def: &Definition,
        config: &HashMap<String, String>,
        link: &str,
    ) -> Result<String, EngineError> {
        if link.starts_with("magnet:") {
            return Ok(link.to_string());
        }
        let url = reqwest::Url::parse(link)
            .map_err(|e| EngineError::Definition(format!("bad download link: {e}")))?;
        let mut vars = site_vars(def, config);
        add_download_link(&mut vars, &url);
        let session = Session::new(
            &self.client,
            &self.session,
            self.solver.as_ref(),
            def,
            &vars,
        );
        self.session.fetch_with(fetching(def, &vars));
        // Even a direct link needs the session's cookies to be fetched.
        let signed_in = login::sign_in(&session, def, &vars, 0).await?;
        let Some(download) = &def.download else {
            return Ok(link.to_string());
        };

        if let Some(before) = &download.before {
            // Taken from an address, so escaped where it has to be.
            let path = render(before.path.as_deref().unwrap_or_default(), &vars);
            let request = Request {
                url: address(&vars.text("Config.sitelink"), &path, &vars)?,
                post: is_post(before.method.as_deref()),
                inputs: inputs(&before.inputs, &vars, false),
            };
            session.following(&url).send(&request).await?;
        }
        if download.selectors.is_empty() && download.infohash.is_none() {
            return Ok(link.to_string());
        }
        let request = Request::get(url);
        let mut page = session.fetch(&request).await?;
        let mut found = find_download(download, &page, &vars);
        if found.is_none() && login::signed_out(&session, def, &page, &request.url, &vars) {
            login::sign_in(&session, def, &vars, signed_in).await?;
            page = session.fetch(&request).await?;
            found = find_download(download, &page, &vars);
        }
        page.check_status()?;
        found
            .ok_or_else(|| EngineError::Parse("no download link on the release's page".to_string()))
    }

    /// Signs in afresh, whatever the session holds.
    pub async fn test_login(
        &self,
        def: &Definition,
        config: &HashMap<String, String>,
    ) -> Result<(), EngineError> {
        let vars = site_vars(def, config);
        let session = Session::new(
            &self.client,
            &self.session,
            self.solver.as_ref(),
            def,
            &vars,
        );
        let current = self.session.sign_in.lock().await.count;
        login::sign_in(&session, def, &vars, current)
            .await
            .map(|_| ())
    }
}

fn fetching(def: &Definition, vars: &Vars) -> Fetching {
    let download = def.download.as_ref();
    let own = download.and_then(|d| d.headers.as_ref());
    Fetching {
        headers: headers(own.unwrap_or(&def.search.headers), vars),
        post: is_post(download.and_then(|d| d.method.as_deref())),
    }
}

/// "S02E03", "S02" for a whole season, or the date of a daily show.
fn episode_tag(req: &SearchRequest) -> Option<String> {
    let season = req.season.as_deref()?.trim();
    let number = season.parse::<u32>().ok().filter(|n| *n > 0)?;
    let episode = req.episode.as_deref().unwrap_or_default().trim();
    if episode.contains('/') {
        return Some(format!("{season}.{}", episode.replace('/', ".")));
    }
    Some(match episode.parse::<u32>() {
        Ok(episode) => format!("S{number:02}E{episode:02}"),
        Err(_) => format!("S{number:02}{episode}"),
    })
}

fn is_post(method: Option<&str>) -> bool {
    method.is_some_and(|m| m.eq_ignore_ascii_case("post"))
}

fn find_download(
    download: &crate::definition::DownloadDef,
    page: &Page,
    vars: &Vars,
) -> Option<String> {
    let document = Document::from(page.body.as_str());
    let mut matchers = Matchers::default();
    let mut read = |block: &SelectorBlock| {
        extract::value(block, vars, |b| {
            html::read(document.root(), b, vars, &mut matchers)
        })
        .filter(|found| !found.trim().is_empty())
    };
    if let Some(infohash) = &download.infohash {
        if let Some(hash) = read(&infohash.hash) {
            let title = infohash.title.as_ref().and_then(&mut read);
            let name: String =
                url::form_urlencoded::byte_serialize(title.unwrap_or_default().trim().as_bytes())
                    .collect();
            return Some(format!("magnet:?xt=urn:btih:{}&dn={name}", hash.trim()));
        }
    }
    download
        .selectors
        .iter()
        .find_map(read)
        .map(|link| extract::absolute(&page.url, link.trim()))
}

/// Everything a template can ask of the site itself: its address, and each setting as chosen or
/// by default.
fn site_vars(def: &Definition, config: &HashMap<String, String>) -> Vars {
    let encoding = def.encoding.as_deref();
    let mut vars = Vars::default();
    vars.encoding = encoding
        .and_then(|name| encoding_rs::Encoding::for_label(name.as_bytes()))
        .unwrap_or(encoding_rs::UTF_8);
    for setting in &def.settings {
        if setting.setting_type.starts_with("info") {
            continue;
        }
        let chosen = config
            .get(&setting.name)
            .filter(|value| !value.is_empty())
            .cloned()
            .or_else(|| setting.default.as_ref().map(|default| default.0.clone()))
            .unwrap_or_default();
        set_setting(&mut vars, setting, chosen);
    }
    for (name, value) in config {
        if !def.settings.iter().any(|setting| setting.name == *name) {
            vars.set(format!("Config.{name}"), value.clone());
        }
    }
    vars.set("Config.sitelink", site_link(def, config));
    vars.set("Today.Year", chrono::Utc::now().format("%Y").to_string());
    vars
}

fn set_setting(vars: &mut Vars, setting: &SettingDef, chosen: String) {
    let name = format!("Config.{}", setting.name);
    if setting.setting_type == "checkbox" {
        vars.set_flag(name, chosen.eq_ignore_ascii_case("true"));
    } else {
        vars.set(name, chosen);
    }
}

/// Addresses the site has moved away from give way to its current one.
fn site_link(def: &Definition, config: &HashMap<String, String>) -> String {
    let bare = |link: &str| link.trim_end_matches('/').to_string();
    let chosen = config
        .get("url")
        .or_else(|| config.get("sitelink"))
        .map(|link| bare(link))
        .filter(|link| !link.is_empty())
        .filter(|link| !def.legacylinks.iter().any(|old| bare(old) == *link));
    let link = chosen
        .or_else(|| def.links.first().map(|link| bare(link)))
        .unwrap_or_default();
    format!("{link}/")
}

fn add_query(vars: &mut Vars, def: &Definition, req: &SearchRequest, site_categories: &[String]) {
    vars.set("Query.Q", &req.query);
    let words = match episode_tag(req) {
        Some(tag) => format!("{} {tag}", req.query).trim().to_string(),
        None => req.query.clone(),
    };
    vars.set("Query.Keywords", &words);
    vars.set("Query.Type", req.search_type.query_type());
    vars.set("Query.Season", req.season.clone().unwrap_or_default());
    vars.set("Query.Ep", req.episode.clone().unwrap_or_default());
    vars.set_list("Categories", site_categories.to_vec());
    let supported = def.caps.modes.get(req.search_type.mode());
    for (key, name) in [
        ("imdbid", "Query.IMDBID"),
        ("tmdbid", "Query.TMDBID"),
        ("tvdbid", "Query.TVDBID"),
        ("tvmazeid", "Query.TVMazeID"),
    ] {
        let asked = supported.is_some_and(|params| params.iter().any(|p| p == key));
        let Some(id) = req.external_ids.get(key).filter(|_| asked) else {
            continue;
        };
        if key == "imdbid" {
            let short = id.trim_start_matches("tt");
            vars.set("Query.IMDBID", format!("tt{short}"));
            vars.set("Query.IMDBIDShort", short);
        } else {
            vars.set(name, id);
        }
    }
    let keywords = apply_filters(&words, &def.search.keywordsfilters, vars);
    vars.set("Keywords", keywords);
}

fn add_download_link(vars: &mut Vars, url: &reqwest::Url) {
    let path_and_query = &url[url::Position::BeforePath..url::Position::AfterQuery];
    vars.set("DownloadUri.AbsoluteUri", url.as_str());
    vars.set("DownloadUri.AbsolutePath", url.path());
    vars.set("DownloadUri.PathAndQuery", path_and_query);
    for (name, value) in url.query_pairs() {
        vars.set(format!("DownloadUri.Query.{name}"), value);
    }
}

fn requests(
    def: &Definition,
    vars: &Vars,
    site_categories: &[String],
) -> Result<Vec<(SearchPathDef, Request)>, EngineError> {
    let site = vars.text("Config.sitelink");
    let search = &def.search;
    let only = [SearchPathDef {
        path: search.path.clone().unwrap_or_default(),
        ..Default::default()
    }];
    let paths = if search.paths.is_empty() {
        &only[..]
    } else {
        &search.paths[..]
    };
    let mut requests: Vec<(SearchPathDef, Request)> = Vec::new();
    for path in paths.iter().filter(|p| serves(p, site_categories)) {
        let mut vars = vars.clone();
        vars.set_list("Categories", served(path, site_categories));
        let vars = &vars;
        let mut merged = IndexInputs::default();
        if path.inheritinputs != Some(false) {
            merged.extend(search.inputs.clone());
        }
        merged.extend(path.inputs.clone());
        let request = Request {
            url: address(&site, &path.path, vars)?,
            post: is_post(path.method.as_deref().or(search.method.as_deref())),
            inputs: inputs(&merged, vars, search.allow_empty_inputs),
        };
        // Pages that differ only for some searches come out the same for the rest.
        if !requests.iter().any(|(_, other)| *other == request) {
            requests.push((path.clone(), request));
        }
    }
    Ok(requests)
}

/// Whether two requests differ only in a number: pages of the same list.
fn pages_on(last: &Request, next: &Request) -> bool {
    let bare = |request: &Request| {
        let text = format!("{} {:?}", request.url, request.inputs);
        text.replace(|c: char| c.is_ascii_digit(), "")
    };
    bare(last) == bare(next)
}

/// The categories this path is for, out of those asked. One without a list is for all.
fn served(path: &SearchPathDef, site_categories: &[String]) -> Vec<String> {
    let all_but = path.categories.first().is_none_or(|c| c.as_str() == "!");
    let listed = |wanted: &String| path.categories.iter().any(|c| c.as_str() == wanted);
    let wanted = site_categories.iter();
    wanted.filter(|id| listed(id) != all_but).cloned().collect()
}

fn serves(path: &SearchPathDef, site_categories: &[String]) -> bool {
    site_categories.is_empty() || !served(path, site_categories).is_empty()
}

async fn parse(
    def: &Definition,
    path: &SearchPathDef,
    page: Arc<Page>,
    vars: &Vars,
) -> Result<Vec<CardigannResult>, EngineError> {
    let nothing_found = path.response.no_results_message.as_deref();
    if nothing_found.is_some_and(|message| {
        page.body.trim().is_empty() || (!message.is_empty() && page.body.contains(message))
    }) {
        return Ok(Vec::new());
    }
    let read = match path.response.response_type.as_deref() {
        Some("json") => extract::json_results,
        Some("xml") => extract::xml_results,
        _ if page.body.trim_start().starts_with(['[', '{']) => extract::json_results,
        _ => extract::html_results,
    };
    let (def, vars) = (def.clone(), vars.clone());
    // Parsed pages can't be held across an await, and big ones would hold up the runtime.
    tokio::task::spawn_blocking(move || read(&def, &page, &vars))
        .await
        .map_err(|e| EngineError::Parse(format!("spawn_blocking: {e}")))?
}
