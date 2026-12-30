//! Signing in as a definition describes: a cookie from the settings, or a form.

use std::sync::atomic::Ordering;

use dom_query::Document;
use indexmap::IndexMap;
use reqwest::Url;

use crate::definition::{Definition, IndexInputs, Login, SelectorBlock};
use crate::engine::EngineError;
use crate::extract::{refused, value};
use crate::html::{read, Matchers};
use crate::http::{address, inputs, Page, Request, Session};
use crate::template::{render, Vars};

#[derive(Debug, Clone, thiserror::Error)]
pub enum LoginError {
    #[error("unsupported login method: {0}")]
    UnsupportedMethod(String),
    #[error("missing config: {0}")]
    MissingConfig(String),
    #[error("login failed: {0}")]
    LoginFailed(String),
    #[error("login test failed: {0}")]
    TestFailed(String),
}

/// Signs in unless that was done since `after`, and returns the number of the sign-in that holds.
pub async fn sign_in(
    session: &Session<'_>,
    def: &Definition,
    vars: &Vars,
    after: u64,
) -> Result<u64, EngineError> {
    let Some(login) = &def.login else {
        return Ok(after);
    };
    let mut state = session.state.sign_in.lock().await;
    if state.count > after {
        return Ok(state.count);
    }
    if let Some(error) = state.still_refused() {
        return Err(error.into());
    }
    let session = &session.for_login(def, vars);
    let done = match perform(session, login, vars).await {
        Ok(()) => test(session, login, vars).await,
        failed => failed,
    };
    if let Err(EngineError::Login(error)) = &done {
        state.refuse(error);
    }
    done?;
    state.count += 1;
    Ok(state.count)
}

async fn perform(session: &Session<'_>, login: &Login, vars: &Vars) -> Result<(), EngineError> {
    let site = address(&vars.text("Config.sitelink"), "", vars)?;
    for cookie in &login.cookies {
        session.state.add_cookies(&render(cookie, vars), &site);
    }
    let path = login.path.as_deref().unwrap_or_default();
    let url = address(site.as_str(), path, vars)?;
    match login.method.as_deref().unwrap_or("form") {
        "cookie" => {
            let cookie = match login.inputs.get("cookie") {
                Some(template) => render(template, vars),
                None => vars.text("Config.cookie"),
            };
            if cookie.trim().is_empty() {
                return Err(LoginError::MissingConfig("cookie".to_string()).into());
            }
            session.state.add_cookies(&cookie, &site);
            Ok(())
        }
        method @ ("post" | "get") => {
            let request = Request {
                url,
                post: method == "post",
                inputs: inputs(&login.inputs, vars, true),
            };
            submit(session, &request, login, vars).await
        }
        "form" => {
            let page = session.send(&Request::get(url)).await?;
            let form = filled_form(&page, login, vars)?;
            submit(&session.following(&page.url), &form, login, vars).await
        }
        method => Err(LoginError::UnsupportedMethod(method.to_string()).into()),
    }
}

async fn submit(
    session: &Session<'_>,
    request: &Request,
    login: &Login,
    vars: &Vars,
) -> Result<(), EngineError> {
    let page = session.fetch(request).await?;
    let said = {
        let document = Document::from(page.body.as_str());
        refused(&document, &login.error, vars, &mut Matchers::default())
    };
    let said = said.or_else(|| {
        matches!(page.status.as_u16(), 401 | 403)
            .then(|| format!("the site answered HTTP {}", page.status.as_u16()))
    });
    match said {
        Some(message) => Err(LoginError::LoginFailed(message).into()),
        None => page.check_status(),
    }
}

/// The login form as a browser would send it, with our details in it.
fn filled_form(page: &Page, login: &Login, vars: &Vars) -> Result<Request, EngineError> {
    let document = Document::from(page.body.as_str());
    let mut matchers = Matchers::default();
    let captcha = login.captcha.as_ref().and_then(|c| c.selector.as_deref());
    if captcha.is_some_and(|selector| {
        matchers
            .get(selector)
            .is_some_and(|m| document.select_matcher(m).exists())
    }) {
        return Err(LoginError::LoginFailed(
            "the site wants a captcha solved, which kobload can't do".to_string(),
        )
        .into());
    }
    let form = matchers
        .get(login.form.as_deref().unwrap_or("form"))
        .map(|matcher| document.select_single_matcher(matcher))
        .filter(|form| form.exists())
        .ok_or_else(|| LoginError::LoginFailed("no login form on the page".to_string()))?;

    let mut fields: IndexMap<String, String> = IndexMap::new();
    for input in form.select("input[name]").iter() {
        let kind = input.attr_or("type", "").to_lowercase();
        let left_out = input.has_attr("disabled")
            || (matches!(kind.as_str(), "checkbox" | "radio") && !input.has_attr("checked"));
        if !left_out {
            let default = if kind == "checkbox" { "on" } else { "" };
            fields.insert(
                input.attr_or("name", "").to_string(),
                input.attr_or("value", default).to_string(),
            );
        }
    }
    let ours: IndexInputs = login
        .inputs
        .iter()
        .filter_map(|(name, input)| {
            if !login.selectors {
                return Some((name.clone(), input.clone()));
            }
            let element = document.select_single_matcher(matchers.get(name)?);
            Some((element.attr("name")?.to_string(), input.clone()))
        })
        .collect();
    fields.extend(inputs(&ours, vars, true));
    for (name, block) in &login.selectorinputs {
        let found = value(block, vars, |b| {
            read(document.root(), b, vars, &mut matchers)
        });
        match found {
            Some(found) => {
                fields.insert(name.clone(), found);
            }
            None if block.optional => {}
            None => {
                return Err(LoginError::LoginFailed(format!(
                    "'{name}' is missing from the login page"
                ))
                .into())
            }
        }
    }
    let action = form.attr("action").map(|action| action.to_string());
    let target = login.submitpath.clone().or(action).unwrap_or_default();
    let url = page
        .url
        .join(target.trim())
        .map_err(|e| LoginError::LoginFailed(format!("bad form address: {e}")))?;
    Ok(Request {
        url,
        post: true,
        inputs: fields.into_iter().collect(),
    })
}

async fn test(session: &Session<'_>, login: &Login, vars: &Vars) -> Result<(), EngineError> {
    let Some(test) = &login.test else {
        return Ok(());
    };
    let url = address(&vars.text("Config.sitelink"), &test.path, vars)?;
    let page = session.send(&Request::get(url.clone())).await?;
    if on_login_page(&page, &url, login, vars) || !shows_us_signed_in(&page, login, vars) {
        return Err(
            LoginError::TestFailed("the site doesn't show us as signed in".to_string()).into(),
        );
    }
    Ok(())
}

/// Whether a page that held nothing useful says the site has forgotten us.
pub fn signed_out(
    session: &Session<'_>,
    def: &Definition,
    page: &Page,
    asked: &Url,
    vars: &Vars,
) -> bool {
    let Some(login) = &def.login else {
        return false;
    };
    matches!(page.status.as_u16(), 401 | 403)
        || on_login_page(page, asked, login, vars)
        || (!session.state.unmarked.load(Ordering::Relaxed)
            && is_html(&page.body)
            && !shows_us_signed_in(page, login, vars))
}

/// After a fresh sign-in that passed its test: a page still without the mark never has it.
pub fn still_signed_out(
    session: &Session<'_>,
    def: &Definition,
    page: &Page,
    asked: &Url,
    vars: &Vars,
) -> bool {
    let login = def.login.as_ref();
    if login.is_some_and(|login| on_login_page(page, asked, login, vars)) {
        return true;
    }
    session.state.unmarked.store(true, Ordering::Relaxed);
    false
}

fn on_login_page(page: &Page, asked: &Url, login: &Login, vars: &Vars) -> bool {
    let path = login.path.as_deref().filter(|path| !path.is_empty());
    path.and_then(|path| address(&vars.text("Config.sitelink"), path, vars).ok())
        .is_some_and(|login| page.url.path() == login.path() && page.url.path() != asked.path())
}

fn shows_us_signed_in(page: &Page, login: &Login, vars: &Vars) -> bool {
    let Some(selector) = login.test.as_ref().and_then(|test| test.selector.clone()) else {
        return true;
    };
    let block = SelectorBlock {
        selector: Some(selector),
        ..Default::default()
    };
    let document = Document::from(page.body.as_str());
    read(document.root(), &block, vars, &mut Matchers::default()).is_some()
}

fn is_html(body: &str) -> bool {
    let start = body.trim_start_matches('\u{feff}').trim_start();
    start.starts_with('<') && !start.starts_with("<?xml") && !start.starts_with("<rss")
}
