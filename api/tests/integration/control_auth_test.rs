//! The signed-in person's own account: who they are, their preferences, signing out here or
//! everywhere, removing other people, and the definitions routes requiring a token.

use serde_json::{Value, json};

use crate::common::{TestClient, TestServer, create_api_key, create_user};

async fn login(server: &TestServer, email: &str, password: &str) -> TestClient {
    let resp = server
        .anon_client()
        .post_json(
            "/api/v1/admin/login",
            &json!({ "email": email, "password": password }),
        )
        .await;
    assert_eq!(resp.status, 200, "{}", resp.text());
    let token = resp.json::<Value>()["token"].as_str().unwrap().to_string();
    TestClient::new(&server.api_url).with_auth(&token)
}

#[tokio::test]
async fn definitions_routes_need_a_token() {
    let server = TestServer::start().await;
    let anon = server.anon_client();
    for (method, path) in [
        ("GET", "/api/v1/admin/definitions"),
        ("POST", "/api/v1/admin/definitions/update"),
        ("POST", "/api/v1/admin/definitions/anything/test"),
    ] {
        let resp = match method {
            "GET" => anon.get(path).await,
            _ => anon.post_json(path, &json!({ "config": {} })).await,
        };
        assert_eq!(resp.status, 401, "{method} {path}: {}", resp.text());
    }
    let admin = server.admin_client();
    admin.get("/api/v1/admin/definitions").await.assert_ok();
    let resp = admin
        .post_json(
            "/api/v1/admin/definitions/anything/test",
            &json!({ "config": {} }),
        )
        .await;
    assert_eq!(resp.status, 404, "{}", resp.text());
    server.cleanup().await;
}

#[tokio::test]
async fn me_shows_the_signed_in_person_and_stores_their_preferences() {
    let server = TestServer::start().await;
    assert_eq!(
        server.anon_client().get("/api/v1/admin/me").await.status,
        401
    );

    let id = create_user(&server, "pat@test.local", "patpassword1").await;
    let pat = login(&server, "pat@test.local", "patpassword1").await;
    let me: Value = pat.get("/api/v1/admin/me").await.json();
    assert_eq!(me["id"], id.to_string());
    assert_eq!(me["email"], "pat@test.local");
    assert_eq!(me["preferences"], json!({ "ui": "classic" }));

    let resp = pat
        .put_json(
            "/api/v1/admin/me/preferences",
            &json!({ "ui": "v2", "theme": "light" }),
        )
        .await;
    assert_eq!(resp.status, 200, "{}", resp.text());
    assert_eq!(
        resp.json::<Value>()["preferences"],
        json!({ "ui": "v2", "theme": "light" })
    );
    pat.put_json("/api/v1/admin/me/preferences", &json!({ "advanced": true }))
        .await
        .assert_ok();
    let me: Value = pat.get("/api/v1/admin/me").await.json();
    assert_eq!(
        me["preferences"],
        json!({ "ui": "v2", "theme": "light", "advanced": true })
    );

    let admin: Value = server.admin_client().get("/api/v1/admin/me").await.json();
    assert_eq!(admin["email"], "admin@test.local");
    assert_eq!(
        admin["preferences"],
        json!({ "ui": "classic" }),
        "per person"
    );

    for bad in [
        json!({ "ui": "v3" }),
        json!({ "theme": "blue" }),
        json!({ "advanced": "yes" }),
    ] {
        let resp = pat.put_json("/api/v1/admin/me/preferences", &bad).await;
        assert_eq!(resp.status, 400, "{bad}: {}", resp.text());
    }
    let resp = server
        .anon_client()
        .put_json("/api/v1/admin/me/preferences", &json!({ "ui": "v2" }))
        .await;
    assert_eq!(resp.status, 401);
    server.cleanup().await;
}

#[tokio::test]
async fn me_needs_a_person_behind_the_token() {
    let server = TestServer::start().await;
    let (_, key) = create_api_key(&server, "kobbler").await;
    let resp = TestClient::new(&server.api_url)
        .with_auth(&key)
        .get("/api/v1/admin/me")
        .await;
    assert_eq!(resp.status, 404, "{}", resp.text());
    server.cleanup().await;
}

#[tokio::test]
async fn api_keys_are_shown_in_full_only_when_created() {
    let server = TestServer::start().await;
    let (id, key) = create_api_key(&server, "kobbler").await;
    let keys: Vec<Value> = server
        .admin_client()
        .get("/api/v1/admin/api-keys")
        .await
        .json();
    assert_eq!(keys.len(), 1);
    let listed = &keys[0];
    assert_eq!(listed["id"], id.to_string());
    assert_eq!(listed["name"], "kobbler");
    assert_eq!(listed["last4"], key[key.len() - 4..]);
    assert!(listed.get("key").is_none(), "{listed}");
    assert!(!listed.to_string().contains(&key), "{listed}");
    assert_eq!(listed["revoked"], false);
    assert!(listed["created_at"].is_string());
    server.cleanup().await;
}

#[tokio::test]
async fn logout_revokes_only_the_presented_token() {
    let server = TestServer::start().await;
    create_user(&server, "pat@test.local", "patpassword1").await;
    let phone = login(&server, "pat@test.local", "patpassword1").await;
    let laptop = login(&server, "pat@test.local", "patpassword1").await;

    assert_eq!(phone.post("/api/v1/admin/logout").await.status, 204);
    assert_eq!(phone.get("/api/v1/admin/me").await.status, 401);
    laptop.get("/api/v1/admin/me").await.assert_ok();
    assert_eq!(
        server
            .anon_client()
            .post("/api/v1/admin/logout")
            .await
            .status,
        401
    );
    server.cleanup().await;
}

#[tokio::test]
async fn logout_everywhere_revokes_every_session_of_that_person_only() {
    let server = TestServer::start().await;
    create_user(&server, "pat@test.local", "patpassword1").await;
    let phone = login(&server, "pat@test.local", "patpassword1").await;
    let laptop = login(&server, "pat@test.local", "patpassword1").await;

    assert_eq!(
        phone.post("/api/v1/admin/logout-everywhere").await.status,
        204
    );
    assert_eq!(phone.get("/api/v1/admin/me").await.status, 401);
    assert_eq!(laptop.get("/api/v1/admin/me").await.status, 401);
    server
        .admin_client()
        .get("/api/v1/admin/me")
        .await
        .assert_ok();
    server.cleanup().await;
}

#[tokio::test]
async fn deleting_a_person_signs_them_out_and_keeps_the_guards() {
    let server = TestServer::start().await;
    let admin = server.admin_client();
    let pat_id = create_user(&server, "pat@test.local", "patpassword1").await;
    let pat = login(&server, "pat@test.local", "patpassword1").await;
    let admin_id = admin.get("/api/v1/admin/me").await.json::<Value>()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let resp = admin
        .delete(&format!("/api/v1/admin/users/{admin_id}"))
        .await;
    assert_eq!(resp.status, 409, "not yourself: {}", resp.text());
    let resp = server
        .anon_client()
        .delete(&format!("/api/v1/admin/users/{pat_id}"))
        .await;
    assert_eq!(resp.status, 401);
    let resp = admin
        .delete(&format!("/api/v1/admin/users/{}", uuid::Uuid::now_v7()))
        .await;
    assert_eq!(resp.status, 404);

    let resp = admin.delete(&format!("/api/v1/admin/users/{pat_id}")).await;
    assert_eq!(resp.status, 204, "{}", resp.text());
    assert_eq!(pat.get("/api/v1/admin/me").await.status, 401);
    let users: Vec<Value> = admin.get("/api/v1/admin/users").await.json();
    assert_eq!(users.len(), 1);

    let (_, key) = create_api_key(&server, "kobbler").await;
    let resp = TestClient::new(&server.api_url)
        .with_auth(&key)
        .delete(&format!("/api/v1/admin/users/{admin_id}"))
        .await;
    assert_eq!(resp.status, 409, "not the last person: {}", resp.text());
    server.cleanup().await;
}
