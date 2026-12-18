use serde_json::{Value, json};

use crate::common::{TestServer, get_media_type_id};

async fn delay_after(server: &TestServer, id: uuid::Uuid, patch: Value) -> Value {
    let client = server.admin_client();
    client
        .patch_json(&format!("/api/v1/media-types/{id}"), &patch)
        .await
        .assert_status(reqwest::StatusCode::NO_CONTENT);
    let body: Value = client
        .get(&format!("/api/v1/media-types/{id}"))
        .await
        .json();
    body["protocol_delay_minutes"].clone()
}

#[tokio::test]
async fn protocol_delay_is_cleared_by_null_and_kept_when_absent() {
    let server = TestServer::start().await;
    let id = get_media_type_id(&server.pool, "tv").await;

    let set = json!({ "protocol_priority": ["usenet", "torrent"], "protocol_delay_minutes": 90 });
    assert_eq!(delay_after(&server, id, set).await, json!(90));
    assert_eq!(
        delay_after(&server, id, json!({ "name": "Shows" })).await,
        json!(90)
    );
    assert_eq!(
        delay_after(&server, id, json!({ "protocol_delay_minutes": null })).await,
        Value::Null
    );
    server.cleanup().await;
}
