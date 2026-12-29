//! A helper that passes Cloudflare's browser checks with a real browser. FlareSolverr and Byparr
//! both speak this.

use std::time::Duration;

use reqwest::{Client, Url};
use serde::Deserialize;

const PATIENCE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
pub struct Solver {
    client: Client,
    address: String,
}

pub struct Solution {
    pub browser: String,
    pub cookies: Vec<(String, String)>,
    /// The page itself, when the site answered with one.
    pub page: Option<String>,
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    status: String,
    /// Byparr explains a failure under another name.
    #[serde(default, alias = "detail")]
    message: String,
    solution: Option<Solved>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Solved {
    #[serde(default)]
    status: u16,
    #[serde(default)]
    response: String,
    #[serde(default)]
    cookies: Vec<Cookie>,
    #[serde(default)]
    user_agent: String,
}

#[derive(Deserialize)]
struct Cookie {
    name: String,
    value: String,
}

impl Solver {
    pub fn new(client: Client, address: &str) -> Self {
        let address = address.trim().trim_end_matches('/');
        let address = address.strip_suffix("/v1").unwrap_or(address);
        Self {
            client,
            address: format!("{address}/v1"),
        }
    }

    pub async fn solve(&self, url: &Url) -> Result<Solution, String> {
        let ask = serde_json::json!({
            "cmd": "request.get",
            "url": url.as_str(),
            "maxTimeout": PATIENCE.as_millis() as u64,
        });
        let response = self
            .client
            .post(&self.address)
            .timeout(PATIENCE + Duration::from_secs(15))
            .json(&ask)
            .send()
            .await
            .map_err(|e| format!("couldn't reach the solver: {}", e.without_url()))?;
        let status = response.status();
        let answer: Answer = response
            .json()
            .await
            .map_err(|_| format!("the solver answered HTTP {}", status.as_u16()))?;
        let solved = answer
            .solution
            .filter(|_| answer.status == "ok")
            .ok_or_else(|| match answer.message.trim() {
                "" => format!("the solver answered HTTP {}", status.as_u16()),
                message => message.chars().take(200).collect(),
            })?;
        let good = (200..300).contains(&solved.status) && !is_check(&solved.response);
        Ok(Solution {
            browser: solved.user_agent,
            cookies: solved
                .cookies
                .into_iter()
                .map(|c| (c.name, c.value))
                .collect(),
            page: Some(solved.response).filter(|page| good && !page.trim().is_empty()),
        })
    }
}

pub fn is_check(body: &str) -> bool {
    body.contains("<title>Just a moment...")
}
