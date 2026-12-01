//! Poe's authorization-code exchange yields an account-scoped API key.

use super::{
    ApiError, ConnectionCredential, FlowOperation, HostFuture, Method, Registry, StatusCode,
    invalid_input, on_storage_thread, unavailable, unsupported,
};
use app_auth_core::browser_callback::PreparedCallback;
use model_transport::upstream;
use model_types::{
    ApiInfo, ProviderConnectRequest, ProviderConnectResult, ProviderConnectionChallenge,
    ProviderConnectionFlow, ProviderConnectionKind,
};
use reqwest::Url;
use serde::Deserialize;
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use vw_api_app_auth::AuthErrorCode;
use vw_api_transport::TenantScope;

pub(in crate::provider) const METHOD_ID: &str = "poe-browser";
pub(super) const PROVIDER: &str = "poe";
const ISSUER: &str = "https://poe.com";
const CLIENT_ID_ENV: &str = "SHIJU_POE_OAUTH_CLIENT_ID";
const CALLBACK_PATH: &str = "/callback";
const LIFETIME: Duration = Duration::from_secs(600);
const RETENTION: Duration = Duration::from_secs(300);

pub(super) const METHOD: Method = Method {
    id: METHOD_ID,
    label: "Poe browser login",
    kind: ProviderConnectionKind::Browser,
    trusted_login_hosts: &["poe.com"],
    fields: &[],
    capabilities: &["poe-account", "poe-points"],
    available: |registry| {
        if registry.context.browser_on_gateway_host && client_id().is_some() {
            vec![PROVIDER.into()]
        } else {
            Vec::new()
        }
    },
    connect,
    flow: Some(flow),
};

fn client_id() -> Option<String> {
    std::env::var(CLIENT_ID_ENV).ok().filter(|id| {
        !id.is_empty()
            && id.len() <= 256
            && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
    })
}

#[cfg(any(test, feature = "model-connection-test-support"))]
static TEST_ORIGIN: std::sync::OnceLock<String> = std::sync::OnceLock::new();

#[cfg(any(test, feature = "model-connection-test-support"))]
pub(super) fn set_test_origin(origin: String) {
    TEST_ORIGIN.set(origin).expect("Poe fixture already configured");
}

fn api_origin() -> &'static str {
    #[cfg(any(test, feature = "model-connection-test-support"))]
    if let Some(origin) = TEST_ORIGIN.get() {
        return origin;
    }
    "https://api.poe.com"
}

pub(in crate::provider) fn endpoint() -> ApiInfo {
    ApiInfo {
        id: String::new(),
        url: format!("{}/v1", api_origin()),
        adapter: "openai-compatible".into(),
        protocols: None,
    }
}

struct Attempt {
    tenant: TenantScope,
    directory: String,
    status: tokio::sync::Mutex<Result<ProviderConnectionFlow, ApiError>>,
    cancel: CancellationToken,
}

static ATTEMPTS: LazyLock<Mutex<HashMap<String, Arc<Attempt>>>> = LazyLock::new(Mutex::default);

fn connect(
    registry: Registry,
    request: ProviderConnectRequest,
    select: bool,
) -> HostFuture<Result<ProviderConnectResult, ApiError>> {
    Box::pin(async move {
        if request.provider_id != PROVIDER {
            return Err(unsupported());
        }
        if !(request.input.is_null()
            || request.input.as_object().is_some_and(serde_json::Map::is_empty))
        {
            return Err(invalid_input());
        }
        if !registry.context.browser_on_gateway_host {
            return Err(ApiError::conflict("Poe browser login requires a local gateway browser"));
        }
        let client_id = client_id().ok_or_else(|| {
            ApiError::not_implemented(
                "Poe browser login requires a registered ShiJu client (SHIJU_POE_OAUTH_CLIENT_ID)",
            )
        })?;

        let deadline = Instant::now() + LIFETIME;
        let (callback, challenge) = on_storage_thread(move || {
            let (prepared, challenge) = PreparedCallback::bind(0).map_err(|_| unavailable())?;
            let callback = prepared
                .start_with_issuer(CALLBACK_PATH, "poe-oauth-callback", deadline, ISSUER)
                .map_err(|_| unavailable())?;
            Ok((callback, challenge))
        })
        .await?;
        let redirect = format!("http://127.0.0.1:{}{CALLBACK_PATH}", challenge.port);
        let mut verification =
            Url::parse(&format!("{ISSUER}/oauth/authorize")).map_err(|_| unavailable())?;
        verification.query_pairs_mut().extend_pairs([
            ("client_id", client_id.as_str()),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", "apikey:create"),
            ("state", &challenge.state),
            ("code_challenge", &challenge.challenge),
            ("code_challenge_method", "S256"),
        ]);
        let flow_id = Uuid::new_v4().to_string();
        let pending = ProviderConnectionFlow::Pending {
            flow_id: flow_id.clone(),
            expires_at_ms: now_ms() + LIFETIME.as_millis() as u64,
            retry_after_seconds: 1,
        };
        let attempt = Arc::new(Attempt {
            tenant: registry.context.tenant.clone(),
            directory: registry.context.directory.clone(),
            status: tokio::sync::Mutex::new(Ok(pending.clone())),
            cancel: CancellationToken::new(),
        });
        ATTEMPTS.lock().map_err(|_| unavailable())?.insert(flow_id.clone(), attempt.clone());
        tokio::spawn(async move {
            let complete = async {
                let code = loop {
                    if let Some(code) = callback.take().map_err(|_| unavailable())? {
                        match code {
                            Ok(code) => break code,
                            Err(AuthErrorCode::AuthorizationDenied) => return Ok(None),
                            Err(_) => return Err(exchange_failed()),
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                };
                exchange(&client_id, &redirect, &code.code, &code.verifier, &attempt.cancel)
                    .await
                    .map(Some)
            };
            let result = tokio::select! {
                biased;
                () = attempt.cancel.cancelled() => None,
                () = tokio::time::sleep_until(deadline.into()) => None,
                result = complete => Some(result),
            };
            drop(callback);
            let mut status = attempt.status.lock().await;
            if matches!(*status, Ok(ProviderConnectionFlow::Pending { .. })) {
                *status = match result {
                    Some(Ok(Some((key, expires_at_ms)))) => {
                        on_storage_thread(move || {
                            registry
                                .store
                                .save_poe_oauth(&registry.owner(), &key, expires_at_ms, select)
                                .map(|connection| ProviderConnectionFlow::Connected { connection })
                        })
                        .await
                    }
                    Some(Ok(None)) => Ok(ProviderConnectionFlow::Denied),
                    Some(Err(error)) => Err(error),
                    None => Ok(ProviderConnectionFlow::Expired),
                };
            }
            drop(status);
            tokio::time::sleep(RETENTION).await;
            if let Ok(mut attempts) = ATTEMPTS.lock() {
                attempts.remove(&flow_id);
            }
        });
        Ok(ProviderConnectResult::Pending {
            flow: pending,
            challenge: Some(ProviderConnectionChallenge {
                verification_url: verification.to_string(),
                user_code: None,
            }),
        })
    })
}

fn flow(
    registry: Registry,
    id: String,
    operation: FlowOperation,
) -> HostFuture<Result<ProviderConnectionFlow, ApiError>> {
    Box::pin(async move {
        let attempt = ATTEMPTS
            .lock()
            .map_err(|_| unavailable())?
            .get(&id)
            .filter(|attempt| {
                attempt.tenant == registry.context.tenant
                    && attempt.directory == registry.context.directory
            })
            .cloned()
            .ok_or_else(|| ApiError::not_found("model connection flow not found"))?;
        let mut status = attempt.status.lock().await;
        if matches!(operation, FlowOperation::Cancel)
            && matches!(*status, Ok(ProviderConnectionFlow::Pending { .. }))
        {
            *status = Ok(ProviderConnectionFlow::Cancelled);
            attempt.cancel.cancel();
        }
        status
            .as_ref()
            .cloned()
            .map_err(|error| ApiError { status: error.status, message: error.message.clone() })
    })
}

#[derive(Deserialize)]
struct Token {
    api_key: String,
    api_key_expires_in: Option<u64>,
}

async fn exchange(
    client_id: &str,
    redirect: &str,
    code: &str,
    verifier: &str,
    cancel: &CancellationToken,
) -> Result<(String, Option<u64>), ApiError> {
    let client = upstream::upstream_http_client_builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| unavailable())?;
    let url = Url::parse(&format!("{}/token", api_origin())).map_err(|_| unavailable())?;
    let request = client
        .post(url.clone())
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("redirect_uri", redirect),
            ("code", code),
            ("code_verifier", verifier),
        ])
        .build()
        .map_err(|_| exchange_failed())?;
    let mut response =
        upstream::execute(&client, &url, request, cancel).await.map_err(|_| exchange_failed())?;
    if !response.status().is_success() {
        return Err(exchange_failed());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| exchange_failed())? {
        if body.len() + chunk.len() > 16 * 1024 {
            return Err(exchange_failed());
        }
        body.extend_from_slice(&chunk);
    }
    let token: Token = serde_json::from_slice(&body).map_err(|_| exchange_failed())?;
    let key = token.api_key.trim();
    if key.is_empty() || key.len() > 8192 || !key.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(exchange_failed());
    }
    let expires_at_ms = token
        .api_key_expires_in
        .map(|seconds| {
            seconds
                .checked_mul(1000)
                .and_then(|millis| now_ms().checked_add(millis))
                .ok_or_else(exchange_failed)
        })
        .transpose()?;
    Ok((key.to_owned(), expires_at_ms))
}

fn now_ms() -> u64 {
    chrono::Utc::now().timestamp_millis().max(0) as u64
}

fn exchange_failed() -> ApiError {
    ApiError { status: StatusCode::BAD_GATEWAY, message: "Poe token exchange failed".into() }
}

pub(in crate::provider) fn check(credential: &ConnectionCredential) -> Result<(), ApiError> {
    let ConnectionCredential::PoeOAuth { expires_at_ms, .. } = credential else {
        return Err(unsupported());
    };
    if expires_at_ms.is_some_and(|expires| expires <= now_ms()) {
        return Err(ApiError {
            status: StatusCode::UNAUTHORIZED,
            message: "Poe API key expired. Log in with Poe again.".into(),
        });
    }
    Ok(())
}
