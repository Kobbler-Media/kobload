//! Edits the Wanted screen makes to a want that Kobbler doesn't own: how often to look, and
//! releases it was told never to take.

use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::repositories::Result;

pub async fn set_search_interval<'e, E>(exec: E, id: Uuid, hours: Option<i32>) -> Result<bool>
where
    E: Executor<'e, Database = Postgres>,
{
    Ok(sqlx::query!(
        "UPDATE watch_patterns SET backlog_search_interval_hours = $2, updated_at = NOW() WHERE id = $1",
        id,
        hours,
    )
    .execute(exec)
    .await?
    .rows_affected()
        > 0)
}

/// Drops every exclusion whose title or hash is `key`. False when none matched.
pub async fn remove_excluded_release<'e, E>(exec: E, id: Uuid, key: &str) -> Result<bool>
where
    E: Executor<'e, Database = Postgres>,
{
    Ok(sqlx::query!(
        r#"UPDATE watch_patterns
           SET excluded_releases = (
                   SELECT COALESCE(jsonb_agg(e), '[]'::jsonb)
                   FROM jsonb_array_elements(excluded_releases) e
                   WHERE e->>'release_title' IS DISTINCT FROM $2
                     AND e->>'info_hash' IS DISTINCT FROM $2),
               updated_at = NOW()
           WHERE id = $1 AND jsonb_typeof(excluded_releases) = 'array'
             AND EXISTS (SELECT 1 FROM jsonb_array_elements(excluded_releases) e
                         WHERE e->>'release_title' = $2 OR e->>'info_hash' = $2)"#,
        id,
        key,
    )
    .execute(exec)
    .await?
    .rows_affected()
        > 0)
}
