//! Snowflake Cortex grants are bound to the gateway's registered Snowflake OAuth client.
//!
//! SHIJU_SNOWFLAKE_OAUTH_REGISTRATIONS is a JSON object keyed by canonical Snowflake
//! account identifier. Entries specify client_id, client_secret and callback_port.
//! Register http://127.0.0.1:<callback_port>/oauth/snowflake/callback with Snowflake
//! and allow a non-TLS loopback redirect in the custom OAuth integration. Configure
//! that integration to require PKCE and issue refresh tokens.

use super::{
    ApiError, ConnectionCredential, FlowOperation, HostFuture, Method, Registry, StatusCode,
    invalid_input, on_storage_thread, unavailable, unsupported,
};
use crate::provider::model_catalog::AuthorizedModels;
use app_auth_core::browser_callback::PreparedCallback;
use gateway_provider::SelectedConnection;
use model_transport::{credential::BoundCredential, upstream};
use model_types::{
    ApiInfo, ProviderConnectRequest, ProviderConnectResult, ProviderConnectionChallenge,
    ProviderConnectionFlow, ProviderConnectionKind,
};
use reqwest::{RequestBuilder, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, LazyLock, Mutex, Weak},
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use vw_api_app_auth::AuthErrorCode;
use vw_api_transport::TenantScope;

pub(crate) const METHOD_ID: &str = "snowflake-browser";
pub(super) const PROVIDER: &str = "snowflake-cortex";
const REGISTRATIONS_ENV: &str = "SHIJU_SNOWFLAKE_OAUTH_REGISTRATIONS";
const CALLBACK_PATH: &str = "/oauth/snowflake/callback";
const LIFETIME: Duration = Duration::from_secs(600);
const RETENTION: Duration = Duration::from_secs(300);

pub(super) const METHOD: Method = Method {
    id: METHOD_ID,
    label: "Snowflake browser login",
    kind: ProviderConnectionKind::Browser,
    trusted_login_hosts: &[],
    fields: &[
        ("account", "Snowflake account", false),
        ("role", "Snowflake role (optional)", false),
    ],
    capabilities: &[],
    available: |registry| {
        if registry.context.browser_on_gateway_host && !registrations().is_empty() {
            vec![PROVIDER.into()]
        } else {
            Vec::new()
        }
    },
    connect,
    flow: Some(flow),
};

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Registration {
    client_id: String,
    client_secret: String,
    callback_port: u16,
}

#[cfg(test)]
pub(super) static FIXTURES: LazyLock<Mutex<BTreeMap<String, Url>>> = LazyLock::new(Mutex::default);

pub(super) fn account(value: &str) -> Result<String, ApiError> {
    let lower = value.trim().to_ascii_lowercase();
    let host = lower.strip_prefix("https://").unwrap_or(&lower).trim_end_matches('/');
    let account = host.strip_suffix(".snowflakecomputing.com").unwrap_or(host);
    if account.is_empty()
        || account.len() > 220
        || !account.split('.').all(|label| {
            label.len() <= 63
                && label.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
                && label.as_bytes().last().is_some_and(u8::is_ascii_alphanumeric)
                && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err(invalid_input());
    }
    Ok(account.into())
}

fn registrations() -> BTreeMap<String, Registration> {
    let Some(raw) = std::env::var_os(REGISTRATIONS_ENV) else {
        return BTreeMap::new();
    };
    let Ok(entries) =
        serde_json::from_str::<BTreeMap<String, Registration>>(&raw.to_string_lossy())
    else {
        return BTreeMap::new();
    };
    entries
        .into_iter()
        .filter(|(name, registration)| {
            account(name).is_ok_and(|canonical| canonical == *name)
                && valid_secret(&registration.client_id)
                && registration.client_id != "LOCAL_APPLICATION"
                && valid_secret(&registration.client_secret)
                && registration.callback_port != 0
        })
        .collect()
}

pub(super) fn trusted_hosts() -> Vec<String> {
    registrations().into_keys().map(|name| format!("{name}.snowflakecomputing.com")).collect()
}

fn origin(account: &str) -> Result<Url, ApiError> {
    #[cfg(test)]
    if let Some(url) = FIXTURES.lock().map_err(|_| unavailable())?.get(account) {
        return Ok(url.clone());
    }
    Url::parse(&format!("https://{account}.snowflakecomputing.com/")).map_err(|_| unavailable())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    account: String,
    role: Option<String>,
}

fn role_scope(role: &str) -> String {
    if role.is_empty() {
        "refresh_token".into()
    } else if role.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)) {
        format!("refresh_token session:role:{role}")
    } else {
        let encoded: String = url::form_urlencoded::byte_serialize(role.as_bytes()).collect();
        format!("refresh_token session:role-encoded:{}", encoded.replace('+', "%20"))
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
        if !registry.context.browser_on_gateway_host {
            return Err(ApiError::conflict(
                "Snowflake browser login requires a local gateway browser",
            ));
        }
        let input: Input = serde_json::from_value(request.input).map_err(|_| invalid_input())?;
        let account = account(&input.account)?;
        let role = input.role.unwrap_or_default().trim().to_owned();
        if role.len() > 1024 || role.chars().any(char::is_control) {
            return Err(invalid_input());
        }
        let registration = registration(&account, None)?;
        let origin = origin(&account)?;
        let issuer = origin.origin().ascii_serialization();
        let port = registration.callback_port;
        let deadline = Instant::now() + LIFETIME;
        let (callback, challenge) = on_storage_thread(move || {
            let (prepared, challenge) =
                PreparedCallback::bind(port).map_err(|error| match error {
                    AuthErrorCode::Conflict => {
                        ApiError::conflict("Snowflake callback port is busy")
                    }
                    _ => unavailable(),
                })?;
            let callback = prepared
                .start_with_issuer(CALLBACK_PATH, "snowflake-oauth-callback", deadline, issuer)
                .map_err(|_| unavailable())?;
            Ok((callback, challenge))
        })
        .await?;
        let redirect = format!("http://127.0.0.1:{}{CALLBACK_PATH}", challenge.port);
        let mut authorization = origin.join("oauth/authorize").map_err(|_| unavailable())?;
        authorization.query_pairs_mut().extend_pairs([
            ("client_id", registration.client_id.as_str()),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", &role_scope(&role)),
            ("state", &challenge.state),
            ("code_challenge", &challenge.challenge),
            ("code_challenge_method", "S256"),
        ]);
        let id = Uuid::new_v4().to_string();
        let pending = ProviderConnectionFlow::Pending {
            flow_id: id.clone(),
            expires_at_ms: now_ms() + LIFETIME.as_millis() as u64,
            retry_after_seconds: 1,
        };
        let attempt = Arc::new(Attempt {
            tenant: registry.context.tenant.clone(),
            directory: registry.context.directory.clone(),
            status: tokio::sync::Mutex::new(Ok(pending.clone())),
            cancel: CancellationToken::new(),
        });
        ATTEMPTS.lock().map_err(|_| unavailable())?.insert(id.clone(), attempt.clone());
        tokio::spawn(async move {
            let complete = async {
                let code = loop {
                    if let Some(result) = callback.take().map_err(|_| unavailable())? {
                        match result {
                            Ok(code) => break code,
                            Err(AuthErrorCode::AuthorizationDenied) => return Ok(None),
                            Err(_) => return Err(oauth_failed()),
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                };
                let token = registration
                    .exchange(
                        &account,
                        &[
                            ("grant_type", "authorization_code"),
                            ("redirect_uri", &redirect),
                            ("code", &code.code),
                            ("code_verifier", &code.verifier),
                        ],
                    )
                    .await?;
                if token.username.as_deref().is_none_or(|name| {
                    name.is_empty() || name.len() > 1024 || name.chars().any(char::is_control)
                }) {
                    return Err(oauth_failed());
                }
                Ok(Some(token))
            };
            let result = tokio::select! {
                biased;
                () = attempt.cancel.cancelled() => None,
                () = tokio::time::sleep_until(deadline.into()) => None,
                result = complete => Some(result),
            };
            drop(callback);
            {
                let mut status = attempt.status.lock().await;
                if matches!(*status, Ok(ProviderConnectionFlow::Pending { .. })) {
                    *status = match result {
                        Some(Ok(Some(token))) => {
                            on_storage_thread(move || {
                                let client_id = registration.client_id;
                                self::registration(&account, Some(&client_id))?;
                                let grant = Grant { account, role, client_id, token };
                                let binding = grant.binding()?;
                                let plain =
                                    serde_json::to_string(&grant).map_err(|_| unavailable())?;
                                registry
                                    .store
                                    .save_snowflake_oauth(
                                        &registry.owner(),
                                        binding,
                                        &plain,
                                        select,
                                    )
                                    .map(|connection| ProviderConnectionFlow::Connected {
                                        connection,
                                    })
                            })
                            .await
                        }
                        Some(Ok(None)) => Ok(ProviderConnectionFlow::Denied),
                        Some(Err(error)) => Err(error),
                        None => Ok(ProviderConnectionFlow::Expired),
                    };
                }
            }
            tokio::time::sleep(RETENTION).await;
            if let Ok(mut attempts) = ATTEMPTS.lock() {
                attempts.remove(&id);
            }
        });
        Ok(ProviderConnectResult::Pending {
            flow: pending,
            challenge: Some(ProviderConnectionChallenge {
                verification_url: authorization.into(),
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

fn registration(account: &str, client: Option<&str>) -> Result<Registration, ApiError> {
    registrations()
        .remove(account)
        .filter(|registered| client.is_none_or(|id| registered.client_id == id))
        .ok_or_else(|| ApiError {
            status: StatusCode::FORBIDDEN,
            message: "Snowflake account has no matching gateway OAuth registration".into(),
        })
}

#[derive(Deserialize, Serialize)]
struct Grant {
    account: String,
    role: String,
    client_id: String,
    token: Token,
}

impl Grant {
    fn binding(&self) -> Result<String, ApiError> {
        use sha2::{Digest, Sha256};
        let name = self.token.username.as_ref().ok_or_else(oauth_failed)?;
        let identity = serde_json::to_vec(&(&self.account, &self.role, &self.client_id, name))
            .map_err(|_| unavailable())?;
        Ok(hex::encode(Sha256::digest(identity)))
    }

    fn endpoint(&self) -> Result<ApiInfo, ApiError> {
        cortex_endpoint(&self.account)
    }
}

pub(super) fn cortex_endpoint(account: &str) -> Result<ApiInfo, ApiError> {
    let url = origin(account)?.join("api/v2/cortex/v1").map_err(|_| unavailable())?;
    Ok(ApiInfo {
        id: String::new(),
        url: url.into(),
        adapter: "openai-compatible".into(),
        protocols: None,
    })
}

pub(super) async fn discover_models(
    account: &str,
    token: &str,
    oauth: bool,
) -> Result<AuthorizedModels, ApiError> {
    #[derive(Deserialize)]
    struct ModelList {
        models: Vec<String>,
    }
    let url = origin(account)?.join("api/v2/cortex/models").map_err(|_| unavailable())?;
    let list: ModelList = request(|client| {
        let request = client.get(url).bearer_auth(token);
        if oauth {
            request.header("X-Snowflake-Authorization-Token-Type", "OAUTH")
        } else {
            request
        }
    })
    .await?;
    let ids = list
        .models
        .into_iter()
        .filter(|id| !id.is_empty() && id.len() <= 512 && !id.chars().any(char::is_control))
        .collect();
    Ok(AuthorizedModels::with_endpoint(ids, cortex_endpoint(account)?))
}

#[derive(Deserialize, Serialize)]
struct Token {
    access_token: String,
    refresh_token: Option<String>,
    username: Option<String>,
    expires_at: u64,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    username: Option<String>,
    expires_in: u64,
    token_type: String,
}

impl Registration {
    async fn exchange(&self, account: &str, fields: &[(&str, &str)]) -> Result<Token, ApiError> {
        let endpoint = origin(account)?.join("oauth/token-request").map_err(|_| unavailable())?;
        let grant: TokenResponse = request(|client| {
            client.post(endpoint).form(fields).basic_auth(
                encode_form_component(&self.client_id),
                Some(encode_form_component(&self.client_secret)),
            )
        })
        .await
        .map_err(|error| {
            if matches!(
                error.status,
                StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
            ) {
                reauthorize()
            } else {
                error
            }
        })?;
        if !grant.token_type.eq_ignore_ascii_case("bearer")
            || !valid_secret(&grant.access_token)
            || grant.refresh_token.as_deref().is_some_and(|value| !valid_secret(value))
            || grant.expires_in == 0
        {
            return Err(oauth_failed());
        }
        let expires_at = grant
            .expires_in
            .checked_mul(1000)
            .and_then(|millis| now_ms().checked_add(millis))
            .ok_or_else(oauth_failed)?;
        Ok(Token {
            access_token: grant.access_token,
            refresh_token: grant.refresh_token,
            username: grant.username,
            expires_at,
        })
    }
}

fn encode_form_component(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

pub(super) fn valid_secret(token: &str) -> bool {
    !token.is_empty() && token.len() <= 8192 && token.bytes().all(|b| b.is_ascii_graphic())
}

async fn request<T: DeserializeOwned>(
    build: impl FnOnce(&reqwest::Client) -> RequestBuilder,
) -> Result<T, ApiError> {
    let client = upstream::upstream_http_client_builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| unavailable())?;
    let request = build(&client).build().map_err(|_| oauth_failed())?;
    let url = request.url().clone();
    let mut response = upstream::execute(&client, &url, request, &CancellationToken::new())
        .await
        .map_err(|_| oauth_failed())?;
    if !response.status().is_success() {
        return Err(ApiError {
            status: match response.status() {
                status @ (StatusCode::BAD_REQUEST
                | StatusCode::UNAUTHORIZED
                | StatusCode::FORBIDDEN
                | StatusCode::TOO_MANY_REQUESTS) => status,
                _ => StatusCode::BAD_GATEWAY,
            },
            message: "Snowflake request failed".into(),
        });
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| oauth_failed())? {
        if body.len() + chunk.len() > 2 * 1024 * 1024 {
            return Err(oauth_failed());
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).map_err(|_| oauth_failed())
}

fn now_ms() -> u64 {
    chrono::Utc::now().timestamp_millis().max(0) as u64
}

fn oauth_failed() -> ApiError {
    ApiError { status: StatusCode::BAD_GATEWAY, message: "Snowflake request failed".into() }
}

fn reauthorize() -> ApiError {
    ApiError { status: StatusCode::UNAUTHORIZED, message: "Sign in to Snowflake again".into() }
}

#[derive(Clone)]
pub(crate) struct Account {
    tenant: TenantScope,
    directory: String,
    connection: String,
    revision: String,
}

type GrantLocks = HashMap<String, Weak<tokio::sync::Mutex<()>>>;

fn grant_lock(id: &str) -> Result<Arc<tokio::sync::Mutex<()>>, ApiError> {
    static LOCKS: LazyLock<Mutex<GrantLocks>> = LazyLock::new(Mutex::default);
    let mut locks = LOCKS.lock().map_err(|_| unavailable())?;
    locks.retain(|_, lock| lock.strong_count() > 0);
    if let Some(lock) = locks.get(id).and_then(Weak::upgrade) {
        return Ok(lock);
    }
    let lock = Arc::new(tokio::sync::Mutex::new(()));
    locks.insert(id.into(), Arc::downgrade(&lock));
    Ok(lock)
}

impl Account {
    pub(in crate::provider) fn selected(
        tenant: &TenantScope,
        directory: &str,
        selection: &SelectedConnection,
    ) -> Result<Self, ApiError> {
        if selection.summary.provider_id != PROVIDER
            || selection.summary.method_id != METHOD_ID
            || !matches!(selection.credential, ConnectionCredential::SnowflakeOAuth { .. })
        {
            return Err(unsupported());
        }
        Ok(Self {
            tenant: tenant.clone(),
            directory: directory.into(),
            connection: selection.summary.connection_id.clone(),
            revision: selection.revision.clone(),
        })
    }

    fn require_selection(&self, registry: &Registry) -> Result<SelectedConnection, ApiError> {
        registry
            .store
            .catalog_connections(&registry.owner())?
            .remove(PROVIDER)
            .flatten()
            .filter(|selection| {
                selection.summary.connection_id == self.connection
                    && selection.revision == self.revision
            })
            .ok_or_else(|| ApiError::conflict("Snowflake model connection changed"))
    }

    async fn grant(self) -> Result<Grant, ApiError> {
        // Keep single-use refresh tokens durable if the caller cancels a request during rotation.
        tokio::spawn(async move {
            let lock = grant_lock(&self.connection)?;
            let _guard = lock.lock().await;
            let wanted = self.clone();
            let (registry, mut grant, previous) = on_storage_thread(move || {
                let registry = super::chatgpt::open_registry(&wanted.tenant, &wanted.directory)?;
                let selected = wanted.require_selection(&registry)?;
                let ConnectionCredential::SnowflakeOAuth { binding, encrypted } =
                    selected.credential
                else {
                    return Err(unsupported());
                };
                let plain = registry.store.open_api_key(&encrypted)?;
                let grant: Grant = serde_json::from_str(&plain).map_err(|_| unavailable())?;
                if grant.binding()? != binding {
                    return Err(unavailable());
                }
                Ok((registry, grant, encrypted))
            })
            .await?;
            let registration = registration(&grant.account, Some(&grant.client_id))?;
            let now = now_ms();
            if grant.token.expires_at > now.saturating_add(30_000)
                || (grant.token.refresh_token.is_none() && grant.token.expires_at > now)
            {
                return Ok(grant);
            }
            let refresh = grant.token.refresh_token.as_deref().ok_or_else(reauthorize)?;
            let mut token = registration
                .exchange(
                    &grant.account,
                    &[("grant_type", "refresh_token"), ("refresh_token", refresh)],
                )
                .await?;
            if token
                .username
                .as_ref()
                .is_some_and(|name| Some(name) != grant.token.username.as_ref())
            {
                return Err(reauthorize());
            }
            token.username = grant.token.username.take();
            token.refresh_token = token.refresh_token.or(grant.token.refresh_token.take());
            grant.token = token;
            on_storage_thread(move || {
                self::registration(&grant.account, Some(&grant.client_id))?;
                let plain = serde_json::to_string(&grant).map_err(|_| unavailable())?;
                registry.store.rotate_snowflake_oauth(
                    &registry.owner(),
                    &self.connection,
                    &previous,
                    &plain,
                )?;
                self.require_selection(&registry)?;
                Ok(grant)
            })
            .await
        })
        .await
        .map_err(|_| unavailable())?
    }

    pub(in crate::provider) async fn catalog(
        self,
        discover: bool,
    ) -> Result<Option<AuthorizedModels>, ApiError> {
        let grant = self.grant().await?;
        if !discover {
            return Ok(None);
        }
        discover_models(&grant.account, &grant.token.access_token, true).await.map(Some)
    }

    pub(super) async fn credential(self) -> Result<BoundCredential, StatusCode> {
        let grant = self.grant().await.map_err(|error| error.status)?;
        let endpoint = grant.endpoint().map_err(|error| error.status)?;
        BoundCredential::snowflake_oauth(grant.token.access_token, &endpoint)
    }
}
