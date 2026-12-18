//! "Check" for the Add sheet: sign in with what the user typed, and say in ticks what worked
//! and what kobload learned (search abilities, daily limits, speed, plan, version).

mod apps;
mod debrid;
mod indexer;
pub mod sab_import;
mod usenet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::catalog::{self, Kind};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct CheckRequest {
    pub kind: String,
    #[serde(default)]
    pub catalog_id: Option<String>,
    #[serde(default)]
    pub fields: Map<String, Value>,
    #[serde(default)]
    pub existing_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Tick {
    pub ok: bool,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

impl Tick {
    pub fn ok(title: impl Into<String>) -> Self {
        Self {
            ok: true,
            title: title.into(),
            body: None,
        }
    }

    pub fn failed(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            ok: false,
            title: title.into(),
            body: Some(body.into()),
        }
    }

    pub fn with(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }
}

#[derive(Debug, Default, Serialize)]
pub struct CheckResult {
    pub ok: bool,
    pub ticks: Vec<Tick>,
    pub detected: Map<String, Value>,
}

impl CheckResult {
    fn refused(title: &str, body: impl Into<String>) -> Self {
        Self {
            ok: false,
            ticks: vec![Tick::failed(title, body)],
            detected: Map::new(),
        }
    }

    fn detect(&mut self, key: &str, value: impl Serialize) {
        if let Ok(value) = serde_json::to_value(value)
            && !value.is_null()
        {
            self.detected.insert(key.to_string(), value);
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    #[error("Unknown kind {0}")]
    UnknownKind(String),
    #[error("Unknown catalogue entry {0}")]
    UnknownEntry(String),
    #[error("Nothing saved with that id")]
    NotFound,
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Repository(#[from] crate::repositories::RepositoryError),
}

/// The catalogue's prefill under what the user typed: typed values win.
fn merged(
    kind: Kind,
    request: &CheckRequest,
    state: &AppState,
) -> Result<Map<String, Value>, CheckError> {
    let mut fields = match request.catalog_id.as_deref() {
        Some(id) => {
            catalog::find(kind, id, &state.definitions)
                .ok_or_else(|| CheckError::UnknownEntry(id.to_string()))?
                .prefill
        }
        None => Map::new(),
    };
    for (key, value) in &request.fields {
        if !blank(value) {
            fields.insert(key.clone(), value.clone());
        }
    }
    Ok(fields)
}

fn blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        _ => false,
    }
}

pub(crate) fn text(fields: &Map<String, Value>, key: &str) -> Option<String> {
    match fields.get(key)? {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub(crate) fn flag(fields: &Map<String, Value>, key: &str) -> Option<bool> {
    match fields.get(key)? {
        Value::Bool(b) => Some(*b),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

pub(crate) fn number(fields: &Map<String, Value>, key: &str) -> Option<i64> {
    match fields.get(key)? {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

pub async fn check(state: &AppState, request: &CheckRequest) -> Result<CheckResult, CheckError> {
    let kind =
        Kind::parse(&request.kind).ok_or_else(|| CheckError::UnknownKind(request.kind.clone()))?;
    let fields = merged(kind, request, state)?;
    match kind {
        Kind::Usenet => usenet::check(state, fields, request.existing_id).await,
        Kind::Indexer | Kind::TorrentSite => {
            indexer::check(state, kind, fields, request.existing_id).await
        }
        Kind::Debrid => debrid::check(state, fields, request.existing_id).await,
        Kind::App => apps::check(state, fields, request.existing_id).await,
    }
}

pub(crate) fn speed_label(bps: u64) -> String {
    const MB: f64 = 1_000_000.0;
    let mbps = bps as f64 / MB;
    if mbps >= 10.0 {
        format!("{mbps:.0} MB/s")
    } else {
        format!("{mbps:.1} MB/s")
    }
}
