//! A grab nobody asked for (the search sheet) has no caller to tell when it finishes:
//! every completion path skips the HTTP callback instead of failing at it.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::common::tv_watch::TvWatch;

async fn grab(tv: &TvWatch) -> Uuid {
    let resp = tv
        .server
        .admin_client()
        .post_json(
            "/api/v1/downloads",
            &json!({
                "source": "search",
                "protocol": "usenet",
                "name": "Kitsune.Days.S01E13.1080p.WEB-DL-GRP",
                "download_url": "http://example.com/download/kitsune.nzb",
                "metadata": {},
            }),
        )
        .await;
    assert_eq!(resp.status, 200, "{}", resp.text());
    resp.json::<Value>()["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}

async fn callback_events(tv: &TvWatch, id: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT event_type FROM download_events WHERE download_id = $1 AND event_type LIKE 'callback%'",
    )
    .bind(id)
    .fetch_all(&tv.server.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_grab_without_a_callback_url_is_accepted_and_stored_as_no_caller() {
    let tv = TvWatch::start().await;
    let id = grab(&tv).await;
    let url: String = sqlx::query_scalar("SELECT callback_url FROM downloads WHERE id = $1")
        .bind(id)
        .fetch_one(&tv.server.pool)
        .await
        .unwrap();
    assert_eq!(url, "");
    tv.server.cleanup().await;
}

#[tokio::test]
async fn manual_completion_without_a_caller_tells_nobody() {
    let tv = TvWatch::start().await;
    let id = grab(&tv).await;
    let resp = tv
        .server
        .admin_client()
        .post_json(
            &format!("/api/v1/downloads/{id}/complete"),
            &json!({ "status": "completed", "file_path": "/downloads/kitsune" }),
        )
        .await;
    assert_eq!(resp.status, 204, "{}", resp.text());
    assert!(callback_events(&tv, id).await.is_empty());
    tv.server.cleanup().await;
}

#[tokio::test]
async fn reingest_without_a_caller_says_so_instead_of_failing_a_callback() {
    let tv = TvWatch::start().await;
    let id = grab(&tv).await;
    sqlx::query("UPDATE downloads SET status = 'completed' WHERE id = $1")
        .bind(id)
        .execute(&tv.server.pool)
        .await
        .unwrap();

    let resp = tv
        .server
        .admin_client()
        .post_json(&format!("/api/v1/downloads/{id}/reingest"), &json!({}))
        .await;
    assert_eq!(resp.status, 200, "{}", resp.text());
    let body: Value = resp.json();
    assert_eq!(body["success"], json!(false));
    assert_eq!(
        body["message"],
        json!("Nothing asked for this download, so there is no one to tell.")
    );
    assert!(callback_events(&tv, id).await.is_empty());
    tv.server.cleanup().await;
}
