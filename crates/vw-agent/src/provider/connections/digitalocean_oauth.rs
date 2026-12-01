//! DigitalOcean public-client login and team-scoped inference discovery.

use super::{
    ApiError, ConnectionCredential, ConnectionReply, FlowOperation, HostFuture, Method, Registry,
    StatusCode, invalid_input, on_storage_thread, unavailable, unsupported,
};
use crate::provider::model_catalog::{AuthorizedModels, ConnectionModel};
use app_auth_core::browser_callback::PreparedCallback;
use gateway_provider::SelectedConnection;
use model_transport::upstream;
use model_types::{
    ApiInfo, ProviderConnectRequest, ProviderConnectResult, ProviderConnectionChallenge,
    ProviderConnectionFlow, ProviderConnectionKind,
};
use reqwest::{Client, RequestBuilder, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Arc, LazyLock, Mutex, Weak},
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use vw_api_app_auth::AuthErrorCode;
use vw_api_transport::TenantScope;

pub(in crate::provider) const METHOD_ID: &str = "digitalocean-browser";
pub(super) const PROVIDER: &str = "digitalocean";
const ISSUER: &str = "https://cloud.digitalocean.com";
const SCOPE: &str = "genai:read inference:query";
const CALLBACK_PATH: &str = "/oauth/digitalocean/callback";
const LIFETIME: Duration = Duration::from_secs(600);
const RETENTION: Duration = Duration::from_secs(300);

pub(super) const METHOD: Method = Method {
    id: METHOD_ID,
    label: "DigitalOcean browser login",
    kind: ProviderConnectionKind::Browser,
    trusted_login_hosts: &["cloud.digitalocean.com"],
    fields: &[],
    capabilities: &[],
    available: |registry| {
        if registry.context.browser_on_gateway_host { vec![PROVIDER.into()] } else { Vec::new() }
    },
    connect,
    flow: Some(flow),
};

#[cfg(any(test, feature = "model-connection-test-support"))]
static TEST_ORIGIN: std::sync::OnceLock<String> = std::sync::OnceLock::new();

#[cfg(any(test, feature = "model-connection-test-support"))]
pub(super) fn set_test_origin(origin: String) {
    TEST_ORIGIN.set(origin).expect("DigitalOcean fixture already configured");
}

fn origin(production: &'static str) -> &'static str {
    #[cfg(any(test, feature = "model-connection-test-support"))]
    if let Some(origin) = TEST_ORIGIN.get() {
        return origin;
    }
    production
}

fn endpoint() -> ApiInfo {
    ApiInfo {
        id: String::new(),
        url: format!("{}/v1", origin("https://inference.do-ai.run")),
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
            return Err(ApiError::conflict(
                "DigitalOcean browser login requires a local gateway browser",
            ));
        }
        let deadline = Instant::now() + LIFETIME;
        let (callback, challenge) = on_storage_thread(move || {
            let (prepared, challenge) = PreparedCallback::bind(0).map_err(|_| unavailable())?;
            let callback = prepared
                .start_with_issuer(
                    CALLBACK_PATH,
                    "digitalocean-oauth-callback",
                    deadline,
                    origin(ISSUER),
                )
                .map_err(|_| unavailable())?;
            Ok((callback, challenge))
        })
        .await?;
        let redirect = format!("http://127.0.0.1:{}{CALLBACK_PATH}", challenge.port);
        let registration = Registration::create(&redirect).await?;
        let mut verification = oauth_url("authorize")?;
        verification.query_pairs_mut().extend_pairs([
            ("client_id", registration.client_id.as_str()),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", SCOPE),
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
                            Err(_) => return Err(upstream_failed()),
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                };
                registration
                    .exchange(&[
                        ("grant_type", "authorization_code"),
                        ("redirect_uri", &redirect),
                        ("code", &code.code),
                        ("code_verifier", &code.verifier),
                    ])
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
            let grant = match result {
                Some(Ok(Some(grant))) => {
                    if matches!(*status, Ok(ProviderConnectionFlow::Pending { .. })) {
                        let stored =
                            Grant { registration: registration.clone(), token: grant.clone() };
                        *status = on_storage_thread(move || {
                            let value =
                                serde_json::to_string(&stored).map_err(|_| unavailable())?;
                            registry
                                .store
                                .save_digitalocean_oauth(&registry.owner(), &value, select)
                                .map(|connection| ProviderConnectionFlow::Connected { connection })
                        })
                        .await;
                    }
                    Some(grant)
                }
                outcome => {
                    if matches!(*status, Ok(ProviderConnectionFlow::Pending { .. })) {
                        *status = match outcome {
                            Some(Err(error)) => Err(error),
                            Some(Ok(_)) => Ok(ProviderConnectionFlow::Denied),
                            None => Ok(ProviderConnectionFlow::Expired),
                        };
                    }
                    None
                }
            };
            let saved = matches!(*status, Ok(ProviderConnectionFlow::Connected { .. }));
            drop(status);
            if !saved {
                let _ =
                    registration.revoke(grant.as_ref().map(|token| token.access.as_str())).await;
            }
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

#[derive(Clone, Deserialize, Serialize)]
struct Registration {
    client_id: String,
    registration_access_token: String,
}

impl Registration {
    async fn create(redirect: &str) -> Result<Self, ApiError> {
        let client = client()?;
        let response = send(
            &client,
            client.post(oauth_url("register")?).json(&json!({
                "client_name": "ShiJu",
                "redirect_uris": [redirect],
                "grant_types": ["authorization_code", "refresh_token"],
                "response_types": ["code"],
                "token_endpoint_auth_method": "none"
            })),
        )
        .await?;
        let registration: Self = decode(response).await?;
        if !registration.client_id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            || !valid_secret(&registration.client_id)
            || !valid_secret(&registration.registration_access_token)
        {
            return Err(upstream_failed());
        }
        Ok(registration)
    }

    async fn exchange(&self, form: &[(&str, &str)]) -> Result<Token, ApiError> {
        let mut fields = form.to_vec();
        fields.push(("client_id", &self.client_id));
        let client = client()?;
        let response = execute(&client, client.post(oauth_url("token")?).form(&fields)).await?;
        if response.status() == StatusCode::BAD_REQUEST {
            let error: TokenError = decode(response).await?;
            return Err(if error.error == "invalid_grant" {
                ApiError {
                    status: StatusCode::UNAUTHORIZED,
                    message: "DigitalOcean authorization expired or was revoked. Log in again."
                        .into(),
                }
            } else {
                upstream_failed()
            });
        }
        let grant: TokenResponse = decode(ensure_success(response)?).await?;
        if !grant.token_type.eq_ignore_ascii_case("bearer")
            || !SCOPE
                .split_whitespace()
                .all(|scope| grant.scope.split_whitespace().any(|s| s == scope))
            || !valid_secret(&grant.access_token)
            || !valid_secret(&grant.refresh_token)
        {
            return Err(ApiError {
                status: StatusCode::FORBIDDEN,
                message: "DigitalOcean did not grant Router and inference access".into(),
            });
        }
        let expires_at = grant
            .expires_in
            .checked_mul(1000)
            .and_then(|millis| now_ms().checked_add(millis))
            .ok_or_else(upstream_failed)?;
        Ok(Token {
            access: grant.access_token,
            refresh: grant.refresh_token,
            identity: grant.info,
            expires_at,
        })
    }

    async fn revoke(&self, access: Option<&str>) -> Result<(), ApiError> {
        let client = client()?;
        if let Some(access) = access {
            let _ = send(
                &client,
                client.post(oauth_url("revoke")?).bearer_auth(access).form(&[("token", access)]),
            )
            .await;
        }
        // Deleting the registration also invalidates all its tokens and grants.
        send(
            &client,
            client
                .delete(oauth_url(&format!("register/{}", self.client_id))?)
                .bearer_auth(&self.registration_access_token),
        )
        .await
        .map(drop)
    }
}

#[derive(Deserialize)]
struct TokenError {
    error: String,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
    expires_in: u64,
    token_type: String,
    scope: String,
    info: Identity,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
struct Identity {
    uuid: Uuid,
    team_uuid: Uuid,
}

#[derive(Clone, Deserialize, Serialize)]
struct Token {
    access: String,
    refresh: String,
    identity: Identity,
    expires_at: u64,
}

#[derive(Deserialize, Serialize)]
struct Grant {
    registration: Registration,
    token: Token,
}

fn load(registry: &Registry, credential: &ConnectionCredential) -> Result<Grant, ApiError> {
    let ConnectionCredential::DigitalOceanOAuth { encrypted } = credential else {
        return Err(unsupported());
    };
    let plain = registry.store.open_api_key(encrypted)?;
    serde_json::from_str(&plain).map_err(|_| unavailable())
}

fn client() -> Result<Client, ApiError> {
    upstream::upstream_http_client_builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| unavailable())
}

fn oauth_url(path: &str) -> Result<Url, ApiError> {
    Url::parse(&format!("{}/v1/oauth/{path}", origin(ISSUER))).map_err(|_| unavailable())
}

async fn send(client: &Client, request: RequestBuilder) -> Result<reqwest::Response, ApiError> {
    ensure_success(execute(client, request).await?)
}

async fn execute(client: &Client, request: RequestBuilder) -> Result<reqwest::Response, ApiError> {
    let request = request.build().map_err(|_| upstream_failed())?;
    let url = request.url().clone();
    upstream::execute(client, &url, request, &CancellationToken::new())
        .await
        .map_err(|_| upstream_failed())
}

fn ensure_success(response: reqwest::Response) -> Result<reqwest::Response, ApiError> {
    match response.status() {
        status if status.is_success() => Ok(response),
        status @ (StatusCode::UNAUTHORIZED
        | StatusCode::FORBIDDEN
        | StatusCode::TOO_MANY_REQUESTS) => {
            Err(ApiError { status, message: "DigitalOcean authorization or quota rejected".into() })
        }
        _ => Err(upstream_failed()),
    }
}

async fn decode<T: DeserializeOwned>(mut response: reqwest::Response) -> Result<T, ApiError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| upstream_failed())? {
        if body.len() + chunk.len() > 2 * 1024 * 1024 {
            return Err(upstream_failed());
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).map_err(|_| upstream_failed())
}

fn valid_secret(token: &str) -> bool {
    !token.is_empty() && token.len() <= 8192 && token.bytes().all(|b| b.is_ascii_graphic())
}

fn now_ms() -> u64 {
    chrono::Utc::now().timestamp_millis().max(0) as u64
}

fn upstream_failed() -> ApiError {
    ApiError { status: StatusCode::BAD_GATEWAY, message: "DigitalOcean request failed".into() }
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
    locks.insert(id.to_owned(), Arc::downgrade(&lock));
    Ok(lock)
}

pub(super) async fn disconnect(
    registry: Registry,
    id: String,
) -> Result<ConnectionReply, ApiError> {
    // Keep the local removal and remote revocation together even if the request is cancelled.
    tokio::spawn(async move {
        let lock = grant_lock(&id)?;
        let _guard = lock.lock().await;
        let (grant, removed) = on_storage_thread(move || {
            let owner = registry.owner();
            let (summary, credential) = registry.resolve_connection(&owner, &id)?;
            if summary.method_id != METHOD_ID {
                return Err(unsupported());
            }
            let grant = load(&registry, &credential);
            let removed = registry.store.disconnect(&owner, &id)?;
            Ok((grant, removed))
        })
        .await?;
        let grant = grant?;
        // Deleting the grant locally invalidates the selection even if the vendor is down.
        let access = (grant.token.expires_at > now_ms()).then_some(grant.token.access.as_str());
        grant.registration.revoke(access).await?;
        Ok(ConnectionReply::Removed(removed))
    })
    .await
    .map_err(|_| unavailable())?
}

pub(in crate::provider) struct Account {
    tenant: TenantScope,
    directory: String,
    connection: String,
    revision: String,
}

impl Account {
    pub(in crate::provider) fn selected(
        tenant: &TenantScope,
        directory: &str,
        selection: &SelectedConnection,
    ) -> Result<Self, ApiError> {
        if selection.summary.provider_id != PROVIDER
            || selection.summary.method_id != METHOD_ID
            || !matches!(selection.credential, ConnectionCredential::DigitalOceanOAuth { .. })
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

    pub(in crate::provider) async fn access_token(self) -> Result<String, ApiError> {
        // Public-client refresh tokens are single-use. A cancelled relay cannot discard a rotation.
        tokio::spawn(async move {
            let lock = grant_lock(&self.connection)?;
            let _guard = lock.lock().await;
            let id = self.connection.clone();
            let revision = self.revision.clone();
            let (registry, grant, previous) = on_storage_thread(move || {
                let registry = super::chatgpt::open_registry(&self.tenant, &self.directory)?;
                let selection = require_selection(&registry, &id, &revision)?;
                let grant = load(&registry, &selection.credential)?;
                let ConnectionCredential::DigitalOceanOAuth { encrypted } = selection.credential
                else {
                    return Err(unsupported());
                };
                Ok((registry, grant, encrypted))
            })
            .await?;
            if grant.token.expires_at > now_ms().saturating_add(30_000) {
                return Ok(grant.token.access);
            }
            let replacement = grant
                .registration
                .exchange(&[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", &grant.token.refresh),
                ])
                .await?;
            if replacement.identity != grant.token.identity {
                let _ = grant.registration.revoke(Some(&replacement.access)).await;
                return Err(ApiError {
                    status: StatusCode::FORBIDDEN,
                    message: "DigitalOcean returned a different account or team".into(),
                });
            }
            let grant = Grant { token: replacement, ..grant };
            on_storage_thread(move || {
                let owner = registry.owner();
                let plain = serde_json::to_string(&grant).map_err(|_| unavailable())?;
                registry.store.rotate_digitalocean_oauth(
                    &owner,
                    &self.connection,
                    &previous,
                    &plain,
                )?;
                require_selection(&registry, &self.connection, &self.revision)?;
                Ok(grant.token.access)
            })
            .await
        })
        .await
        .map_err(|_| unavailable())?
    }
}

fn require_selection(
    registry: &Registry,
    id: &str,
    revision: &str,
) -> Result<SelectedConnection, ApiError> {
    registry
        .store
        .catalog_connections(&registry.owner())?
        .remove(PROVIDER)
        .flatten()
        .filter(|selection| selection.summary.connection_id == id && selection.revision == revision)
        .ok_or_else(|| ApiError::conflict("DigitalOcean model connection changed"))
}

#[derive(Deserialize)]
struct ModelList {
    data: Vec<Model>,
}

#[derive(Deserialize)]
struct Model {
    id: String,
}

#[derive(Deserialize)]
struct RouterList {
    #[serde(default)]
    model_routers: Vec<Router>,
    meta: Option<Pagination>,
}

#[derive(Deserialize)]
struct Router {
    name: String,
}

#[derive(Deserialize)]
struct Pagination {
    total: usize,
}

pub(in crate::provider) async fn discover(access: &str) -> Result<AuthorizedModels, ApiError> {
    let client = client()?;
    let endpoint = endpoint();
    let models = async {
        let response =
            send(&client, client.get(format!("{}/models", endpoint.url)).bearer_auth(access))
                .await?;
        let list: ModelList = decode(response).await?;
        Ok::<_, ApiError>(
            list.data
                .into_iter()
                .map(|model| model.id)
                .filter(|id| !id.is_empty() && !id.starts_with("router:"))
                .collect::<BTreeSet<_>>(),
        )
    };
    let routers = async {
        let mut routers = BTreeMap::new();
        let mut count = 0;
        for page in 1..=100 {
            let response = send(
                &client,
                client
                    .get(format!(
                        "{}/v2/gen-ai/models/routers",
                        origin("https://api.digitalocean.com")
                    ))
                    .query(&[("page", page), ("per_page", 100)])
                    .bearer_auth(access),
            )
            .await?;
            let list: RouterList = decode(response).await?;
            let size = list.model_routers.len();
            count += size;
            for router in list.model_routers.into_iter().filter(|router| !router.name.is_empty()) {
                routers.insert(
                    format!("router:{}", router.name),
                    ConnectionModel {
                        endpoint: Some(endpoint.clone()),
                        tools: true,
                        vision: false,
                        reasoning: false,
                        reasoning_options: None,
                        context_limit: None,
                        input_limit: None,
                        output_limit: None,
                    },
                );
            }
            if list.meta.is_none_or(|meta| count >= meta.total) {
                return Ok(routers);
            }
            if size == 0 {
                break;
            }
        }
        Err(upstream_failed())
    };
    let (mut model_ids, overrides) = tokio::try_join!(models, routers)?;
    model_ids.extend(overrides.keys().cloned());
    Ok(AuthorizedModels { model_ids, endpoint: Some(endpoint), overrides })
}

pub(super) async fn relay_credential(
    account: Account,
) -> Result<model_transport::credential::BoundCredential, StatusCode> {
    let access = account.access_token().await.map_err(|error| error.status)?;
    model_transport::credential::BoundCredential::digitalocean_oauth(access, &endpoint())
}
