use serde::Serialize;
use sqlx::{Executor, Postgres};
use time::OffsetDateTime;
use uuid::Uuid;

use super::Result;

#[derive(Debug, Clone, Serialize)]
pub struct AccountStatus {
    pub premium: Option<bool>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub expires_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub checked_at: Option<OffsetDateTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DebridAccountRow {
    pub id: Uuid,
    pub name: String,
    pub provider_type: String,
    pub api_key: String,
    pub enabled: bool,
    pub status: AccountStatus,
}

pub async fn list<'e, E>(exec: E) -> Result<Vec<DebridAccountRow>>
where
    E: Executor<'e, Database = Postgres>,
{
    let rows = sqlx::query!(
        "SELECT id, name, provider_type, api_key, enabled, account_premium, account_expires_at,
                account_checked_at, account_error
         FROM debrid_providers
         ORDER BY priority DESC, name"
    )
    .fetch_all(exec)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| DebridAccountRow {
            id: r.id,
            name: r.name,
            provider_type: r.provider_type,
            api_key: r.api_key,
            enabled: r.enabled,
            status: AccountStatus {
                premium: r.account_premium,
                expires_at: r.account_expires_at,
                checked_at: r.account_checked_at,
                error: r.account_error,
            },
        })
        .collect())
}

pub async fn get<'e, E>(exec: E, id: Uuid) -> Result<Option<DebridAccountRow>>
where
    E: Executor<'e, Database = Postgres>,
{
    let row = sqlx::query!(
        "SELECT id, name, provider_type, api_key, enabled, account_premium, account_expires_at,
                account_checked_at, account_error
         FROM debrid_providers WHERE id = $1",
        id
    )
    .fetch_optional(exec)
    .await?;
    Ok(row.map(|r| DebridAccountRow {
        id: r.id,
        name: r.name,
        provider_type: r.provider_type,
        api_key: r.api_key,
        enabled: r.enabled,
        status: AccountStatus {
            premium: r.account_premium,
            expires_at: r.account_expires_at,
            checked_at: r.account_checked_at,
            error: r.account_error,
        },
    }))
}

pub async fn record_status<'e, E>(
    exec: E,
    id: Uuid,
    premium: bool,
    expires_at: Option<OffsetDateTime>,
) -> Result<()>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query!(
        "UPDATE debrid_providers
         SET account_premium = $2, account_expires_at = $3, account_checked_at = NOW(),
             account_error = NULL
         WHERE id = $1",
        id,
        premium,
        expires_at,
    )
    .execute(exec)
    .await?;
    Ok(())
}

// A failed check keeps the last known plan and expiry: a provider outage says nothing about them.
pub async fn record_failure<'e, E>(exec: E, id: Uuid, error: &str) -> Result<()>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query!(
        "UPDATE debrid_providers SET account_checked_at = NOW(), account_error = $2 WHERE id = $1",
        id,
        error,
    )
    .execute(exec)
    .await?;
    Ok(())
}
