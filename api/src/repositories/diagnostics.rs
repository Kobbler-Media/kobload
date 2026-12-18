use serde_json::Value;
use sqlx::PgPool;

use super::Result;

/// Every settings table as stored, secrets included: the caller redacts before anything leaves.
pub async fn settings_tables(pool: &PgPool) -> Result<Vec<(&'static str, Value)>> {
    Ok(vec![
        ("download_clients", sqlx::query_scalar!(r#"SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) AS "rows!" FROM download_clients t"#).fetch_one(pool).await?),
        ("indexer_sources", sqlx::query_scalar!(r#"SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) AS "rows!" FROM indexer_sources t"#).fetch_one(pool).await?),
        ("usenet_servers", sqlx::query_scalar!(r#"SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) AS "rows!" FROM usenet_servers t"#).fetch_one(pool).await?),
        ("debrid_providers", sqlx::query_scalar!(r#"SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) AS "rows!" FROM debrid_providers t"#).fetch_one(pool).await?),
        ("status_webhooks", sqlx::query_scalar!(r#"SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) AS "rows!" FROM status_webhooks t"#).fetch_one(pool).await?),
        ("watch_directories", sqlx::query_scalar!(r#"SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) AS "rows!" FROM watch_directories t"#).fetch_one(pool).await?),
        ("app_settings", sqlx::query_scalar!(r#"SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) AS "rows!" FROM app_settings t"#).fetch_one(pool).await?),
        ("media_type_config", sqlx::query_scalar!(r#"SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) AS "rows!" FROM media_type_config t"#).fetch_one(pool).await?),
        ("quality_profiles", sqlx::query_scalar!(r#"SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) AS "rows!" FROM quality_profiles t"#).fetch_one(pool).await?),
    ])
}

pub async fn recent_events(pool: &PgPool, limit: i64) -> Result<Value> {
    Ok(sqlx::query_scalar!(
        r#"SELECT COALESCE(jsonb_agg(to_jsonb(e) ORDER BY e.created_at DESC), '[]'::jsonb) AS "rows!"
           FROM (SELECT id, download_id, event_type, message, details, created_at
                 FROM download_events ORDER BY created_at DESC LIMIT $1) e"#,
        limit,
    )
    .fetch_one(pool)
    .await?)
}
