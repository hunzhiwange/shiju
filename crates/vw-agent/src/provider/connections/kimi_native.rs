//! Scoped Kimi Code device login. The connection stores an Agent Apps account reference.

mod control;
mod runtime;

pub(crate) use control::routes;
pub(super) use control::{disconnect, select};

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use gateway_agent_apps::agent_apps_auth_start::{shared_runtime, start_kimi_for_model_connection};
use model_types::{ProviderConnectionChallenge, ProviderConnectionKind};
use vw_api_app_auth::{
    AuthFlow, AuthFlowId, AuthLoginMethod, AuthRegion, AuthStartRequest, AuthStartResponse,
};
use vw_api_transport::TenantScope;

use super::{
    ApiError, AuthAccountScope, AuthErrorCode, AuthService, Authorization, ConnectionCredential,
    DEFAULT_USER_ID, Deserialize, FlowOperation, HostFuture, Method, ProviderConnectRequest,
    ProviderConnectResult, ProviderConnectionFlow, ProviderConnectionSummary, Registry, StatusCode,
    invalid_input, managed_access_error, on_storage_thread, unavailable, unsupported,
};

pub(super) const PROVIDER: &str = "kimi-for-coding";
pub(super) const METHOD_ID: &str = "kimi-native-device";
const SERVICE: AuthService = AuthService::KimiOauth;

pub(super) const METHOD: Method = Method {
    id: METHOD_ID,
    kind: ProviderConnectionKind::DeviceCode,
    label: "Kimi Code device login",
    trusted_login_hosts: &[
        "kimi.com",
        "auth.kimi.com",
        "www.kimi.com",
        "code.kimi.com",
        "kimi.ai",
        "auth.kimi.ai",
        "www.kimi.ai",
        "code.kimi.ai",
    ],
    fields: &[("region", "Region (mainland-cn or global)", false)],
    capabilities: &[
        "native-account",
        "reauthorize",
        "isolated-runtime",
        "native-models",
        "native-quota",
        "acp-sessions",
    ],
    available,
    connect,
    flow: Some(flow),
};

static FLOWS: LazyLock<Mutex<HashMap<String, Arc<Attempt>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

struct Attempt {
    tenant: TenantScope,
    directory: String,
    principal: String,
    credential_root: std::path::PathBuf,
    retained_until: Instant,
    published: tokio::sync::OnceCell<ProviderConnectionSummary>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    region: Option<AuthRegion>,
    account_id: Option<String>,
    connection_id: Option<String>,
}

fn available(registry: &Registry) -> Vec<String> {
    authorize(registry).ok().into_iter().map(|_| PROVIDER.to_owned()).collect()
}

fn authorize(registry: &Registry) -> Result<Authorization, ApiError> {
    // Agent Apps device accounts use the original Gateway account owner.
    // Restrict this method to that owner until Agent Apps scopes it by user.
    if registry.context.tenant.user_id().as_ref() != DEFAULT_USER_ID {
        return Err(managed_access_error(StatusCode::FORBIDDEN));
    }
    let authorization = registry.authorize_managed(SERVICE)?;
    if authorization.native_login_owner(SERVICE) != Some(true) {
        return Err(managed_access_error(StatusCode::FORBIDDEN));
    }
    Ok(authorization)
}

fn connect(
    registry: Registry,
    request: ProviderConnectRequest,
    _select: bool,
) -> HostFuture<Result<ProviderConnectResult, ApiError>> {
    Box::pin(async move {
        if request.provider_id != PROVIDER {
            return Err(unsupported());
        }
        let input: Input = serde_json::from_value(request.input).map_err(|_| invalid_input())?;
        if let Some(id) = input.connection_id {
            if input.account_id.is_some() || input.region.is_some() {
                return Err(invalid_input());
            }
            return control::authorize_flow(registry, id).await;
        }

        let (registry, authorization) = on_storage_thread(move || {
            let authorization = authorize(&registry)?;
            Ok((registry, authorization))
        })
        .await?;
        let region = match (input.region, input.account_id) {
            (Some(region), None) => region,
            (None, Some(account_id)) => {
                let connection =
                    on_storage_thread(move || save(&registry, authorization, account_id)).await?;
                return Ok(ProviderConnectResult::Connected { connection });
            }
            _ => return Err(invalid_input()),
        };
        let root = authorization.host.credential_root.ok_or_else(unavailable)?;
        let AuthStartResponse::Pending {
            flow_id,
            expires_at,
            retry_after_seconds,
            verification_url,
            user_code,
            ..
        } = start_kimi_for_model_connection(
            registry.context.tenant.clone(),
            registry.context.headers,
            registry.database,
            AuthStartRequest {
                method: AuthLoginMethod::DeviceCode,
                github_domain: None,
                region: Some(region),
                target_account_id: None,
            },
        )
        .await
        .map_err(flow_error)?;
        let flow = pending(flow_id.0.clone(), expires_at.0, retry_after_seconds)?;
        let attempt = Arc::new(Attempt {
            tenant: registry.context.tenant,
            directory: registry.context.directory,
            principal: authorization.principal,
            credential_root: root,
            // The Agent Apps OAuth adapter bounds the challenge lifetime to 24 hours.
            retained_until: Instant::now() + Duration::from_secs(86_700),
            published: tokio::sync::OnceCell::new(),
        });
        let mut attempts = FLOWS.lock().map_err(|_| unavailable())?;
        attempts.retain(|_, current| current.retained_until > Instant::now());
        attempts.insert(flow_id.0, attempt);
        Ok(ProviderConnectResult::Pending {
            flow,
            challenge: Some(ProviderConnectionChallenge { verification_url, user_code }),
        })
    })
}

fn flow(
    registry: Registry,
    id: String,
    operation: FlowOperation,
) -> HostFuture<Result<ProviderConnectionFlow, ApiError>> {
    Box::pin(async move {
        if control::is_runtime_flow(&id) {
            return control::runtime_flow(registry, id, operation).await;
        }
        let (registry, authorization, attempt, state) = on_storage_thread(move || {
            let authorization = authorize(&registry)?;
            let attempt = FLOWS
                .lock()
                .map_err(|_| unavailable())?
                .get(&id)
                .filter(|attempt| {
                    attempt.tenant == registry.context.tenant
                        && attempt.directory == registry.context.directory
                        && attempt.principal == authorization.principal
                        && authorization.host.credential_root.as_ref()
                            == Some(&attempt.credential_root)
                        && attempt.retained_until > Instant::now()
                })
                .cloned()
                .ok_or_else(|| ApiError::not_found("Kimi device flow not found"))?;
            let scope = account_scope(&registry, &authorization);
            let runtime = shared_runtime();
            let id = AuthFlowId(id);
            if matches!(operation, FlowOperation::Cancel) {
                match runtime.flows.cancel(scope, &id, Instant::now) {
                    Ok(()) | Err(AuthErrorCode::Conflict) => {}
                    Err(error) => return Err(flow_error(error)),
                }
            }
            let state = runtime.flows.snapshot(scope, &id, Instant::now).map_err(flow_error)?;
            Ok((registry, authorization, attempt, state))
        })
        .await?;
        match state {
            AuthFlow::Pending { flow_id, expires_at, retry_after_seconds } => {
                pending(flow_id.0, expires_at.0, retry_after_seconds)
            }
            AuthFlow::Approved { account, .. } => {
                let registry = Arc::new(registry);
                let writer = registry.clone();
                let account_id = account.account_id;
                let id = account_id.clone();
                let published = attempt
                    .published
                    .get_or_try_init(|| on_storage_thread(move || save(&writer, authorization, id)))
                    .await?;
                let connection_id = published.connection_id.clone();
                let connection = on_storage_thread(move || {
                    let (mut summary, credential) =
                        registry.resolve_connection(&registry.owner(), &connection_id)?;
                    if !matches!(&credential, ConnectionCredential::Managed { account_id: id, .. } if id == &account_id) {
                        return Err(ApiError::not_found("Kimi native connection not found"));
                    }
                    check(&registry, &summary, &credential, true)?;
                    describe(&mut summary);
                    Ok(summary)
                }).await?;
                Ok(ProviderConnectionFlow::Connected { connection })
            }
            AuthFlow::Cancelled { .. } => Ok(ProviderConnectionFlow::Cancelled),
            AuthFlow::Expired { .. } => Ok(ProviderConnectionFlow::Expired),
            AuthFlow::Failed { error, .. } if error.code == AuthErrorCode::AuthorizationDenied => {
                Ok(ProviderConnectionFlow::Denied)
            }
            AuthFlow::Failed { error, .. } => Err(flow_error(error.code)),
        }
    })
}

fn pending(
    id: String,
    expires_at: i64,
    retry_after_seconds: u64,
) -> Result<ProviderConnectionFlow, ApiError> {
    Ok(ProviderConnectionFlow::Pending {
        flow_id: id,
        expires_at_ms: expires_at.try_into().map_err(|_| unavailable())?,
        retry_after_seconds,
    })
}

fn account_scope<'a>(
    registry: &'a Registry,
    authorization: &'a Authorization,
) -> AuthAccountScope<'a> {
    AuthAccountScope {
        tenant: &registry.context.tenant,
        host: &authorization.host.id,
        principal: &authorization.principal,
        service: SERVICE,
    }
}

fn save(
    registry: &Registry,
    authorization: Authorization,
    account_id: String,
) -> Result<ProviderConnectionSummary, ApiError> {
    registry.check_managed_account(&authorization, SERVICE, &account_id)?;
    let mut summary = registry.store.save_managed(
        &registry.owner(),
        PROVIDER,
        METHOD_ID,
        authorization.principal,
        account_id,
    )?;
    describe(&mut summary);
    Ok(summary)
}

pub(super) fn check(
    registry: &Registry,
    summary: &ProviderConnectionSummary,
    credential: &ConnectionCredential,
    require_ready: bool,
) -> Result<(), ApiError> {
    let ConnectionCredential::Managed { principal, account_id } = credential else {
        return Err(unsupported());
    };
    if summary.provider_id != PROVIDER {
        return Err(unsupported());
    }
    let authorization = authorize(registry)?;
    if authorization.principal != *principal {
        return Err(ApiError::not_found("Kimi native connection not found"));
    }
    if require_ready {
        registry.check_managed_account(&authorization, SERVICE, account_id)?;
    }
    Ok(())
}

pub(super) fn describe(summary: &mut ProviderConnectionSummary) {
    summary.inference_available = Some(false);
    summary.account_provider = Some("kimi".into());
}

fn flow_error(code: AuthErrorCode) -> ApiError {
    match code {
        AuthErrorCode::InvalidInput => invalid_input(),
        AuthErrorCode::Unauthenticated => managed_access_error(StatusCode::UNAUTHORIZED),
        AuthErrorCode::Forbidden => managed_access_error(StatusCode::FORBIDDEN),
        AuthErrorCode::Conflict
        | AuthErrorCode::ReauthRequired
        | AuthErrorCode::IdentityMismatch => {
            ApiError::conflict("Kimi device authorization needs renewal")
        }
        AuthErrorCode::NotFound => ApiError::not_found("Kimi device flow or account not found"),
        AuthErrorCode::Unsupported => unsupported(),
        AuthErrorCode::UpstreamFailure => ApiError {
            status: StatusCode::BAD_GATEWAY,
            message: "Kimi device authorization unavailable".into(),
        },
        _ => unavailable(),
    }
}
