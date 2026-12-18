//! The provider list never hands back a stored API key: only its last four characters, like
//! the API-key list. Saving without a key keeps the stored one.

use serde_json::{Value, json};

use crate::common::TestServer;

const PROVIDERS: &str = "/api/v1/admin/debrid/providers";

async fn create(server: &TestServer, body: Value) -> String {
    let resp = server.admin_client().post_json(PROVIDERS, &body).await;
    resp.assert_ok();
    resp.json::<Value>()["id"].as_str().unwrap().to_string()
}

async fn listed(server: &TestServer, id: &str) -> Value {
    let resp = server.admin_client().get(PROVIDERS).await;
    resp.assert_ok();
    let body = resp.text();
    assert!(
        !body.contains("rd-secret-key-WXYZ"),
        "full key leaked: {body}"
    );
    let rows: Value = serde_json::from_str(&body).unwrap();
    rows.as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .cloned()
        .unwrap()
}

#[tokio::test]
async fn the_list_shows_only_the_last_four_characters_of_a_key() {
    let server = TestServer::start().await;
    let rd = create(
        &server,
        json!({ "name": "RD", "provider_type": "real_debrid", "api_key": "rd-secret-key-WXYZ" }),
    )
    .await;
    let usenet = create(
        &server,
        json!({ "name": "Engine", "provider_type": "usenet", "api_key": "" }),
    )
    .await;

    let row = listed(&server, &rd).await;
    assert_eq!(row["last4"], "WXYZ", "{row}");
    assert!(row.get("api_key").is_none(), "{row}");
    assert_eq!(listed(&server, &usenet).await["last4"], Value::Null);

    let resp = server
        .admin_client()
        .put_json(&format!("{PROVIDERS}/{rd}"), &json!({ "name": "Renamed" }))
        .await;
    resp.assert_status(axum::http::StatusCode::NO_CONTENT);
    let stored: String =
        sqlx::query_scalar("SELECT api_key FROM debrid_providers WHERE id = $1::uuid")
            .bind(&rd)
            .fetch_one(&server.pool)
            .await
            .unwrap();
    assert_eq!(stored, "rd-secret-key-WXYZ");
    assert_eq!(listed(&server, &rd).await["name"], "Renamed");

    server.cleanup().await;
}
