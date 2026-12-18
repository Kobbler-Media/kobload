//! The bug-report zip: health, recent events and settings, with every secret taken out.

use std::io::{Cursor, Write};
use std::sync::LazyLock;

use serde_json::{Map, Value, json};
use zip::write::SimpleFileOptions;

use crate::health;
use crate::repositories::{RepositoryError, diagnostics as repo};
use crate::state::AppState;

const EVENTS: i64 = 1000;
const REMOVED: &str = "[removed]";
const NOT_SECRET_KEYS: [&str; 7] = [
    "release_key",
    "cache_key",
    "dedup_key",
    "scope_key",
    "episode_key",
    "media_key",
    "idempotency_key",
];

static SECRET_IN_URL: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r#"(?i)((?:api_?key|token|password|passkey|pass|key|secret|auth)=)[^&\s"']+"#)
        .expect("static regex")
});
static USERINFO: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r#"(://)[^/@\s"']+@"#).expect("static regex"));

fn secret_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    key == "key"
        || (key.ends_with("_key") && !NOT_SECRET_KEYS.iter().any(|k| key.ends_with(k)))
        || [
            "pass",
            "secret",
            "token",
            "apikey",
            "cookie",
            "credential",
            "authorization",
            "session",
        ]
        .iter()
        .any(|w| key.contains(w))
}

/// Blanks secret-named fields, and gathers their values so they can be scrubbed wherever else
/// they were copied (an event message quoting a URL, a settings blob).
fn redact(value: &mut Value, found: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, v) in map.iter_mut() {
                if secret_key(key) && !v.is_null() && !matches!(v, Value::Bool(_)) {
                    collect(v, found);
                    *v = Value::String(REMOVED.to_string());
                } else {
                    redact(v, found);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| redact(v, found)),
        _ => {}
    }
}

fn collect(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::String(s) if s.len() >= 4 => found.push(s.clone()),
        Value::Number(n) if n.to_string().len() >= 6 => found.push(n.to_string()),
        Value::Array(items) => items.iter().for_each(|v| collect(v, found)),
        Value::Object(map) => map.values().for_each(|v| collect(v, found)),
        _ => {}
    }
}

fn scrub(text: &str, secrets: &[String]) -> String {
    let text = SECRET_IN_URL.replace_all(text, |c: &regex::Captures| format!("{}{REMOVED}", &c[1]));
    let mut text = USERINFO
        .replace_all(&text, |c: &regex::Captures| format!("{}{REMOVED}@", &c[1]))
        .into_owned();
    for secret in secrets {
        text = text.replace(secret.as_str(), REMOVED);
    }
    text
}

fn zip_error(e: impl std::fmt::Display) -> RepositoryError {
    RepositoryError::Database(sqlx::Error::Protocol(e.to_string()))
}

pub async fn bundle(state: &AppState) -> Result<Vec<u8>, RepositoryError> {
    let mut secrets = Vec::new();
    if let Some(key) = &state.api_key {
        secrets.push(key.clone());
    }
    let mut settings = Map::new();
    for (table, mut rows) in repo::settings_tables(&state.pool).await? {
        redact(&mut rows, &mut secrets);
        settings.insert(table.to_string(), rows);
    }
    let mut events = repo::recent_events(&state.pool, EVENTS).await?;
    redact(&mut events, &mut secrets);
    let mut report = serde_json::to_value(health::report(state).await).unwrap_or_default();
    redact(&mut report, &mut secrets);
    // Longest first, so a secret that contains another is removed whole.
    secrets.sort_by_key(|s| std::cmp::Reverse(s.len()));
    secrets.dedup();

    let about = json!({
        "app": "kobload",
        "version": env!("CARGO_PKG_VERSION"),
        "generated_at": time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
    });
    let files = [
        ("about.json", about),
        ("health.json", report),
        ("events.json", events),
        ("settings.json", Value::Object(settings)),
    ];
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, value) in files {
        let text = serde_json::to_string_pretty(&value).unwrap_or_default();
        zip.start_file(name, SimpleFileOptions::default())
            .map_err(zip_error)?;
        zip.write_all(scrub(&text, &secrets).as_bytes())
            .map_err(zip_error)?;
    }
    zip.finish().map(Cursor::into_inner).map_err(zip_error)
}
