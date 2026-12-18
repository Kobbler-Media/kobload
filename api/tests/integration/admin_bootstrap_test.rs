//! First-admin bootstrap from ADMIN_EMAIL / ADMIN_PASSWORD.

use crate::common::TestServer;
use kobload_api::startup::bootstrap_admin;
use serde_json::json;

async fn without_users(server: &TestServer) {
    sqlx::query("DELETE FROM users")
        .execute(&server.pool)
        .await
        .expect("clear users");
}

async fn signs_in(server: &TestServer, email: &str, password: &str) -> bool {
    server
        .anon_client()
        .post_json(
            "/api/v1/admin/login",
            &json!({ "email": email, "password": password }),
        )
        .await
        .status
        .is_success()
}

#[tokio::test]
async fn a_chosen_password_is_used_and_never_handed_back_for_logging() {
    let server = TestServer::start().await;
    without_users(&server).await;

    let generated = bootstrap_admin(&server.pool, "owner@home.lan", Some("correct horse".into()))
        .await
        .unwrap();

    assert_eq!(generated, None);
    assert!(signs_in(&server, "owner@home.lan", "correct horse").await);
    server.cleanup().await;
}

#[tokio::test]
async fn without_a_password_one_is_generated_and_returned() {
    let server = TestServer::start().await;
    without_users(&server).await;

    let generated = bootstrap_admin(&server.pool, "owner@home.lan", None)
        .await
        .unwrap()
        .expect("a generated password");

    assert!(signs_in(&server, "owner@home.lan", &generated).await);
    server.cleanup().await;
}

#[tokio::test]
async fn an_existing_admin_is_left_alone() {
    let server = TestServer::start().await;

    let generated = bootstrap_admin(&server.pool, "owner@home.lan", Some("correct horse".into()))
        .await
        .unwrap();

    assert_eq!(generated, None);
    assert!(!signs_in(&server, "owner@home.lan", "correct horse").await);
    server.cleanup().await;
}
