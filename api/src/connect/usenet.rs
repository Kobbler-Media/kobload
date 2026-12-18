use serde_json::{Map, Value};
use uuid::Uuid;

use super::{CheckError, CheckResult, Tick, flag, number, speed_label, text};
use crate::catalog;
use crate::repositories::usenet_servers;
use crate::state::AppState;
use crate::usenet::{ProbeTarget, probe_with_speed, same_host};

fn network_of(host: &str, backbone: Option<&str>) -> Option<String> {
    backbone
        .map(str::to_string)
        .or_else(|| catalog::usenet_for_host(host).and_then(|e| e.network.clone()))
}

pub(super) async fn check(
    state: &AppState,
    fields: Map<String, Value>,
    existing_id: Option<Uuid>,
) -> Result<CheckResult, CheckError> {
    let host =
        text(&fields, "host").ok_or_else(|| CheckError::Invalid("A server needs a host".into()))?;
    let tls = flag(&fields, "tls").unwrap_or(true);
    let port = number(&fields, "port").unwrap_or(if tls { 563 } else { 119 });
    let port = u16::try_from(port)
        .map_err(|_| CheckError::Invalid(format!("Port {port} is out of range")))?;
    let verify_cert = flag(&fields, "verify_cert").unwrap_or(true);
    let username = text(&fields, "username").unwrap_or_default();
    let saved = match existing_id {
        Some(id) => Some(
            usenet_servers::get(&state.pool, id)
                .await?
                .ok_or(CheckError::NotFound)?,
        ),
        None => None,
    };
    let password = match (text(&fields, "password"), &saved) {
        (Some(typed), _) => typed,
        (None, Some(row))
            if row.password.is_empty()
                || (same_host(&row.host, &host)
                    && i32::from(port) == row.port
                    && row.tls == tls
                    && (verify_cert || !row.verify_cert)) =>
        {
            row.password.clone()
        }
        // The saved password is only ever sent to the endpoint it was saved for.
        (None, Some(_)) => {
            return Ok(CheckResult::refused(
                "Enter the password again",
                "The server changed, so the saved password is not sent to it.",
            ));
        }
        (None, None) => String::new(),
    };
    if [username.as_str(), password.as_str()]
        .iter()
        .any(|v| v.contains(['\r', '\n']))
    {
        return Err(CheckError::Invalid(
            "The username and password cannot contain line breaks".into(),
        ));
    }

    let target = ProbeTarget {
        host: &host,
        port,
        tls,
        verify_cert,
        username: &username,
        password: &password,
    };
    let report = match probe_with_speed(&target).await {
        Ok(report) => report,
        Err(e) => return Ok(CheckResult::refused("Couldn't sign in", e)),
    };

    let mut result = CheckResult {
        ok: true,
        ..Default::default()
    };
    let mut signed_in = Tick::ok(format!("Signed in to {host}"));
    if !report.greeting.is_empty() {
        signed_in = signed_in.with(report.greeting.clone());
    }
    result.ticks.push(signed_in);
    result.detect("greeting", &report.greeting);
    match report.speed {
        Ok(sample) => {
            let bps = sample.bytes_per_second();
            result.ticks.push(
                Tick::ok(format!("Test download: {}", speed_label(bps)))
                    .with("One article on one connection; all connections together go faster."),
            );
            result.detect("test_speed_bps", bps);
        }
        Err(reason) => result
            .ticks
            .push(Tick::failed("Couldn't time a test download", reason)),
    }

    let entry = catalog::usenet_for_host(&host);
    if let Some(connections) = entry
        .and_then(|e| e.limits.as_ref())
        .and_then(|l| l.connections)
    {
        result.ticks.push(Tick::ok(format!(
            "Up to {connections} connections on this plan"
        )));
        result.detect("connections", connections);
    }
    let backbone = text(&fields, "backbone");
    if let Some(network) = network_of(&host, backbone.as_deref()) {
        let others: Vec<String> = usenet_servers::list(&state.pool)
            .await?
            .into_iter()
            .filter(|r| Some(r.id) != existing_id)
            .filter(|r| {
                network_of(&r.host, r.backbone.as_deref())
                    .is_some_and(|n| n.eq_ignore_ascii_case(&network))
            })
            .map(|r| r.name)
            .collect();
        if !others.is_empty() {
            result.ticks.push(
                Tick::ok(format!("Same network as {}", others.join(", "))).with(
                    "Articles missing there will be missing here too, so it adds little as a backup.",
                ),
            );
        }
        result.detect("network", &network);
        result.detect("same_network_as", others);
    }
    Ok(result)
}
