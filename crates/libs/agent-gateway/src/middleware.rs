use axum::http::HeaderValue;
use axum::http::Method;
use axum::http::Request;
use axum::http::header;
use axum::middleware::Next;
use axum::response::IntoResponse;
use axum::response::Response;
use base64::Engine;

use runtime_flags as flag;
use gateway_types::ApiError;

pub fn cors_origin_allowed(origin: &HeaderValue, whitelist: &[String]) -> bool {
    let Ok(s) = origin.to_str() else {
        return false;
    };

    if s.starts_with("http://localhost:") {
        return true;
    }

    if s.starts_with("http://127.0.0.1:") {
        return true;
    }

    if s == "tauri://localhost" || s == "http://tauri.localhost" || s == "https://tauri.localhost" {
        return true;
    }

    whitelist.iter().any(|x| x == s)
}

pub async fn basic_auth_middleware(req: Request<axum::body::Body>, next: Next) -> Response {
    let password = flag::VIBEWINDOW_SERVER_PASSWORD.as_deref();
    let username = flag::VIBEWINDOW_SERVER_USERNAME.as_deref().unwrap_or("vibewindow");

    basic_auth_middleware_with_credentials(req, next, password, username).await
}

pub use gateway_types::tenant_scope::tenant_scope_middleware;

pub async fn basic_auth_middleware_with_credentials(
    req: Request<axum::body::Body>,
    next: Next,
    password: Option<&str>,
    username: &str,
) -> Response {
    if req.method() == Method::OPTIONS {
        return next.run(req).await;
    }

    let Some(password) = password else {
        return next.run(req).await;
    };

    let authorized = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Basic "))
        .and_then(|b64| base64::engine::general_purpose::STANDARD.decode(b64).ok())
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .is_some_and(|decoded| decoded == format!("{}:{}", username, password));

    if authorized {
        return next.run(req).await;
    }

    let mut res = ApiError {
        status: axum::http::StatusCode::UNAUTHORIZED,
        message: "unauthorized".to_string(),
    }
    .into_response();

    res.headers_mut()
        .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Basic realm=\"vibewindow\""));

    res
}

#[cfg(test)]
#[path = "middleware_tests.rs"]
mod middleware_tests;
