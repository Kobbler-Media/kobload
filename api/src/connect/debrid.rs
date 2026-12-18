use serde_json::{Map, Value};
use time::OffsetDateTime;
use time::macros::format_description;
use uuid::Uuid;

use super::{CheckError, CheckResult, Tick, text};
use crate::debrid::accounts;
use crate::repositories::debrid_accounts;
use crate::state::AppState;

fn day(at: OffsetDateTime) -> String {
    at.format(format_description!(
        "[day padding:none] [month repr:short] [year]"
    ))
    .unwrap_or_else(|_| at.to_string())
}

pub(super) async fn check(
    state: &AppState,
    fields: Map<String, Value>,
    existing_id: Option<Uuid>,
) -> Result<CheckResult, CheckError> {
    let saved = match existing_id {
        Some(id) => Some(
            debrid_accounts::get(&state.pool, id)
                .await?
                .ok_or(CheckError::NotFound)?,
        ),
        None => None,
    };
    let provider_type = text(&fields, "provider_type")
        .or_else(|| saved.as_ref().map(|s| s.provider_type.clone()))
        .ok_or_else(|| CheckError::Invalid("Which debrid service is this?".into()))?;
    let api_key = text(&fields, "api_key")
        .or_else(|| {
            saved
                .as_ref()
                .filter(|s| s.provider_type == provider_type)
                .map(|s| s.api_key.clone())
        })
        .unwrap_or_default();

    let outcome = accounts::check(
        state.debrid_providers.as_ref(),
        &state.http_client,
        &provider_type,
        &api_key,
    )
    .await;
    if let Some(row) = &saved {
        accounts::record(&state.pool, row.id, &outcome).await?;
    }
    let status = match outcome {
        Ok(status) => status,
        Err(e) => return Ok(CheckResult::refused("Couldn't sign in", e)),
    };

    let mut result = CheckResult {
        ok: status.premium,
        ..Default::default()
    };
    result.ticks.push(match &status.username {
        Some(user) => Tick::ok(format!("Signed in as {user}")),
        None => Tick::ok("Signed in"),
    });
    let expires_at = accounts::expires_at(&status);
    result.ticks.push(match (status.premium, expires_at) {
        (true, Some(at)) => Tick::ok(format!("Premium until {}", day(at))),
        (true, None) => Tick::ok("Premium"),
        (false, _) => Tick::failed(
            "Not premium",
            "Without a paid plan it can't stream or download for kobload.",
        ),
    });
    result.detect("premium", status.premium);
    result.detect(
        "expires_at",
        expires_at.and_then(|at| {
            at.format(&time::format_description::well_known::Rfc3339)
                .ok()
        }),
    );
    result.detect("username", &status.username);
    Ok(result)
}
