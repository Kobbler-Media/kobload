//! Release pages of public sites that were read for their torrent's hash.

use std::collections::HashSet;

use sqlx::PgPool;

use super::Result;

pub async fn seen(pool: &PgPool, urls: &[&str]) -> Result<HashSet<String>> {
    let seen = sqlx::query_scalar!(
        "SELECT url FROM indexed_pages WHERE url = ANY($1)",
        urls as &[&str],
    )
    .fetch_all(pool)
    .await?;
    Ok(seen.into_iter().collect())
}

pub async fn mark_seen(pool: &PgPool, url: &str) -> Result<()> {
    sqlx::query!(
        "INSERT INTO indexed_pages (url) VALUES ($1)
         ON CONFLICT (url) DO UPDATE SET seen_at = NOW()",
        url,
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn forget_old(pool: &PgPool) -> Result<()> {
    sqlx::query!("DELETE FROM indexed_pages WHERE seen_at < NOW() - INTERVAL '30 days'")
        .execute(pool)
        .await?;
    Ok(())
}
