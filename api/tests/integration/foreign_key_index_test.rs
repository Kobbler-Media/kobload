//! Deleting a row makes Postgres look for rows that refer to it, once per deleted row. Without
//! an index each look reads the whole referring table.

use crate::common::*;

/// Tables whose rows are routinely deleted: on a cleanup, a sync or a merge.
const PRUNED: [&str; 3] = [
    "decision_log_provider_calls",
    "decision_log_sessions",
    "downloads",
];

#[tokio::test]
async fn every_reference_to_a_pruned_table_is_indexed() {
    let server = TestServer::start().await;
    let unindexed: Vec<String> = sqlx::query_scalar(
        r#"
        SELECT format('%s.%s -> %s', c.conrelid::regclass, a.attname, c.confrelid::regclass)
        FROM pg_constraint c
        JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = c.conkey[1]
        WHERE c.contype = 'f' AND c.confrelid::regclass::text = ANY($1)
          AND NOT EXISTS (
              SELECT 1 FROM pg_index i
              WHERE i.indrelid = c.conrelid AND i.indkey[0] = c.conkey[1]
          )
        ORDER BY 1
        "#,
    )
    .bind(PRUNED.map(String::from).to_vec())
    .fetch_all(&server.pool)
    .await
    .unwrap();
    assert!(unindexed.is_empty(), "{unindexed:#?}");
    server.cleanup().await;
}
