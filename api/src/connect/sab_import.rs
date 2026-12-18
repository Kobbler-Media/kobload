//! Copies SABnzbd's usenet servers into kobload. SAB's API masks passwords, so the user types
//! each one; everything else (port, encryption, connections, order) comes from SAB.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::catalog;
use crate::repositories::{clients, usenet_servers};
use crate::state::AppState;
use crate::usenet::config::parse_date;
use crate::usenet::{SabServerSettings, sab_server_settings, same_host};

#[derive(Debug, Deserialize)]
pub struct ImportRequest {
    pub client_id: Uuid,
    #[serde(default)]
    pub servers: Option<Vec<ImportServer>>,
}

#[derive(Debug, Deserialize)]
pub struct ImportServer {
    pub host: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct Offer {
    #[serde(flatten)]
    pub server: SabServerSettings,
    pub network: Option<String>,
    pub already_added: bool,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum ImportResponse {
    Offers {
        servers: Vec<Offer>,
    },
    Created {
        created: usize,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        errors: Vec<String>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("No SABnzbd download app with that id")]
    NotSab,
    #[error("Couldn't read SABnzbd's servers: {0}")]
    Unreachable(String),
    #[error(transparent)]
    Repository(#[from] crate::repositories::RepositoryError),
}

fn already(rows: &[usenet_servers::UsenetServerRow], s: &SabServerSettings) -> bool {
    rows.iter()
        .any(|r| same_host(&r.host, &s.host) && r.username.eq_ignore_ascii_case(&s.username))
}

pub async fn import(
    state: &AppState,
    request: ImportRequest,
) -> Result<ImportResponse, ImportError> {
    let sab = clients::get_client_by_id(&state.pool, request.client_id)
        .await?
        .filter(|c| c.client_type == "sabnzbd")
        .ok_or(ImportError::NotSab)?;
    let found = sab_server_settings(&state.http_client, &sab)
        .await
        .map_err(ImportError::Unreachable)?;
    let rows = usenet_servers::list(&state.pool).await?;

    let Some(wanted) = request.servers else {
        return Ok(ImportResponse::Offers {
            servers: found
                .into_iter()
                .map(|server| Offer {
                    network: catalog::usenet_for_host(&server.host).and_then(|e| e.network.clone()),
                    already_added: already(&rows, &server),
                    server,
                })
                .collect(),
        });
    };

    let mut created = 0;
    let mut errors = Vec::new();
    let mut used = vec![false; found.len()];
    for pick in wanted {
        let Some(index) = found
            .iter()
            .enumerate()
            .position(|(i, s)| !used[i] && same_host(&s.host, &pick.host) && !already(&rows, s))
        else {
            errors.push(format!(
                "{}: already added, or not one of SABnzbd's servers",
                pick.host
            ));
            continue;
        };
        used[index] = true;
        let s = &found[index];
        if pick.password.contains(['\r', '\n']) {
            errors.push(format!(
                "{}: the password cannot contain line breaks",
                pick.host
            ));
            continue;
        }
        let input = usenet_servers::UsenetServerInput {
            name: s.name.clone(),
            host: s.host.clone(),
            port: s.port,
            tls: s.tls,
            verify_cert: s.verify_cert,
            ip_preference: "any".to_string(),
            connections: s.connections,
            priority: s.priority,
            backbone: catalog::usenet_for_host(&s.host).and_then(|e| e.network.clone()),
            retention_days: s.retention_days,
            expires_on: s.expires_on.as_deref().and_then(parse_date),
            quota_bytes: None,
            username: s.username.clone(),
            password: Some(pick.password).filter(|p| !p.is_empty()),
            account_connection_cap: None,
            enabled: s.enabled,
        };
        usenet_servers::create(&state.pool, &input).await?;
        created += 1;
    }
    Ok(ImportResponse::Created { created, errors })
}
