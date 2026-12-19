use sqlx::PgPool;
use time::OffsetDateTime;

use crate::repositories::Result;

/// Longer than a want request can wait in the job queue.
const RETENTION_DAYS: i32 = 30;

pub async fn record_removed_want(
    pool: &PgPool,
    source_system: &str,
    source_id: &str,
    removed_at: OffsetDateTime,
) -> Result<()> {
    sqlx::query!(
        r#"INSERT INTO removed_wants (source_system, source_id, removed_at)
           VALUES ($1, $2, $3)
           ON CONFLICT (source_system, source_id)
           DO UPDATE SET removed_at = GREATEST(removed_wants.removed_at, EXCLUDED.removed_at)"#,
        source_system,
        source_id,
        removed_at,
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn want_removed_since(
    pool: &PgPool,
    source_system: &str,
    source_id: &str,
    asked_at: OffsetDateTime,
) -> Result<bool> {
    let removed = sqlx::query_scalar!(
        r#"SELECT EXISTS(
               SELECT 1 FROM removed_wants
               WHERE source_system = $1 AND source_id = $2 AND removed_at > $3
           ) AS "removed!""#,
        source_system,
        source_id,
        asked_at,
    )
    .fetch_one(pool)
    .await?;
    Ok(removed)
}

pub async fn prune_removed_wants(pool: &PgPool) -> Result<u64> {
    let result = sqlx::query!(
        "DELETE FROM removed_wants WHERE removed_at < NOW() - make_interval(days => $1)",
        RETENTION_DAYS,
    )
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}
