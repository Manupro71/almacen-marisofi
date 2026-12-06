use crate::db::{AppState, AuthConfig};
use crate::error::AppError;
use axum::{
    extract::{Request, State},
    http::{header, HeaderMap, HeaderValue},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const COOKIE_NAME: &str = "marisofi_session";

pub fn build_auth_config(username: String, password: Option<String>) -> AuthConfig {
    match password.map(|p| p.trim().to_string()).filter(|p| !p.is_empty()) {
        Some(pass) => {
            let mut hasher = Sha256::new();
            hasher.update(format!("marisofi-v1:{}:{}", username, pass).as_bytes());
            let token = format!("{:x}", hasher.finalize());
            AuthConfig {
                enabled: true,
                username,
                password: pass,
                session_token: token,
            }
        }
        None => AuthConfig {
            enabled: false,
            username,
            password: String::new(),
            session_token: String::new(),
        },
    }
}

fn extract_session_cookie(headers: &HeaderMap) -> Option<String> {
    let cookie_header = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in cookie_header.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix(&format!("{}=", COOKIE_NAME)) {
            return Some(val.to_string());
        }
    }
    None
}

pub fn is_authenticated(state: &AppState, headers: &HeaderMap) -> bool {
    if !state.auth.enabled {
        return true;
    }
    match extract_session_cookie(headers) {
        Some(token) => token == state.auth.session_token,
        None => false,
    }
}

pub async fn require_auth(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, AppError> {
    if !state.auth.enabled {
        return Ok(next.run(req).await);
    }

    let path = req.uri().path();
    if path == "/health"
        || path == "/auth/status"
        || path == "/auth/login"
        || path == "/auth/logout"
        || path == "/webhooks/wompi"
        || path.starts_with("/public/")
    {
        return Ok(next.run(req).await);
    }

    if is_authenticated(&state, req.headers()) {
        Ok(next.run(req).await)
    } else {
        Err(AppError::Unauthorized(
            "Debes iniciar sesión para acceder a Almacén Marisofi".to_string(),
        ))
    }
}

pub async fn auth_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Json<Value> {
    let auth_ok = is_authenticated(&state, &headers);
    Json(json!({
        "enabled": state.auth.enabled,
        "authenticated": auth_ok,
        "username": if auth_ok { Some(state.auth.username.clone()) } else { None }
    }))
}

#[derive(Debug, Deserialize)]
pub struct LoginPayload {
    pub username: String,
    pub password: String,
}

pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginPayload>,
) -> Result<Response, AppError> {
    if !state.auth.enabled {
        return Ok(Json(json!({ "ok": true, "enabled": false })).into_response());
    }

    if payload.username.trim().eq_ignore_ascii_case(&state.auth.username)
        && payload.password == state.auth.password
    {
        let cookie = format!(
            "{}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000",
            COOKIE_NAME, state.auth.session_token
        );
        let mut res = Json(json!({
            "ok": true,
            "username": state.auth.username
        }))
        .into_response();
        res.headers_mut().insert(
            header::SET_COOKIE,
            HeaderValue::from_str(&cookie)
                .map_err(|_| AppError::Internal("Error generando cookie de sesión".to_string()))?,
        );
        Ok(res)
    } else {
        Err(AppError::Unauthorized(
            "Usuario o contraseña incorrectos".to_string(),
        ))
    }
}

pub async fn logout() -> Response {
    let cookie = format!("{}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0", COOKIE_NAME);
    let mut res = Json(json!({ "ok": true })).into_response();
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        res.headers_mut().insert(header::SET_COOKIE, val);
    }
    res
}
