//! The Troubleshoot health check: one list across every subsystem, each problem said in a
//! sentence, with a fix where kobload can do one itself.

pub mod fix;

use std::path::Path;
use std::time::Duration;

use futures::future::join_all;
use serde::Serialize;
use time::OffsetDateTime;

use crate::repositories::{
    clients, debrid_accounts, health as repo, usenet_servers, watch as watch_repo,
};
use crate::services::story::types::Tone;
use crate::state::AppState;

const CLIENT_TIMEOUT: Duration = Duration::from_secs(5);
const LOW_DISK_BYTES: u64 = 10 * 1024 * 1024 * 1024;
const FULL_DISK_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct Fix {
    pub label: String,
    pub action: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub area: &'static str,
    pub tone: Tone,
    pub title: String,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<Fix>,
}

impl Check {
    fn new(
        area: &'static str,
        tone: Tone,
        title: impl Into<String>,
        body: impl Into<String>,
    ) -> Self {
        Self {
            area,
            tone,
            title: title.into(),
            body: body.into(),
            fix: None,
        }
    }

    fn fix(mut self, label: &str, action: impl Into<String>) -> Self {
        self.fix = Some(Fix {
            label: label.to_string(),
            action: action.into(),
        });
        self
    }
}

#[derive(Debug, Serialize)]
pub struct Report {
    #[serde(with = "time::serde::rfc3339")]
    pub checked_at: OffsetDateTime,
    pub checks: Vec<Check>,
}

fn plural(n: impl Into<i64>, one: &str, many: &str) -> String {
    let n = n.into();
    format!("{n} {}", if n == 1 { one } else { many })
}

fn days_until(at: OffsetDateTime, now: OffsetDateTime) -> i64 {
    (at - now).whole_days()
}

pub async fn report(state: &AppState) -> Report {
    let now = OffsetDateTime::now_utc();
    let mut checks = Vec::new();
    checks.push(database(state).await);
    checks.push(if state.nats.is_available() {
        Check::new("bus", Tone::Ok, "Message bus connected", "Background jobs and Kobbler's messages get through.")
    } else {
        Check::new(
            "bus",
            Tone::Err,
            "Message bus not connected",
            "Scheduled searches, account checks and Kobbler's import answers are off until NATS is reachable.",
        )
    });
    checks.extend(usenet(state, now).await);
    checks.extend(sources(state, now).await);
    checks.extend(debrid(state, now).await);
    checks.extend(kobbler(state).await);
    checks.extend(apps(state).await);
    checks.extend(disks(state).await);
    checks.extend(failures(state).await);
    Report {
        checked_at: now,
        checks,
    }
}

async fn database(state: &AppState) -> Check {
    match repo::ping(&state.pool).await {
        Ok(()) => Check::new(
            "database",
            Tone::Ok,
            "Database answering",
            "Postgres is reachable.",
        ),
        Err(e) => Check::new(
            "database",
            Tone::Err,
            "Database not answering",
            e.to_string(),
        ),
    }
}

async fn usenet(state: &AppState, now: OffsetDateTime) -> Vec<Check> {
    let rows = match usenet_servers::list(&state.pool).await {
        Ok(rows) => rows,
        Err(e) => {
            return vec![Check::new(
                "usenet",
                Tone::Err,
                "Couldn't read usenet accounts",
                e.to_string(),
            )];
        }
    };
    let enabled: Vec<_> = rows.iter().filter(|r| r.enabled).collect();
    if enabled.is_empty() {
        return Vec::new();
    }
    let mut checks = Vec::new();
    if state.debrid_providers.usenet_engine().is_none() {
        checks.push(Check::new(
            "usenet",
            Tone::Warn,
            "The usenet engine isn't set up",
            "Usenet accounts are saved, but no engine is configured to use them.",
        ));
    }
    let today = now.date();
    for row in &enabled {
        let Some(expires) = row.expires_on else {
            continue;
        };
        let left = (expires - today).whole_days();
        if left < 0 {
            checks.push(Check::new(
                "usenet",
                Tone::Err,
                format!("{} has expired", row.name),
                format!("The account ran out on {expires}. Renew it or turn it off."),
            ));
        } else if left <= 14 {
            checks.push(Check::new(
                "usenet",
                Tone::Warn,
                format!("{} expires in {}", row.name, plural(left, "day", "days")),
                format!("The account runs out on {expires}."),
            ));
        }
    }
    if checks.is_empty() {
        checks.push(Check::new(
            "usenet",
            Tone::Ok,
            format!(
                "{} ready",
                plural(enabled.len() as i64, "usenet account", "usenet accounts")
            ),
            "None expire in the next two weeks.",
        ));
    }
    checks
}

async fn sources(state: &AppState, now: OffsetDateTime) -> Vec<Check> {
    let rows = match watch_repo::list_indexer_sources(&state.pool).await {
        Ok(rows) => rows,
        Err(e) => {
            return vec![Check::new(
                "sources",
                Tone::Err,
                "Couldn't read search sites",
                e.to_string(),
            )];
        }
    };
    let enabled: Vec<_> = rows.iter().filter(|r| r.enabled).collect();
    if enabled.is_empty() {
        return vec![Check::new(
            "sources",
            Tone::Warn,
            "Nowhere to search",
            "Add a usenet index or a torrent site so wants can be found.",
        )];
    }
    let mut checks = Vec::new();
    for s in &enabled {
        let reset = format!("reset_indexer:{}", s.id);
        if s.auth_failed_at.is_some() {
            checks.push(
                Check::new(
                    "sources",
                    Tone::Err,
                    format!("{} refused the login", s.name),
                    "The key or password was turned down, so nothing is searched there until it's fixed.",
                )
                .fix("Try again", reset),
            );
        } else if s.consecutive_failures > 3 {
            checks.push(
                Check::new(
                    "sources",
                    Tone::Err,
                    format!("{} isn't answering", s.name),
                    format!(
                        "{} in a row. Last error: {}",
                        plural(s.consecutive_failures, "failure", "failures"),
                        s.last_error.as_deref().unwrap_or("none recorded")
                    ),
                )
                .fix("Try again now", reset),
            );
        } else if s.consecutive_failures > 0 {
            checks.push(
                Check::new(
                    "sources",
                    Tone::Warn,
                    format!("{} failed recently", s.name),
                    s.last_error
                        .clone()
                        .unwrap_or_else(|| "It may be busy.".to_string()),
                )
                .fix("Try again now", reset),
            );
        } else if let Some(until) = s.rate_limited_until.filter(|u| *u > now) {
            checks.push(Check::new(
                "sources",
                Tone::Warn,
                format!("{} asked us to slow down", s.name),
                format!(
                    "Searches there wait for about {} more minutes.",
                    (until - now).whole_minutes().max(1)
                ),
            ));
        } else if let Some(limit) = s.api_limit_daily.filter(|l| *l > 0)
            && s.api_calls_today * 10 >= limit * 9
        {
            checks.push(Check::new(
                "sources",
                Tone::Warn,
                format!("{} is near its daily limit", s.name),
                format!("{} of {limit} searches used today.", s.api_calls_today),
            ));
        }
    }
    if checks.is_empty() {
        checks.push(Check::new(
            "sources",
            Tone::Ok,
            format!(
                "All {} answering",
                plural(enabled.len() as i64, "search site", "search sites")
            ),
            "No failures, sign-in problems or limits reached.",
        ));
    }
    checks
}

async fn debrid(state: &AppState, now: OffsetDateTime) -> Vec<Check> {
    let rows = match debrid_accounts::list(&state.pool).await {
        Ok(rows) => rows,
        Err(e) => {
            return vec![Check::new(
                "debrid",
                Tone::Err,
                "Couldn't read debrid accounts",
                e.to_string(),
            )];
        }
    };
    let mut checks = Vec::new();
    let enabled: Vec<_> = rows
        .iter()
        .filter(|r| r.enabled && r.provider_type != "usenet")
        .collect();
    for row in &enabled {
        let s = &row.status;
        let check = if let Some(error) = &s.error {
            Check::new(
                "debrid",
                Tone::Err,
                format!("Couldn't check {}", row.name),
                error.clone(),
            )
            .fix("Check again", "check_debrid")
        } else if s
            .checked_at
            .is_none_or(|at| now - at > time::Duration::days(2))
        {
            Check::new(
                "debrid",
                Tone::Warn,
                format!("{} hasn't been checked lately", row.name),
                "kobload doesn't know whether the plan is still active.",
            )
            .fix("Check now", "check_debrid")
        } else if s.premium == Some(false) {
            Check::new(
                "debrid",
                Tone::Err,
                format!("{} isn't premium", row.name),
                "Without a paid plan it can't stream or download for kobload.",
            )
        } else if let Some(at) = s.expires_at.filter(|at| days_until(*at, now) <= 7) {
            let left = days_until(at, now);
            if left < 0 {
                Check::new(
                    "debrid",
                    Tone::Err,
                    format!("{} has expired", row.name),
                    "Renew the plan to stream again.",
                )
            } else {
                Check::new(
                    "debrid",
                    Tone::Warn,
                    format!("{} expires in {}", row.name, plural(left, "day", "days")),
                    "Renew it to keep streaming without a gap.",
                )
            }
        } else {
            continue;
        };
        checks.push(check);
    }
    if checks.is_empty() && !enabled.is_empty() {
        checks.push(Check::new(
            "debrid",
            Tone::Ok,
            format!(
                "{} premium",
                plural(enabled.len() as i64, "debrid account", "debrid accounts")
            ),
            "None expire in the next week.",
        ));
    }
    checks
}

async fn kobbler(state: &AppState) -> Vec<Check> {
    let mut checks = Vec::new();
    match repo::undelivered_count(&state.pool).await {
        Ok(0) => checks.push(Check::new(
            "kobbler",
            Tone::Ok,
            "Kobbler hears about every download",
            "Nothing is stuck waiting to be sent.",
        )),
        Ok(n) => checks.push(
            Check::new(
                "kobbler",
                Tone::Err,
                format!(
                    "{} never reached Kobbler",
                    plural(n, "download", "downloads")
                ),
                "kobload gave up after ten tries. Kobbler may have been down or unreachable.",
            )
            .fix("Send them again", "resend_deliveries"),
        ),
        Err(e) => checks.push(Check::new(
            "kobbler",
            Tone::Err,
            "Couldn't read deliveries",
            e.to_string(),
        )),
    }
    if let Ok(n) = repo::unconfirmed_count(&state.pool).await
        && n > 0
    {
        checks.push(Check::new(
            "kobbler",
            Tone::Warn,
            format!("Kobbler hasn't confirmed {}", plural(n, "download", "downloads")),
            "They were sent over an hour ago but Kobbler never said it added them. Its answers come over the message bus.",
        ));
    }
    checks
}

async fn apps(state: &AppState) -> Vec<Check> {
    let rows = match clients::list_clients(&state.pool).await {
        Ok(rows) => rows,
        Err(e) => {
            return vec![Check::new(
                "apps",
                Tone::Err,
                "Couldn't read download apps",
                e.to_string(),
            )];
        }
    };
    let tests = rows.iter().filter(|c| c.enabled).map(|client| async move {
        let Some(handler) = state.download_clients.get(&client.client_type) else {
            return Check::new(
                "apps",
                Tone::Err,
                format!("{} is an unknown kind of app", client.name),
                client.client_type.clone(),
            );
        };
        match tokio::time::timeout(
            CLIENT_TIMEOUT,
            handler.test_connection(&state.http_client, client),
        )
        .await
        {
            Ok(r) if r.success => Check::new(
                "apps",
                Tone::Ok,
                format!("{} answering", client.name),
                r.message,
            ),
            Ok(r) => Check::new(
                "apps",
                Tone::Err,
                format!("{} isn't answering", client.name),
                r.message,
            ),
            Err(_) => Check::new(
                "apps",
                Tone::Err,
                format!("{} isn't answering", client.name),
                "No answer within 5 seconds.",
            ),
        }
    });
    join_all(tests).await
}

async fn disks(state: &AppState) -> Vec<Check> {
    let Ok(rows) = clients::list_clients(&state.pool).await else {
        return Vec::new();
    };
    let mut dirs: Vec<String> = rows
        .into_iter()
        .filter(|c| c.enabled)
        .filter_map(|c| c.download_dir)
        .filter(|d| Path::new(d).is_dir())
        .collect();
    dirs.sort();
    dirs.dedup();
    dirs.into_iter()
        .filter_map(|dir| {
            let stat = rustix::fs::statvfs(Path::new(&dir)).ok()?;
            let free = stat.f_bavail.saturating_mul(stat.f_frsize);
            let gb = free as f64 / 1e9;
            Some(if free < FULL_DISK_BYTES {
                Check::new(
                    "disk",
                    Tone::Err,
                    format!("{dir} is almost full"),
                    format!("{gb:.1} GB free. Downloads will fail."),
                )
            } else if free < LOW_DISK_BYTES {
                Check::new(
                    "disk",
                    Tone::Warn,
                    format!("{dir} is getting full"),
                    format!("{gb:.1} GB free."),
                )
            } else {
                Check::new(
                    "disk",
                    Tone::Ok,
                    format!("{dir} has room"),
                    format!("{gb:.0} GB free."),
                )
            })
        })
        .collect()
}

// Fake and broken releases show up as a run of failed downloads.
async fn failures(state: &AppState) -> Vec<Check> {
    let Ok(day) = repo::last_day_outcomes(&state.pool).await else {
        return Vec::new();
    };
    let total = day.finished + day.failed;
    if day.failed >= 5 && day.failed * 10 >= total * 3 {
        vec![Check::new(
            "downloads",
            Tone::Warn,
            format!("{} of {} downloads failed today", day.failed, total),
            "That's unusually many. Look at Downloads, Problems for fakes or a broken account.",
        )]
    } else {
        Vec::new()
    }
}
