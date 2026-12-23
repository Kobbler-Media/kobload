use std::collections::HashSet;

use sha2::{Digest, Sha256};
use sqlx::{Executor, PgPool, Postgres};
use uuid::Uuid;

use super::Result;

/// Tells a listing's key from an info hash where both are release keys.
pub const KEY_PREFIX: &str = "tl-";

#[derive(Debug, Clone)]
pub struct Listing {
    pub indexer_source_id: Option<Uuid>,
    pub indexer: String,
    pub title: String,
    pub download_url: String,
    pub download_id: Option<Uuid>,
}

pub fn key(indexer_source_id: Option<Uuid>, indexer: &str, guid: &str) -> String {
    let source = indexer_source_id.map_or_else(|| indexer.to_string(), |id| id.to_string());
    let digest = const_hex::encode(Sha256::digest(format!("{source}|{guid}")));
    format!("{KEY_PREFIX}{}", &digest[..40])
}

/// Stores the listings and returns the keys of those Transmission was already given.
pub async fn upsert(pool: &PgPool, listings: &[(String, Listing)]) -> Result<HashSet<String>> {
    let keys: Vec<String> = listings.iter().map(|(key, _)| key.clone()).collect();
    let sources: Vec<Option<Uuid>> = listings.iter().map(|(_, l)| l.indexer_source_id).collect();
    let indexers: Vec<String> = listings.iter().map(|(_, l)| l.indexer.clone()).collect();
    let titles: Vec<String> = listings.iter().map(|(_, l)| l.title.clone()).collect();
    let urls: Vec<String> = listings
        .iter()
        .map(|(_, l)| l.download_url.clone())
        .collect();
    let started = sqlx::query_scalar!(
        r#"
        WITH upserted AS (
            INSERT INTO torrent_listings (key, indexer_source_id, indexer, title, download_url)
            SELECT DISTINCT ON (key) key, indexer_source_id, indexer, title, download_url
            FROM UNNEST($1::text[], $2::uuid[], $3::text[], $4::text[], $5::text[])
                AS l(key, indexer_source_id, indexer, title, download_url)
            ON CONFLICT (key) DO UPDATE SET
                title = EXCLUDED.title,
                download_url = EXCLUDED.download_url,
                updated_at = NOW()
            RETURNING key, download_id
        )
        SELECT u.key AS "key!" FROM upserted u
        JOIN downloads d ON d.id = u.download_id
        WHERE d.status NOT IN ('failed', 'cancelled', 'deleted') AND d.external_id IS NOT NULL
        "#,
        &keys,
        &sources as &[Option<Uuid>],
        &indexers,
        &titles,
        &urls,
    )
    .fetch_all(pool)
    .await?;
    sqlx::query!(
        "DELETE FROM torrent_listings
         WHERE updated_at < NOW() - INTERVAL '30 days' AND download_id IS NULL"
    )
    .execute(pool)
    .await?;
    Ok(started.into_iter().collect())
}

pub async fn get<'e, E>(exec: E, key: &str) -> Result<Option<Listing>>
where
    E: Executor<'e, Database = Postgres>,
{
    let row = sqlx::query_as!(
        Listing,
        "SELECT indexer_source_id, indexer, title, download_url, download_id
         FROM torrent_listings WHERE key = $1",
        key
    )
    .fetch_optional(exec)
    .await?;
    Ok(row)
}

pub async fn set_download<'e, E>(exec: E, key: &str, download_id: Uuid) -> Result<()>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query!(
        "UPDATE torrent_listings SET download_id = $2 WHERE key = $1",
        key,
        download_id
    )
    .execute(exec)
    .await?;
    Ok(())
}
