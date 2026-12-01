//! Codex device authorization for the ordinary model connection page.
use super::{
    ApiError, AuthAccountScope, AuthAccountStore, AuthErrorCode, AuthService, Authorization,
    CODEX_DEVICE_METHOD_ID, FlowOperation, HostFuture, LOCAL_HOST_ID, Registry, StatusCode, access,
    invalid_input, managed_access_error, managed_account_error, on_storage_thread, unavailable,
    unsupported,
};
use model_types::{
    ProviderConnectRequest, ProviderConnectResult, ProviderConnectionChallenge,
    ProviderConnectionFlow, ProviderConnectionSummary,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::OnceCell;
use vw_agent_apps::auth::{
    codex_device::{CodexDeviceAuth, CodexDeviceStart},
    flow::AuthFlows,
};
use vw_api_app_auth::{AuthFlow, AuthFlowId, AuthLoginMethod, AuthStartRequest, AuthStartResponse};
use vw_api_transport::TenantScope;

const PROVIDER: &str = "openai";
const SERVICE: AuthService = AuthService::CodexOauth;
const TERMINAL_RETENTION: Duration = Duration::from_secs(300);
static ATTEMPTS: LazyLock<Mutex<HashMap<String, Arc<Attempt>>>> = LazyLock::new(Mutex::default);

struct Attempt {
    tenant: TenantScope,
    host: String,
    directory: String,
    principal: String,
    root: PathBuf,
    select: bool,
    accounts: AuthAccountStore,
    adapter: CodexDeviceAuth,
    started: CodexDeviceStart,
    flows: AuthFlows,
    connection: OnceCell<ProviderConnectionSummary>,
}

impl Attempt {
    fn matches(&self, registry: &Registry, authorization: &Authorization) -> bool {
        let owner = registry.owner();
        &self.tenant == owner.tenant
            && self.host == owner.host
            && self.directory == owner.directory
            && self.principal == authorization.principal
            && authorization.host.credential_root.as_deref() == Some(self.root.as_path())
    }

    fn scope(&self) -> AuthAccountScope<'_> {
        AuthAccountScope {
            tenant: &self.tenant,
            host: &self.host,
            principal: &self.principal,
            service: SERVICE,
        }
    }
}

pub(super) fn available(registry: &Registry) -> Vec<String> {
    authorize(registry).ok().into_iter().map(|_| PROVIDER.into()).collect()
}

fn authorize(registry: &Registry) -> Result<Authorization, ApiError> {
    let managed = registry.authorize_managed(SERVICE)?;
    let policy = std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(PathBuf::from);
    let starter = access::authorize_auth_flow_start(
        policy.as_deref(),
        &registry.context.headers,
        &registry.context.tenant,
        LOCAL_HOST_ID,
        SERVICE,
    )
    .map_err(managed_access_error)?;
    if starter.host.id != managed.host.id
        || managed.host.credential_root.is_none()
        || starter.host.credential_root != managed.host.credential_root
        || registry.managed_principal(starter.principal) != managed.principal
    {
        return Err(managed_access_error(StatusCode::FORBIDDEN));
    }
    Ok(managed)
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
        if !request.input.is_null()
            && !request.input.as_object().is_some_and(|input| input.is_empty())
        {
            return Err(invalid_input());
        }
        let (registry, authorization, root, accounts) = on_storage_thread(move || {
            let authorization = authorize(&registry)?;
            let root = authorization.host.credential_root.clone().ok_or_else(unavailable)?;
            let accounts = AuthAccountStore::new(registry.database.clone(), &root)
                .map_err(|_| unavailable())?;
            Ok((registry, authorization, root, accounts))
        })
        .await?;

        #[cfg(any(test, feature = "model-connection-test-support"))]
        let adapter = match std::env::var(super::codex_device_tests::OAUTH_FIXTURE) {
            Ok(address) => {
                CodexDeviceAuth::with_loopback_oauth(address.parse().map_err(|_| invalid_input())?)
            }
            Err(_) => CodexDeviceAuth::new(),
        };
        #[cfg(not(any(test, feature = "model-connection-test-support")))]
        let adapter = CodexDeviceAuth::new();
        let adapter = adapter.map_err(flow_error)?;
        let flows = AuthFlows::default();
        let tenant = registry.context.tenant;
        let host = authorization.host.id;
        let principal = authorization.principal;
        let scope = AuthAccountScope {
            tenant: &tenant,
            host: &host,
            principal: &principal,
            service: SERVICE,
        };
        let input = AuthStartRequest {
            method: AuthLoginMethod::DeviceCode,
            target_account_id: None,
            github_domain: None,
            region: None,
        };
        let mut started = adapter.start(&flows, scope, input).await.map_err(flow_error)?;
        let deadline = started.deadline();
        let AuthStartResponse::Pending {
            flow_id,
            expires_at,
            retry_after_seconds,
            verification_url,
            user_code,
            ..
        } = &mut started.response;
        let id = flow_id.0.clone();
        let flow = pending(id.clone(), expires_at.0, *retry_after_seconds)?;
        let challenge = ProviderConnectionChallenge {
            verification_url: std::mem::take(verification_url),
            user_code: user_code.take(),
        };
        let attempt = Arc::new(Attempt {
            tenant,
            host,
            directory: registry.context.directory,
            principal,
            root,
            select,
            accounts,
            adapter,
            started,
            flows,
            connection: OnceCell::new(),
        });
        ATTEMPTS.lock().map_err(|_| unavailable())?.insert(id.clone(), attempt.clone());
        tokio::spawn(async move {
            tokio::time::sleep_until(deadline.into()).await;
            let _ = tokio::task::spawn_blocking(move || attempt.flows.reap_expired(Instant::now()))
                .await;
            tokio::time::sleep(TERMINAL_RETENTION).await;
            if let Ok(mut attempts) = ATTEMPTS.lock() {
                attempts.remove(&id);
            }
        });
        Ok(ProviderConnectResult::Pending { flow, challenge: Some(challenge) })
    })
}

pub(super) fn flow(
    registry: Registry,
    id: String,
    operation: FlowOperation,
) -> HostFuture<Result<ProviderConnectionFlow, ApiError>> {
    Box::pin(async move {
        let (registry, attempt) = on_storage_thread(move || {
            let authorization = authorize(&registry)?;
            let missing = || ApiError::not_found("model connection flow not found");
            let attempt = ATTEMPTS
                .lock()
                .map_err(|_| unavailable())?
                .get(&id)
                .filter(|attempt| attempt.matches(&registry, &authorization))
                .cloned()
                .ok_or_else(missing)?;
            Ok((registry, attempt))
        })
        .await?;
        // The vendor exchange can consume a one-shot grant. Complete the scoped
        // commit even if the HTTP client stops waiting for the response.
        tokio::spawn(resolve(registry, attempt, operation)).await.map_err(|_| unavailable())?
    })
}

async fn resolve(
    registry: Registry,
    attempt: Arc<Attempt>,
    operation: FlowOperation,
) -> Result<ProviderConnectionFlow, ApiError> {
    let scope = attempt.scope();
    let AuthStartResponse::Pending { flow_id, .. } = &attempt.started.response;
    let state = match operation {
        FlowOperation::Status => attempt
            .accounts
            .poll_codex_device(&attempt.adapter, &attempt.flows, scope, &attempt.started)
            .await
            .map_err(flow_error)?,
        FlowOperation::Cancel => cancel(attempt.clone(), flow_id.clone()).await?,
    };
    match state {
        AuthFlow::Pending { flow_id, expires_at, retry_after_seconds } => {
            pending(flow_id.0, expires_at.0, retry_after_seconds)
        }
        AuthFlow::Approved { account, .. } => {
            let current = attempt.clone();
            let connection = attempt
                .connection
                .get_or_try_init(|| {
                    on_storage_thread(move || {
                        // An account can be revoked between approval and the next status request.
                        let authorization = authorize(&registry)?;
                        if !current.matches(&registry, &authorization) {
                            return Err(ApiError::not_found("model connection flow not found"));
                        }
                        registry.check_managed_account(
                            &authorization,
                            SERVICE,
                            &account.account_id,
                        )?;
                        registry.store.save_managed_connection(
                            &registry.owner(),
                            PROVIDER,
                            CODEX_DEVICE_METHOD_ID,
                            current.principal.clone(),
                            account.account_id,
                            current.select,
                        )
                    })
                })
                .await?;
            Ok(ProviderConnectionFlow::Connected { connection: connection.clone() })
        }
        AuthFlow::Cancelled { .. } => Ok(ProviderConnectionFlow::Cancelled),
        AuthFlow::Expired { .. } => Ok(ProviderConnectionFlow::Expired),
        AuthFlow::Failed { error, .. } if error.code == AuthErrorCode::AuthorizationDenied => {
            Ok(ProviderConnectionFlow::Denied)
        }
        AuthFlow::Failed { error, .. } => Err(flow_error(error.code)),
    }
}

async fn cancel(attempt: Arc<Attempt>, id: AuthFlowId) -> Result<AuthFlow, ApiError> {
    on_storage_thread(move || {
        let scope = attempt.scope();
        match attempt.flows.cancel(scope, &id, Instant::now) {
            Ok(()) | Err(AuthErrorCode::Conflict) => {
                attempt.flows.snapshot(scope, &id, Instant::now).map_err(flow_error)
            }
            Err(error) => Err(flow_error(error)),
        }
    })
    .await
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

fn flow_error(code: AuthErrorCode) -> ApiError {
    match code {
        AuthErrorCode::UpstreamFailure => ApiError {
            status: StatusCode::BAD_GATEWAY,
            message: "Codex authorization provider unavailable".into(),
        },
        AuthErrorCode::Conflict => ApiError::conflict("Codex authorization state changed"),
        _ => managed_account_error(code),
    }
}
