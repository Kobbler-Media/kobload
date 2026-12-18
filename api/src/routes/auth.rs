use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
};
use base64::{Engine as _, engine::general_purpose};
use rand::RngExt;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use tracing::warn;
use uuid::Uuid;

use crate::auth::{hash_api_key, hash_password, require_auth, verify_password};
use crate::helpers::{normalize_email, validate_password};
use crate::repositories::auth as auth_repo;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    email: String,
    password: String,
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    token: String,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct UserSummary {
    id: Uuid,
    email: String,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
pub struct CreateUserRequest {
    email: String,
    password: String,
}

#[derive(Debug, Serialize)]
pub struct CreateUserResponse {
    user_id: Uuid,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserRequest {
    email: Option<String>,
    password: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct UpdateUserResponse {
    user_id: Uuid,
    email: String,
}

#[derive(Debug, Serialize)]
pub struct ApiKeySummary {
    id: Uuid,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    last4: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    last_used_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    revoked: bool,
}

#[derive(Debug, Deserialize)]
pub struct CreateApiKeyRequest {
    name: String,
}

#[derive(Debug, Serialize)]
pub struct CreateApiKeyResponse {
    id: Uuid,
    key: String,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/admin/login", post(login))
        .route("/api/v1/admin/users", get(list_users).post(create_user))
        .route(
            "/api/v1/admin/users/{id}",
            axum::routing::patch(update_user).delete(delete_user),
        )
        .route("/api/v1/admin/me", get(me))
        .route(
            "/api/v1/admin/me/preferences",
            axum::routing::put(update_preferences),
        )
        .route("/api/v1/admin/logout", post(logout))
        .route("/api/v1/admin/logout-everywhere", post(logout_everywhere))
        .route(
            "/api/v1/admin/api-keys",
            get(list_api_keys).post(create_api_key),
        )
        .route(
            "/api/v1/admin/api-keys/{id}",
            axum::routing::delete(revoke_api_key),
        )
}

async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<LoginRequest>,
) -> impl IntoResponse {
    let ip = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .and_then(|s| s.trim().parse::<std::net::IpAddr>().ok())
        .unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED));

    if !state.login_limiter.check(ip) {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }

    let credentials = match auth_repo::get_user_by_email(&state.pool, &payload.email).await {
        Ok(Some(creds)) => creds,
        Ok(None) => return (StatusCode::UNAUTHORIZED, "invalid credentials").into_response(),
        Err(err) => {
            warn!(error = %err, "Failed to fetch user");
            return (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response();
        }
    };

    if !verify_password(&payload.password, &credentials.password_hash) {
        return (StatusCode::UNAUTHORIZED, "invalid credentials").into_response();
    }

    let mut raw = [0u8; 32];
    rand::rng().fill(&mut raw[..]);
    let token = general_purpose::URL_SAFE_NO_PAD.encode(raw);

    let result = auth_repo::create_auth_token(&state.pool, credentials.id, &token).await;

    if let Err(err) = result {
        warn!(error = %err, "Failed to create auth token");
        return (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response();
    }

    Json(LoginResponse { token }).into_response()
}

async fn list_users(State(state): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    match auth_repo::list_users(&state.pool).await {
        Ok(users) => {
            let summaries: Vec<UserSummary> = users
                .into_iter()
                .map(|u| UserSummary {
                    id: u.id,
                    email: u.email,
                    created_at: u.created_at,
                })
                .collect();
            Json(summaries).into_response()
        }
        Err(err) => {
            warn!(error = %err, "Failed to list users");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
    }
}

async fn create_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<CreateUserRequest>,
) -> impl IntoResponse {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let email = match normalize_email(&payload.email) {
        Ok(email) => email,
        Err(_) => return (StatusCode::BAD_REQUEST, "email and password required").into_response(),
    };
    if validate_password(&payload.password, false).is_err() {
        return (StatusCode::BAD_REQUEST, "email and password required").into_response();
    }

    match auth_repo::user_exists_by_email(&state.pool, &email).await {
        Ok(true) => return (StatusCode::BAD_REQUEST, "email already exists").into_response(),
        Err(err) => {
            warn!(error = %err, "Failed to check user existence");
            return (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response();
        }
        Ok(false) => {}
    }

    let password_hash = match hash_password(&payload.password) {
        Ok(hash) => hash,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "hash failed").into_response(),
    };

    match auth_repo::create_user(&state.pool, &email, &password_hash).await {
        Ok(user_id) => Json(CreateUserResponse { user_id }).into_response(),
        Err(err) => {
            warn!(error = %err, "Failed to create user");
            (StatusCode::BAD_REQUEST, "failed to create user").into_response()
        }
    }
}

async fn update_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(user_id): Path<Uuid>,
    Json(payload): Json<UpdateUserRequest>,
) -> impl IntoResponse {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let mut email = None;
    if let Some(val) = payload.email {
        match normalize_email(&val) {
            Ok(trimmed) => email = Some(trimmed),
            Err(_) => return (StatusCode::BAD_REQUEST, "email cannot be empty").into_response(),
        }
    }

    if let Some(ref new_email) = email {
        match auth_repo::user_exists_by_email_excluding(&state.pool, new_email, user_id).await {
            Ok(true) => return (StatusCode::BAD_REQUEST, "email already exists").into_response(),
            Err(err) => {
                warn!(error = %err, "Failed to check email existence");
                return (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response();
            }
            Ok(false) => {}
        }
    }

    let existing_email = match auth_repo::get_user_email(&state.pool, user_id).await {
        Ok(Some(email)) => email,
        Ok(None) => return (StatusCode::NOT_FOUND, "user not found").into_response(),
        Err(err) => {
            warn!(error = %err, "Failed to load user");
            return (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response();
        }
    };

    if let Some(password) = payload.password {
        if validate_password(&password, false).is_err() {
            return (StatusCode::BAD_REQUEST, "password cannot be empty").into_response();
        }
        let password_hash = match hash_password(&password) {
            Ok(hash) => hash,
            Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "hash failed").into_response(),
        };
        if auth_repo::update_user_password(&state.pool, user_id, &password_hash)
            .await
            .is_err()
        {
            return (StatusCode::NOT_FOUND, "user not found").into_response();
        }
    }

    let updated_email = if let Some(email) = email.clone() {
        match auth_repo::update_user_email(&state.pool, user_id, &email).await {
            Ok(_) => email,
            Err(_) => return (StatusCode::NOT_FOUND, "user not found").into_response(),
        }
    } else {
        existing_email
    };

    Json(UpdateUserResponse {
        user_id,
        email: updated_email,
    })
    .into_response()
}

fn bearer(headers: &HeaderMap) -> &str {
    headers
        .get("authorization")
        .and_then(|val| val.to_str().ok())
        .and_then(|auth| auth.strip_prefix("Bearer "))
        .map(str::trim)
        .unwrap_or("")
}

/// The signed-in person's session, or the response to send instead. API keys have no person.
async fn session(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<auth_repo::Session, axum::response::Response> {
    if require_auth(state, headers).await.is_err() {
        return Err(StatusCode::UNAUTHORIZED.into_response());
    }
    match auth_repo::session_by_token(&state.pool, bearer(headers)).await {
        Ok(Some(session)) => Ok(session),
        Ok(None) => Err((
            StatusCode::NOT_FOUND,
            "this token is an API key, not a signed-in person",
        )
            .into_response()),
        Err(err) => {
            warn!(error = %err, "Failed to look up session");
            Err((StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response())
        }
    }
}

fn with_default_ui(mut preferences: serde_json::Value) -> serde_json::Value {
    if let Some(map) = preferences.as_object_mut() {
        map.entry("ui").or_insert_with(|| "classic".into());
    }
    preferences
}

#[derive(Debug, Serialize)]
struct Me {
    id: Uuid,
    email: String,
    preferences: serde_json::Value,
}

async fn me(State(state): State<AppState>, headers: HeaderMap) -> axum::response::Response {
    let session = match session(&state, &headers).await {
        Ok(session) => session,
        Err(resp) => return resp,
    };
    match auth_repo::get_user_profile(&state.pool, session.user_id).await {
        Ok(Some(user)) => Json(Me {
            id: user.id,
            email: user.email,
            preferences: with_default_ui(user.preferences),
        })
        .into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, "user not found").into_response(),
        Err(err) => {
            warn!(error = %err, "Failed to load user");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PreferenceChanges {
    #[serde(skip_serializing_if = "Option::is_none")]
    ui: Option<UiChoice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    theme: Option<Theme>,
    #[serde(skip_serializing_if = "Option::is_none")]
    advanced: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum UiChoice {
    Classic,
    V2,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Theme {
    Dark,
    Light,
}

async fn update_preferences(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> axum::response::Response {
    let session = match session(&state, &headers).await {
        Ok(session) => session,
        Err(resp) => return resp,
    };
    let changes: PreferenceChanges = match serde_json::from_slice(&body) {
        Ok(changes) => changes,
        Err(err) => return (StatusCode::BAD_REQUEST, err.to_string()).into_response(),
    };
    let changes = serde_json::to_value(&changes).unwrap_or_default();
    match auth_repo::merge_user_preferences(&state.pool, session.user_id, &changes).await {
        Ok(Some(preferences)) => Json(serde_json::json!({
            "preferences": with_default_ui(preferences)
        }))
        .into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, "user not found").into_response(),
        Err(err) => {
            warn!(error = %err, "Failed to save preferences");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
    }
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> axum::response::Response {
    let session = match session(&state, &headers).await {
        Ok(session) => session,
        Err(resp) => return resp,
    };
    match auth_repo::revoke_auth_token(&state.pool, session.token_id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => {
            warn!(error = %err, "Failed to revoke session");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
    }
}

async fn logout_everywhere(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> axum::response::Response {
    let session = match session(&state, &headers).await {
        Ok(session) => session,
        Err(resp) => return resp,
    };
    match auth_repo::revoke_user_tokens(&state.pool, session.user_id).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => {
            warn!(error = %err, "Failed to revoke sessions");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
    }
}

async fn delete_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(user_id): Path<Uuid>,
) -> axum::response::Response {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match auth_repo::session_by_token(&state.pool, bearer(&headers)).await {
        Ok(Some(session)) if session.user_id == user_id => {
            return (StatusCode::CONFLICT, "you can't delete yourself").into_response();
        }
        Ok(_) => {}
        Err(err) => {
            warn!(error = %err, "Failed to look up session");
            return (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response();
        }
    }
    match auth_repo::delete_user(&state.pool, user_id).await {
        Ok(auth_repo::UserDeletion::Deleted) => StatusCode::NO_CONTENT.into_response(),
        Ok(auth_repo::UserDeletion::NotFound) => {
            (StatusCode::NOT_FOUND, "user not found").into_response()
        }
        Ok(auth_repo::UserDeletion::LastUser) => {
            (StatusCode::CONFLICT, "the last person can't be deleted").into_response()
        }
        Err(err) => {
            warn!(error = %err, "Failed to delete user");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
    }
}

async fn list_api_keys(State(state): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    match auth_repo::list_api_keys(&state.pool).await {
        Ok(keys) => {
            let summaries: Vec<ApiKeySummary> = keys
                .into_iter()
                .map(|k| ApiKeySummary {
                    id: k.id,
                    name: k.name,
                    last4: k.key.as_deref().and_then(crate::auth::last4),
                    last_used_at: k.last_used_at,
                    created_at: k.created_at,
                    revoked: k.revoked,
                })
                .collect();
            Json(summaries).into_response()
        }
        Err(err) => {
            warn!(error = %err, "Failed to list API keys");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
    }
}

async fn create_api_key(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<CreateApiKeyRequest>,
) -> impl IntoResponse {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let name = payload.name.trim();
    if name.is_empty() {
        return (StatusCode::BAD_REQUEST, "name is required").into_response();
    }

    // Generate a secure random key
    let mut key_bytes = [0u8; 32];
    rand::rng().fill(&mut key_bytes[..]);
    let key = general_purpose::URL_SAFE_NO_PAD.encode(key_bytes);
    let key_hash = hash_api_key(&key);

    match auth_repo::create_api_key(&state.pool, name, &key_hash, &key).await {
        Ok(id) => Json(CreateApiKeyResponse { id, key }).into_response(),
        Err(err) => {
            warn!(error = %err, "Failed to create API key");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
    }
}

async fn revoke_api_key(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    if require_auth(&state, &headers).await.is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    match auth_repo::revoke_api_key(&state.pool, id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, "not found or already revoked").into_response(),
        Err(err) => {
            warn!(error = %err, "Failed to revoke API key");
            (StatusCode::INTERNAL_SERVER_ERROR, "database error").into_response()
        }
    }
}
