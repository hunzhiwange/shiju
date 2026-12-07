//! Copilot device connections reuse the execution host's managed account store.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use axum::http::{HeaderMap, HeaderValue, header};
use model_protocols::{
    ModelProtocol, ProtocolAuthentication, ProtocolEndpoint, ProtocolEvidence,
    ProtocolEvidenceKind, ProtocolModelScope,
};
use model_types::ProviderConnectionChallenge;
use sha2::{Digest, Sha256};
use vw_agent_apps::auth::{
    copilot::{CopilotAuth, CopilotDeviceStart, PUBLIC_AUTHORITY, canonical_authority},
    copilot_token::CopilotSession,
    flow::AuthFlows,
};
use vw_api_app_auth::{AuthFlow, AuthFlowId, AuthLoginMethod, AuthStartRequest, AuthStartResponse};
use vw_api_transport::TenantScope;

use super::*;

pub(in crate::provider) const METHOD_ID: &str = "copilot-device";
pub(in crate::provider) const ENTERPRISE_METHOD_ID: &str = "copilot-enterprise-device";
pub(in crate::provider) const PROVIDER: &str = "github-copilot";
const SERVICE: AuthService = AuthService::GithubCopilot;

struct Attempt {
    tenant: TenantScope,
    directory: String,
    principal: String,
    method: &'static str,
    authority: String,
    select: bool,
    started: CopilotDeviceStart,
    flows: AuthFlows,
    retain_until: Instant,
    connection: Mutex<Option<ProviderConnectionSummary>>,
}

static ATTEMPTS: LazyLock<Mutex<HashMap<String, Arc<Attempt>>>> = LazyLock::new(Mutex::default);
static ADAPTER: tokio::sync::OnceCell<Arc<CopilotAuth>> = tokio::sync::OnceCell::const_new();

#[cfg(any(test, feature = "model-connection-test-support"))]
tokio::task_local! {
    pub(super) static TEST_ADAPTER: Arc<CopilotAuth>;
}

async fn adapter() -> Result<Arc<CopilotAuth>, ApiError> {
    #[cfg(any(test, feature = "model-connection-test-support"))]
    if let Ok(adapter) = TEST_ADAPTER.try_with(Arc::clone) {
        return Ok(adapter);
    }
    ADAPTER
        .get_or_try_init(|| async { CopilotAuth::new().map(Arc::new) })
        .await
        .cloned()
        .map_err(auth_error)
}

fn authorize_start(registry: &Registry) -> Result<Authorization, ApiError> {
    let account = registry.authorize_managed(SERVICE)?;
    let policy = std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(std::path::PathBuf::from);
    let login = access::authorize_auth_flow_start(
        policy.as_deref(),
        &registry.context.headers,
        &registry.context.tenant,
        LOCAL_HOST_ID,
        SERVICE,
    )
    .map_err(managed_access_error)?;
    if login.host.id != account.host.id
        || login.host.credential_root != account.host.credential_root
        || account.host.credential_root.is_none()
    {
        return Err(managed_access_error(StatusCode::FORBIDDEN));
    }
    Ok(account)
}

pub(super) fn available(registry: &Registry) -> Vec<String> {
    authorize_start(registry).is_ok().then(|| PROVIDER.to_owned()).into_iter().collect()
}

pub(super) fn enterprise_hosts(registry: &Registry) -> Vec<String> {
    authorize_start(registry)
        .map(|authorization| authorization.host.github_enterprise_authorities)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|host| canonical_authority(Some(&host)).ok().filter(|value| value == &host))
        .filter(|host| host != PUBLIC_AUTHORITY)
        .collect()
}

pub(super) fn enterprise_available(registry: &Registry) -> Vec<String> {
    (!enterprise_hosts(registry).is_empty()).then(|| PROVIDER.to_owned()).into_iter().collect()
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    github_domain: Option<String>,
}

pub(super) fn connect(
    registry: Registry,
    request: ProviderConnectRequest,
    select: bool,
) -> HostFuture<Result<ProviderConnectResult, ApiError>> {
    Box::pin(async move {
        if request.provider_id != PROVIDER {
            return Err(unsupported());
        }
        let input: Input = if request.input.is_null() {
            Input::default()
        } else {
            serde_json::from_value(request.input).map_err(|_| invalid_input())?
        };
        let authorization = authorize_start(&registry)?;
        let method = match (request.method_id.as_str(), input.github_domain.as_deref()) {
            (METHOD_ID, None | Some(PUBLIC_AUTHORITY)) => METHOD_ID,
            (ENTERPRISE_METHOD_ID, Some(domain))
                if canonical_authority(Some(domain)).is_ok_and(|host| host != PUBLIC_AUTHORITY) =>
            {
                ENTERPRISE_METHOD_ID
            }
            _ => return Err(invalid_input()),
        };
        let authority = canonical_authority(input.github_domain.as_deref()).map_err(auth_error)?;
        let authorities: Vec<_> =
            authorization.host.github_enterprise_authorities.iter().map(String::as_str).collect();
        let scope = scope(&registry.context.tenant, &authorization.principal);
        let flows = AuthFlows::default();
        let started = adapter()
            .await?
            .start(
                &flows,
                scope,
                AuthStartRequest {
                    method: AuthLoginMethod::DeviceCode,
                    github_domain: input.github_domain,
                    region: None,
                    target_account_id: None,
                },
                &authorities,
            )
            .await
            .map_err(auth_error)?;
        let AuthStartResponse::Pending {
            flow_id,
            expires_at,
            retry_after_seconds,
            verification_url,
            user_code,
            ..
        } = started.response.clone();
        let expires_at_ms = expires_at.0 as u64;
        let remaining_ms =
            expires_at.0.saturating_sub(chrono::Utc::now().timestamp_millis()).max(0) as u64;
        let retain_until = Instant::now()
            .checked_add(
                Duration::from_millis(remaining_ms).saturating_add(Duration::from_secs(300)),
            )
            .ok_or_else(|| auth_error(AuthErrorCode::UpstreamFailure))?;
        let attempt = Arc::new(Attempt {
            tenant: registry.context.tenant,
            directory: registry.context.directory,
            principal: authorization.principal,
            method,
            authority,
            select,
            started,
            flows,
            retain_until,
            connection: Mutex::default(),
        });
        {
            let mut attempts = ATTEMPTS.lock().map_err(|_| unavailable())?;
            attempts.insert(flow_id.0.clone(), attempt);
        }
        let id = flow_id.0.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(remaining_ms)).await;
            let attempt = ATTEMPTS.lock().ok().and_then(|attempts| attempts.get(&id).cloned());
            if let Some(attempt) = attempt {
                let _ =
                    tokio::task::spawn_blocking(move || attempt.flows.reap_expired(Instant::now()))
                        .await;
            }
            tokio::time::sleep_until(retain_until.into()).await;
            if let Ok(mut attempts) = ATTEMPTS.lock() {
                attempts.remove(&id);
            }
        });
        Ok(ProviderConnectResult::Pending {
            flow: ProviderConnectionFlow::Pending {
                flow_id: flow_id.0,
                expires_at_ms,
                retry_after_seconds,
            },
            challenge: Some(ProviderConnectionChallenge { verification_url, user_code }),
        })
    })
}

pub(super) fn public_flow(
    registry: Registry,
    id: String,
    operation: FlowOperation,
) -> HostFuture<Result<ProviderConnectionFlow, ApiError>> {
    Box::pin(flow(registry, METHOD_ID, id, operation))
}

pub(super) fn enterprise_flow(
    registry: Registry,
    id: String,
    operation: FlowOperation,
) -> HostFuture<Result<ProviderConnectionFlow, ApiError>> {
    Box::pin(flow(registry, ENTERPRISE_METHOD_ID, id, operation))
}

async fn flow(
    registry: Registry,
    method: &str,
    id: String,
    operation: FlowOperation,
) -> Result<ProviderConnectionFlow, ApiError> {
    let authorization = authorize_start(&registry)?;
    let attempt = ATTEMPTS
        .lock()
        .map_err(|_| unavailable())?
        .get(&id)
        .filter(|attempt| {
            attempt.tenant == registry.context.tenant
                && attempt.directory == registry.context.directory
                && attempt.principal == authorization.principal
                && attempt.method == method
                && Instant::now() < attempt.retain_until
        })
        .cloned()
        .ok_or_else(|| ApiError::not_found("Copilot connection flow not found"))?;
    check_allowed_authority(&authorization, method, &attempt.authority)?;
    let scope = scope(&attempt.tenant, &attempt.principal);
    let id = AuthFlowId(id);
    let snapshot = attempt.flows.snapshot(scope, &id, Instant::now).map_err(auth_error)?;
    let snapshot = match (operation, snapshot) {
        (FlowOperation::Cancel, AuthFlow::Pending { .. }) => {
            attempt.flows.cancel(scope, &id, Instant::now).map_err(auth_error)?;
            return Ok(ProviderConnectionFlow::Cancelled);
        }
        (FlowOperation::Status, AuthFlow::Pending { .. }) => {
            let accounts = open_accounts(&registry, &authorization)?;
            let adapter = adapter().await?;
            accounts
                .poll_copilot(&adapter, &attempt.flows, scope, &attempt.started)
                .await
                .map_err(auth_error)?
        }
        (_, snapshot) => snapshot,
    };
    Ok(match snapshot {
        AuthFlow::Pending { flow_id, expires_at, retry_after_seconds } => {
            ProviderConnectionFlow::Pending {
                flow_id: flow_id.0,
                expires_at_ms: expires_at.0 as u64,
                retry_after_seconds,
            }
        }
        AuthFlow::Approved { account, .. } => {
            let connection = on_storage_thread(move || {
                let mut saved = attempt.connection.lock().map_err(|_| unavailable())?;
                if let Some(connection) = &*saved {
                    return Ok(connection.clone());
                }
                let connection = registry.store.save_managed_connection(
                    &registry.owner(),
                    PROVIDER,
                    attempt.method,
                    attempt.principal.clone(),
                    account.account_id,
                    attempt.select,
                )?;
                *saved = Some(connection.clone());
                Ok(connection)
            })
            .await?;
            ProviderConnectionFlow::Connected { connection }
        }
        AuthFlow::Expired { .. } => ProviderConnectionFlow::Expired,
        AuthFlow::Cancelled { .. } => ProviderConnectionFlow::Cancelled,
        AuthFlow::Failed { error, .. } if error.code == AuthErrorCode::AuthorizationDenied => {
            ProviderConnectionFlow::Denied
        }
        AuthFlow::Failed { error, .. } => return Err(auth_error(error.code)),
    })
}

fn scope<'a>(tenant: &'a TenantScope, principal: &'a str) -> AuthAccountScope<'a> {
    AuthAccountScope { tenant, principal, host: LOCAL_HOST_ID, service: SERVICE }
}

fn open_accounts(
    registry: &Registry,
    authorization: &Authorization,
) -> Result<AuthAccountStore, ApiError> {
    let root = authorization.host.credential_root.as_deref().ok_or_else(unavailable)?;
    AuthAccountStore::new(registry.database.clone(), root).map_err(|_| unavailable())
}

fn auth_error(error: AuthErrorCode) -> ApiError {
    let (status, message) = match error {
        AuthErrorCode::InvalidInput => (StatusCode::BAD_REQUEST, "Invalid Copilot login instance"),
        AuthErrorCode::NotFound => (StatusCode::NOT_FOUND, "Copilot account or flow not found"),
        AuthErrorCode::Conflict | AuthErrorCode::ReauthRequired => {
            (StatusCode::CONFLICT, "Copilot account requires authorization")
        }
        AuthErrorCode::AuthorizationDenied | AuthErrorCode::Forbidden => {
            (StatusCode::FORBIDDEN, "Copilot account access denied")
        }
        AuthErrorCode::Unsupported => {
            (StatusCode::NOT_IMPLEMENTED, "Copilot is unavailable on this host")
        }
        AuthErrorCode::UpstreamFailure => {
            (StatusCode::BAD_GATEWAY, "Copilot returned an invalid response")
        }
        _ => (StatusCode::SERVICE_UNAVAILABLE, "Copilot authorization is unavailable"),
    };
    ApiError { status, message: message.into() }
}

pub(in crate::provider) fn is_method(method: &str) -> bool {
    matches!(method, METHOD_ID | ENTERPRISE_METHOD_ID)
}

fn check_allowed_authority(
    authorization: &Authorization,
    method: &str,
    authority: &str,
) -> Result<(), ApiError> {
    let allowed = match method {
        METHOD_ID => authority == PUBLIC_AUTHORITY,
        ENTERPRISE_METHOD_ID => {
            authority != PUBLIC_AUTHORITY
                && authorization
                    .host
                    .github_enterprise_authorities
                    .iter()
                    .any(|host| host == authority)
        }
        _ => false,
    };
    if allowed { Ok(()) } else { Err(managed_access_error(StatusCode::FORBIDDEN)) }
}

pub(super) fn check_authority(
    registry: &Registry,
    authorization: &Authorization,
    method: &str,
    account_id: &str,
) -> Result<(), ApiError> {
    let accounts = open_accounts(registry, authorization)?;
    let metadata = accounts
        .read_metadata(&scope(&registry.context.tenant, &authorization.principal), account_id)
        .map_err(auth_error)?;
    let authority = metadata.github_domain.as_deref().ok_or_else(unavailable)?;
    check_allowed_authority(authorization, method, authority)
}

pub(in crate::provider) struct Account {
    accounts: AuthAccountStore,
    tenant: TenantScope,
    principal: String,
    id: String,
    generation: [u8; 32],
    pub(in crate::provider) revision: String,
}

pub(super) fn selected_account(
    registry: &Registry,
    selection: &gateway_provider::SelectedConnection,
) -> Result<Account, ApiError> {
    if selection.summary.provider_id != PROVIDER || !is_method(&selection.summary.method_id) {
        return Err(unsupported());
    }
    let ConnectionCredential::Managed { principal, account_id } = &selection.credential else {
        return Err(unsupported());
    };
    let authorization = registry.authorize_managed(SERVICE)?;
    if authorization.principal != *principal {
        return Err(managed_access_error(StatusCode::FORBIDDEN));
    }
    let accounts = open_accounts(registry, &authorization)?;
    let (metadata, generation) = accounts
        .copilot_diagnostic_generation(&scope(&registry.context.tenant, principal), account_id)
        .map_err(auth_error)?;
    let authority = metadata.github_domain.as_deref().ok_or_else(unavailable)?;
    check_allowed_authority(&authorization, &selection.summary.method_id, authority)?;

    static SALT: LazyLock<uuid::Uuid> = LazyLock::new(uuid::Uuid::new_v4);
    let mut revision = Sha256::new();
    revision.update(SALT.as_bytes());
    revision.update(selection.revision.as_bytes());
    revision.update(generation);
    Ok(Account {
        accounts,
        tenant: registry.context.tenant.clone(),
        principal: principal.clone(),
        id: account_id.clone(),
        generation,
        revision: hex::encode(revision.finalize()),
    })
}

impl Account {
    async fn session(&self) -> Result<CopilotSession, ApiError> {
        let adapter = adapter().await?;
        let session = self
            .accounts
            .copilot_session(&adapter, scope(&self.tenant, &self.principal), &self.id)
            .await
            .map_err(auth_error)?;
        if !session.matches_credential_generation(&self.generation) {
            return Err(ApiError::conflict("Copilot credential changed"));
        }
        Ok(session)
    }

    pub(super) async fn relay_credential(
        &self,
    ) -> Result<model_transport::credential::BoundCredential, StatusCode> {
        let session = self.session().await.map_err(|error| error.status)?;
        let headers = headers(&session)?;
        model_transport::credential::BoundCredential::copilot(session.endpoint, headers)
    }

    pub(in crate::provider) async fn models(
        &self,
    ) -> Result<super::super::model_catalog::AuthorizedModels, ApiError> {
        let session = self.session().await?;
        let headers = headers(&session).map_err(managed_access_error)?;
        let url = session.endpoint.join("/models").map_err(|_| unavailable())?;
        let adapter = adapter().await?;
        let response = adapter
            .client
            .get(url)
            .headers(headers)
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(|_| auth_error(AuthErrorCode::UpstreamFailure))?;
        match response.status() {
            StatusCode::UNAUTHORIZED => return Err(auth_error(AuthErrorCode::ReauthRequired)),
            StatusCode::FORBIDDEN => return Err(auth_error(AuthErrorCode::AuthorizationDenied)),
            status if status.is_success() => {}
            _ => return Err(auth_error(AuthErrorCode::UpstreamFailure)),
        }
        let response: Models = read_models(response).await?;
        Ok(project_models(&session.endpoint, response))
    }
}

fn headers(session: &CopilotSession) -> Result<HeaderMap, StatusCode> {
    let token = session
        .authorization
        .to_str()
        .ok()
        .and_then(|value| value.strip_prefix("Bearer "))
        .ok_or(StatusCode::UNAUTHORIZED)?;
    if token.is_empty() || token.len() > 16384 || !token.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let mut authorization = session.authorization.clone();
    authorization.set_sensitive(true);
    let mut headers = HeaderMap::new();
    headers.insert(header::AUTHORIZATION, authorization);
    for (name, value) in [
        ("editor-version", "vscode/1.110.1"),
        ("editor-plugin-version", "copilot-chat/0.38.2"),
        ("copilot-integration-id", "vscode-chat"),
        ("user-agent", "GitHubCopilotChat/0.38.2"),
        ("x-github-api-version", "2025-10-01"),
        ("openai-intent", "conversation-agent"),
        ("x-initiator", "user"),
        ("x-interaction-type", "conversation-agent"),
        ("x-vscode-user-agent-library-version", "electron-fetch"),
    ] {
        headers.insert(header::HeaderName::from_static(name), HeaderValue::from_static(value));
    }
    let request_id = HeaderValue::from_str(&uuid::Uuid::new_v4().to_string())
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    headers.insert("x-request-id", request_id.clone());
    headers.insert("x-agent-task-id", request_id);
    Ok(headers)
}

async fn read_models(mut response: reqwest::Response) -> Result<Models, ApiError> {
    const MAX_BYTES: usize = 4 * 1024 * 1024;
    let invalid = || auth_error(AuthErrorCode::UpstreamFailure);
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| invalid())? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Err(invalid());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| invalid())
}

#[derive(Deserialize)]
struct Models {
    data: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct RemoteModel {
    id: String,
    #[serde(default)]
    model_picker_enabled: Option<bool>,
    #[serde(default)]
    policy: Option<Policy>,
    #[serde(default)]
    supported_endpoints: Vec<String>,
    #[serde(default)]
    capabilities: Capabilities,
}

#[derive(Deserialize)]
struct Policy {
    state: Option<String>,
}

#[derive(Default, Deserialize)]
struct Capabilities {
    #[serde(default)]
    supports: Supports,
    #[serde(default)]
    limits: Limits,
}

#[derive(Default, Deserialize)]
struct Limits {
    max_context_window_tokens: Option<u64>,
    max_prompt_tokens: Option<u64>,
    max_output_tokens: Option<u64>,
}

#[derive(Default, Deserialize)]
struct Supports {
    streaming: Option<bool>,
    tool_calls: Option<bool>,
    vision: Option<bool>,
    reasoning_effort: Option<Vec<String>>,
    adaptive_thinking: Option<bool>,
}

fn project_models(
    base: &reqwest::Url,
    models: Models,
) -> super::super::model_catalog::AuthorizedModels {
    use super::super::model_catalog::{AuthorizedModels, ConnectionModel};
    use model_types::{ApiInfo, ReasoningOption};

    let checked_at = chrono::Utc::now().date_naive().to_string();
    let mut overrides = BTreeMap::new();
    let mut duplicates = std::collections::BTreeSet::new();
    for row in models.data {
        let Ok(model) = serde_json::from_value::<RemoteModel>(row) else {
            continue;
        };
        if model.id.is_empty()
            || model.id.len() > 256
            || model.id.trim() != model.id
            || model.id.chars().any(char::is_control)
            || model.model_picker_enabled == Some(false)
            || model
                .policy
                .as_ref()
                .and_then(|policy| policy.state.as_deref())
                .is_some_and(|state| state != "enabled")
        {
            continue;
        }
        let Capabilities { supports, limits } = model.capabilities;
        let protocols: Vec<_> = [
            (ModelProtocol::Messages, "/v1/messages", "anthropic"),
            (ModelProtocol::Responses, "/responses", "openai-responses"),
            (ModelProtocol::Chat, "/chat/completions", "openai-compatible"),
        ]
        .into_iter()
        .filter(|(_, path, _)| model.supported_endpoints.iter().any(|value| value == path))
        .collect();
        let endpoint = protocols.first().filter(|_| supports.streaming != Some(false)).map(
            |(_, _, adapter)| ApiInfo {
                id: model.id.clone(),
                url: base.to_string(),
                adapter: (*adapter).to_owned(),
                protocols: Some(
                    protocols
                        .iter()
                        .filter_map(|(protocol, path, _)| {
                            let url = base.join(path).ok()?;
                            Some(ProtocolEndpoint {
                                protocol: *protocol,
                                url: url.to_string(),
                                deployment: base.to_string(),
                                authentication: ProtocolAuthentication::OAuthBearer {},
                                models: ProtocolModelScope::Models { ids: vec![model.id.clone()] },
                                evidence: vec![ProtocolEvidence {
                                    kind: ProtocolEvidenceKind::Live,
                                    source: "GitHub Copilot".into(),
                                    reference: "/models supported_endpoints".into(),
                                    checked_at: checked_at.clone(),
                                }],
                            })
                        })
                        .collect(),
                ),
            },
        );
        let efforts = supports
            .reasoning_effort
            .filter(|values| !values.is_empty())
            .map(|mut values| {
                values.retain(|value| {
                    matches!(
                        value.as_str(),
                        "none" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max"
                    )
                });
                values
            });
        let max_prompt = limits.max_prompt_tokens.filter(|n| *n > 0);
        let max_output = limits.max_output_tokens.filter(|n| *n > 0);
        let entry = ConnectionModel {
            endpoint,
            tools: supports.tool_calls == Some(true),
            vision: supports.vision == Some(true),
            reasoning: supports.adaptive_thinking == Some(true)
                || efforts.as_ref().is_some_and(|values| !values.is_empty()),
            reasoning_options: efforts.map(|values| vec![ReasoningOption::Effort { values }]),
            context_limit: limits
                .max_context_window_tokens
                .filter(|n| *n > 0)
                .or_else(|| max_prompt?.checked_add(max_output?)),
            input_limit: max_prompt,
            output_limit: max_output,
        };
        if overrides.insert(model.id.clone(), entry).is_some() {
            duplicates.insert(model.id);
        }
    }
    overrides.retain(|id, _| !duplicates.contains(id));
    AuthorizedModels { model_ids: overrides.keys().cloned().collect(), endpoint: None, overrides }
}
