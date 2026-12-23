//! The debrid account's plan and expiry, kept so the health check and the connection strip
//! can warn before an account lapses without asking the provider on every page load.

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tracing::warn;

use super::{DebridAccountStatus, DebridProviderResolver};
use crate::repositories::RepositoryError;
use crate::repositories::debrid_accounts::{self as repo, DebridAccountRow};
use crate::vpn::{Traffic, via};

pub fn expires_at(status: &DebridAccountStatus) -> Option<OffsetDateTime> {
    status
        .expiration
        .as_deref()
        .and_then(|s| OffsetDateTime::parse(s, &Rfc3339).ok())
}

pub async fn check(
    resolver: &dyn DebridProviderResolver,
    http: &reqwest::Client,
    provider_type: &str,
    api_key: &str,
) -> Result<DebridAccountStatus, String> {
    let handler = resolver
        .get_by_str(provider_type)
        .ok_or_else(|| format!("Unknown provider type: {provider_type}"))?;
    handler
        .get_account_status(&via(Traffic::Debrid, http), api_key)
        .await
        .map_err(|e| e.to_string())
}

pub async fn record(
    pool: &sqlx::PgPool,
    id: uuid::Uuid,
    outcome: &Result<DebridAccountStatus, String>,
) -> Result<(), RepositoryError> {
    match outcome {
        Ok(status) => repo::record_status(pool, id, status.premium, expires_at(status)).await,
        Err(e) => repo::record_failure(pool, id, e).await,
    }
}

pub async fn refresh(
    pool: &sqlx::PgPool,
    resolver: &dyn DebridProviderResolver,
    http: &reqwest::Client,
    row: &DebridAccountRow,
) -> Result<DebridAccountStatus, String> {
    let outcome = check(resolver, http, &row.provider_type, &row.api_key).await;
    if let Err(e) = record(pool, row.id, &outcome).await {
        warn!(provider = %row.name, error = %e, "Could not store the debrid account status");
    }
    outcome
}

#[derive(Debug, Default, serde::Serialize)]
pub struct RefreshStats {
    pub checked: usize,
    pub failed: usize,
}

pub async fn refresh_all(
    pool: &sqlx::PgPool,
    resolver: &dyn DebridProviderResolver,
    http: &reqwest::Client,
) -> Result<RefreshStats, RepositoryError> {
    let mut stats = RefreshStats::default();
    for row in repo::list(pool).await?.iter().filter(|r| r.enabled) {
        stats.checked += 1;
        if refresh(pool, resolver, http, row).await.is_err() {
            stats.failed += 1;
        }
    }
    Ok(stats)
}
