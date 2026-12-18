use sqlx::{Executor, Postgres};

use super::Result;
use super::downloads::MAX_CALLBACK_ATTEMPTS;

/// Finished downloads whose delivery to the app that asked gave up after every retry.
pub async fn undelivered_count<'e, E>(exec: E) -> Result<i64>
where
    E: Executor<'e, Database = Postgres>,
{
    Ok(sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!" FROM downloads
           WHERE status IN ('completed', 'failed') AND callback_sent_at IS NULL
             AND COALESCE(callback_url, '') <> '' AND callback_attempts >= $1"#,
        MAX_CALLBACK_ATTEMPTS,
    )
    .fetch_one(exec)
    .await?)
}

/// Delivered over an hour ago, and the app never said it took them in.
pub async fn unconfirmed_count<'e, E>(exec: E) -> Result<i64>
where
    E: Executor<'e, Database = Postgres>,
{
    Ok(sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!" FROM downloads
           WHERE status = 'completed' AND callback_sent_at < NOW() - INTERVAL '1 hour'
             AND import_confirmed_at IS NULL AND COALESCE(callback_url, '') <> ''
             AND callback_sent_at > NOW() - INTERVAL '7 days'"#,
    )
    .fetch_one(exec)
    .await?)
}

/// Puts every given-up delivery back on the normal retry schedule, starting now.
pub async fn resend_undelivered<'e, E>(exec: E) -> Result<u64>
where
    E: Executor<'e, Database = Postgres>,
{
    Ok(sqlx::query!(
        r#"UPDATE downloads
           SET callback_attempts = 0, callback_last_attempt_at = NULL,
               callback_idempotency_key = NULL, updated_at = NOW()
           WHERE status IN ('completed', 'failed') AND callback_sent_at IS NULL
             AND COALESCE(callback_url, '') <> '' AND callback_attempts >= $1"#,
        MAX_CALLBACK_ATTEMPTS,
    )
    .execute(exec)
    .await?
    .rows_affected())
}

pub struct DayOutcomes {
    pub finished: i64,
    pub failed: i64,
}

pub async fn last_day_outcomes<'e, E>(exec: E) -> Result<DayOutcomes>
where
    E: Executor<'e, Database = Postgres>,
{
    let row = sqlx::query!(
        r#"SELECT COUNT(*) FILTER (WHERE status = 'completed') AS "finished!",
                  COUNT(*) FILTER (WHERE status = 'failed') AS "failed!"
           FROM downloads WHERE updated_at > NOW() - INTERVAL '1 day'"#,
    )
    .fetch_one(exec)
    .await?;
    Ok(DayOutcomes {
        finished: row.finished,
        failed: row.failed,
    })
}

pub async fn ping<'e, E>(exec: E) -> Result<()>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_scalar!("SELECT 1 AS one")
        .fetch_one(exec)
        .await?;
    Ok(())
}
