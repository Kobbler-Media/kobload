//! Signing in as a definition describes: a cookie from the settings, or a form.

use std::collections::HashMap;

use dom_query::Document;
use reqwest::{Client, Response};

use crate::definition::{Definition, Login};
use crate::engine::EngineError;
use crate::extract::refused;
use crate::html::{read, Matchers};
use crate::http::{address, inputs, network, Request, Session};
use crate::template::{render, Vars};

#[derive(Debug, thiserror::Error)]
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

/// Signs in, and returns the cookie to send from then on if there is one.
pub async fn perform_login(
    client: &Client,
    def: &Definition,
    vars: &Vars,
) -> Result<Option<String>, EngineError> {
    let Some(login) = &def.login else {
        return Ok(None);
    };
    match login.method.as_deref().unwrap_or("post") {
        "cookie" => Ok(Some(cookie(login, vars)?)),
        "post" => submit(client, login, vars, true).await,
        "get" => submit(client, login, vars, false).await,
        "form" => form(client, login, vars).await,
        method => Err(LoginError::UnsupportedMethod(method.to_string()).into()),
    }
}

/// Test that login is working by fetching the test page.
pub async fn test_login(
    session: &Session<'_>,
    def: &Definition,
    vars: &Vars,
) -> Result<(), EngineError> {
    let Some(test) = def.login.as_ref().and_then(|l| l.test.as_ref()) else {
        return Ok(());
    };
    let page = session
        .send(&Request {
            url: address(&vars.text("Config.sitelink"), &test.path, vars)?,
            post: false,
            inputs: Vec::new(),
        })
        .await?;
    let Some(selector) = &test.selector else {
        return Ok(());
    };
    let document = Document::from(page.body.as_str());
    let block = crate::definition::SelectorBlock {
        selector: Some(selector.clone()),
        ..Default::default()
    };
    read(document.root(), &block, vars, &mut Matchers::default())
        .map(|_| ())
        .ok_or_else(|| {
            LoginError::TestFailed("the site doesn't show us as signed in".to_string()).into()
        })
}

fn cookie(login: &Login, vars: &Vars) -> Result<String, LoginError> {
    let cookie = match login.inputs.get("cookie") {
        Some(template) => render(template, vars),
        None => vars.text("Config.cookie"),
    };
    if cookie.trim().is_empty() {
        return Err(LoginError::MissingConfig("cookie".to_string()));
    }
    Ok(cookie.trim().to_string())
}

async fn submit(
    client: &Client,
    login: &Login,
    vars: &Vars,
    post: bool,
) -> Result<Option<String>, EngineError> {
    let path = login.path.as_deref().unwrap_or_default();
    let url = address(&vars.text("Config.sitelink"), path, vars)?;
    let fields = inputs(&login.inputs, vars);
    let request = if post {
        client.post(url).form(&fields)
    } else {
        client.get(url).query(&fields)
    };
    finish(request.send().await.map_err(network)?, login, vars).await
}

async fn form(client: &Client, login: &Login, vars: &Vars) -> Result<Option<String>, EngineError> {
    let path = login.path.as_deref().unwrap_or_default();
    let url = address(&vars.text("Config.sitelink"), path, vars)?;
    let page = client.get(url.clone()).send().await.map_err(network)?;
    let first_cookie = cookies(&page);
    let body = page.text().await.map_err(network)?;
    let (action, mut fields) = form_fields(&body, login.form.as_deref().unwrap_or("form"))?;
    fields.extend(inputs(&login.inputs, vars));

    let target = login.submitpath.as_deref().or(action.as_deref());
    let target = target
        .map_or(Ok(url.clone()), |t| url.join(t))
        .map_err(|e| LoginError::LoginFailed(format!("bad form address: {e}")))?;
    let mut request = client.post(target).form(&fields);
    if let Some(cookie) = &first_cookie {
        request = request.header("Cookie", cookie);
    }
    let after = finish(request.send().await.map_err(network)?, login, vars).await?;
    let all: Vec<String> = first_cookie.into_iter().chain(after).collect();
    Ok((!all.is_empty()).then(|| all.join("; ")))
}

fn form_fields(
    body: &str,
    selector: &str,
) -> Result<(Option<String>, HashMap<String, String>), LoginError> {
    let document = Document::from(body);
    let mut matchers = Matchers::default();
    let form = matchers
        .get(selector)
        .map(|matcher| document.select_single_matcher(matcher))
        .filter(|form| form.exists())
        .ok_or_else(|| LoginError::LoginFailed("form not found".to_string()))?;
    let fields = form
        .select("input[name]")
        .iter()
        .map(|input| {
            (
                input.attr_or("name", "").to_string(),
                input.attr_or("value", "").to_string(),
            )
        })
        .collect();
    Ok((form.attr("action").map(|a| a.to_string()), fields))
}

async fn finish(resp: Response, login: &Login, vars: &Vars) -> Result<Option<String>, EngineError> {
    let status = resp.status();
    if !status.is_success() && !status.is_redirection() {
        return Err(LoginError::LoginFailed(format!("HTTP {}", status.as_u16())).into());
    }
    let cookie = cookies(&resp);
    let body = resp.text().await.map_err(network)?;
    let document = Document::from(body.as_str());
    match refused(&document, &login.error, vars, &mut Matchers::default()) {
        Some(message) => Err(LoginError::LoginFailed(message).into()),
        None => Ok(cookie),
    }
}

fn cookies(resp: &Response) -> Option<String> {
    let cookies: Vec<String> = resp
        .cookies()
        .map(|c| format!("{}={}", c.name(), c.value()))
        .collect();
    (!cookies.is_empty()).then(|| cookies.join("; "))
}
