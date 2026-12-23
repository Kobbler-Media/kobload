//! Torrents that kobload stops once they have seeded for long enough.

use super::super::Result;
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug)]
pub struct SeedingTorrent {
    pub download_client_id: Uuid,
    pub external_id: String,
    pub seed_time_minutes: i32,
}

pub async fn set_seed_time(pool: &PgPool, id: Uuid, minutes: Option<i32>) -> Result<()> {
    sqlx::query!(
        "UPDATE downloads SET seed_time_minutes = $2 WHERE id = $1",
        id,
        minutes as Option<i32>,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Another client took it than the one it was reserved for.
pub async fn set_download_client(pool: &PgPool, id: Uuid, client_id: Uuid) -> Result<()> {
    sqlx::query!(
        "UPDATE downloads SET download_client_id = $2 WHERE id = $1",
        id,
        client_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// One row per torrent: grabbed twice, it owes the longer of the two times.
pub async fn seeding_torrents(pool: &PgPool) -> Result<Vec<SeedingTorrent>> {
    let rows = sqlx::query_as!(
        SeedingTorrent,
        r#"
        SELECT download_client_id AS "download_client_id!", external_id AS "external_id!",
               MAX(seed_time_minutes) AS "seed_time_minutes!"
        FROM downloads
        WHERE seed_time_minutes IS NOT NULL
          AND download_client_id IS NOT NULL
          AND external_id IS NOT NULL
        GROUP BY download_client_id, external_id
        "#,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn clear_seed_time(pool: &PgPool, client_id: Uuid, external_id: &str) -> Result<()> {
    sqlx::query!(
        "UPDATE downloads SET seed_time_minutes = NULL
         WHERE download_client_id = $1 AND external_id = $2 AND seed_time_minutes IS NOT NULL",
        client_id,
        external_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}
