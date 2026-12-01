//! Bind the gateway's legacy Codex browser authorization to an ordinary model connection.

use super::{
    ApiError, AuthAccountScope, AuthAccountStore, AuthErrorCode, AuthService, Authorization,
    FlowOperation, HostFuture, LOCAL_HOST_ID, Registry, StatusCode, access, invalid_input,
    managed_access_error, managed_account_error, on_storage_thread, unavailable, unsupported,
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
use vw_agent_apps::auth::{codex_browser::CodexBrowserStart, flow::AuthFlows};
use vw_api_app_auth::{AuthFlow, AuthFlowId, AuthLoginMethod, AuthStartRequest, AuthStartResponse};
use vw_api_transport::TenantScope;

pub(super) const METHOD_ID: &str = "chatgpt-browser";
const PROVIDER_ID: &str = "openai";
const SERVICE: AuthService = AuthService::CodexOauth;
// Retain terminal results beyond the callback lifetime for status retries.
const RETENTION: Duration = Duration::from_secs(1200);

pub(in crate::provider) fn is_method(method_id: &str) -> bool {
    cfg!(unix) && method_id == METHOD_ID
}

static ATTEMPTS: LazyLock<Mutex<HashMap<String, Arc<Attempt>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[cfg(any(test, feature = "model-connection-test-support"))]
pub(super) static TEST_OAUTH: std::sync::OnceLock<(std::net::SocketAddr, Duration)> =
    std::sync::OnceLock::new();

struct Attempt {
    tenant: TenantScope,
    directory: String,
    principal: String,
    credential_root: PathBuf,
    retire_at: Instant,
    flows: AuthFlows,
    connection_id: Mutex<Option<String>>,
    select: bool,
}

pub(super) fn available(registry: &Registry) -> Vec<String> {
    if authorize_start(registry).is_ok() { vec![PROVIDER_ID.into()] } else { Vec::new() }
}

fn authorize_start(registry: &Registry) -> Result<Authorization, ApiError> {
    if !registry.context.browser_on_gateway_host {
        return Err(callback_unreachable());
    }
    if !cfg!(unix) {
        return Err(ApiError::not_implemented(
            "Codex browser login is unavailable on this gateway host. Choose another connection method.",
        ));
    }
    authorize(registry)
}

fn authorize(registry: &Registry) -> Result<Authorization, ApiError> {
    let authorization = registry.authorize_managed(SERVICE)?;
    let policy = std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(std::path::PathBuf::from);
    let browser = access::authorize_auth_flow_start(
        policy.as_deref(),
        &registry.context.headers,
        &registry.context.tenant,
        LOCAL_HOST_ID,
        SERVICE,
    )
    .map_err(managed_access_error)?;
    if browser.host.id != authorization.host.id
        || browser.host.credential_root != authorization.host.credential_root
        || registry.managed_principal(browser.principal) != authorization.principal
    {
        return Err(managed_access_error(StatusCode::FORBIDDEN));
    }
    if !browser.auth_browser_local {
        return Err(callback_unreachable());
    }
    Ok(authorization)
}

pub(super) fn connect(
    registry: Registry,
    request: ProviderConnectRequest,
    select: bool,
) -> HostFuture<Result<ProviderConnectResult, ApiError>> {
    Box::pin(on_storage_thread(move || {
        if request.provider_id != PROVIDER_ID {
            return Err(unsupported());
        }
        match request.input {
            serde_json::Value::Null => {}
            serde_json::Value::Object(fields) if fields.is_empty() => {}
            _ => return Err(invalid_input()),
        }

        let authorization = authorize_start(&registry)?;
        let root = authorization.host.credential_root.clone().ok_or_else(unavailable)?;
        let accounts =
            AuthAccountStore::new(registry.database.clone(), &root).map_err(|_| unavailable())?;
        let flows = AuthFlows::default();
        let scope = AuthAccountScope {
            tenant: &registry.context.tenant,
            principal: &authorization.principal,
            host: LOCAL_HOST_ID,
            service: SERVICE,
        };
        let input = AuthStartRequest {
            method: AuthLoginMethod::Browser,
            github_domain: None,
            region: None,
            target_account_id: None,
        };
        #[cfg(any(test, feature = "model-connection-test-support"))]
        let started = if let Some(&(oauth, lifetime)) = TEST_OAUTH.get() {
            CodexBrowserStart::with_loopback_oauth(&flows, scope, input, oauth, lifetime)
        } else {
            CodexBrowserStart::start(&flows, scope, input, true)
        };
        #[cfg(not(any(test, feature = "model-connection-test-support")))]
        let started = CodexBrowserStart::start(&flows, scope, input, true);
        let started = started.map_err(auth_error)?;
        let AuthStartResponse::Pending {
            flow_id,
            expires_at,
            retry_after_seconds,
            verification_url,
            ..
        } = started.response.clone();
        let mut attempts = ATTEMPTS.lock().map_err(|_| unavailable())?;
        let now = Instant::now();
        let attempt = Arc::new(Attempt {
            tenant: registry.context.tenant.clone(),
            directory: registry.context.directory.clone(),
            principal: authorization.principal.clone(),
            credential_root: root,
            retire_at: now + RETENTION,
            flows,
            connection_id: Mutex::new(None),
            select,
        });
        attempts.insert(flow_id.0.clone(), Arc::clone(&attempt));
        tokio::spawn(drive(attempt, flow_id.clone(), registry, accounts, started));
        Ok(ProviderConnectResult::Pending {
            flow: pending(flow_id, expires_at.0, retry_after_seconds),
            challenge: Some(ProviderConnectionChallenge { verification_url, user_code: None }),
        })
    }))
}

impl Attempt {
    fn matches(&self, registry: &Registry, authorization: &Authorization) -> bool {
        self.tenant == registry.context.tenant
            && self.directory == registry.context.directory
            && self.principal == authorization.principal
            && authorization.host.credential_root.as_deref() == Some(self.credential_root.as_path())
            && Instant::now() < self.retire_at
    }

    fn scope(&self) -> AuthAccountScope<'_> {
        AuthAccountScope {
            tenant: &self.tenant,
            principal: &self.principal,
            host: LOCAL_HOST_ID,
            service: SERVICE,
        }
    }

    fn bind(
        &self,
        registry: &Registry,
        authorization: Authorization,
        account_id: String,
    ) -> Result<ProviderConnectionSummary, ApiError> {
        let mut bound = self.connection_id.lock().map_err(|_| unavailable())?;
        if let Some(connection_id) = bound.as_ref() {
            let (summary, credential) =
                registry.resolve_connection(&registry.owner(), connection_id)?;
            registry.authorize_connection(&summary, &credential, true)?;
            return Ok(summary);
        }
        registry.check_managed_account(&authorization, SERVICE, &account_id)?;
        let connection = registry.store.save_managed_connection(
            &registry.owner(),
            PROVIDER_ID,
            METHOD_ID,
            authorization.principal,
            account_id,
            self.select,
        )?;
        *bound = Some(connection.connection_id.clone());
        Ok(connection)
    }
}

async fn drive(
    attempt: Arc<Attempt>,
    id: AuthFlowId,
    registry: Registry,
    accounts: AuthAccountStore,
    started: CodexBrowserStart,
) {
    let scope = attempt.scope();
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        match accounts.poll_codex_browser(&attempt.flows, scope, &started).await {
            Ok(AuthFlow::Pending { .. }) => {}
            Ok(AuthFlow::Approved { account, .. }) => {
                let attempt = Arc::clone(&attempt);
                // Status can retry a transient model connection storage failure.
                let _ = on_storage_thread(move || {
                    let authorization = authorize(&registry)?;
                    if !attempt.matches(&registry, &authorization) {
                        return Err(ApiError::not_found("model connection flow not found"));
                    }
                    attempt.bind(&registry, authorization, account.account_id)
                })
                .await;
                break;
            }
            Ok(_) => break,
            Err(error) => {
                let _ =
                    attempt.flows.complete(scope, &id, Instant::now, Err(error), |_, _, _| Ok(()));
                break;
            }
        }
    }
    drop(started);
    tokio::time::sleep_until(attempt.retire_at.into()).await;
    if let Ok(mut attempts) = ATTEMPTS.lock() {
        attempts.remove(&id.0);
    }
}

pub(super) fn flow(
    registry: Registry,
    flow_id: String,
    operation: FlowOperation,
) -> HostFuture<Result<ProviderConnectionFlow, ApiError>> {
    Box::pin(on_storage_thread(move || {
        let id = AuthFlowId(flow_id);
        let authorization = authorize(&registry)?;
        let attempt = ATTEMPTS
            .lock()
            .map_err(|_| unavailable())?
            .get(&id.0)
            .filter(|attempt| attempt.matches(&registry, &authorization))
            .cloned()
            .ok_or_else(|| ApiError::not_found("model connection flow not found"))?;
        let scope = attempt.scope();
        if matches!(operation, FlowOperation::Cancel) {
            // Completion can win the race with cancellation. Return the terminal state in that case.
            match attempt.flows.cancel(scope, &id, Instant::now) {
                Ok(()) | Err(AuthErrorCode::Conflict) => {}
                Err(error) => return Err(auth_error(error)),
            }
        }
        let snapshot = attempt.flows.snapshot(scope, &id, Instant::now).map_err(auth_error)?;
        match snapshot {
            AuthFlow::Pending { flow_id, expires_at, retry_after_seconds } => {
                Ok(pending(flow_id, expires_at.0, retry_after_seconds))
            }
            AuthFlow::Approved { account, .. } => {
                let connection = attempt.bind(&registry, authorization, account.account_id)?;
                Ok(ProviderConnectionFlow::Connected { connection })
            }
            AuthFlow::Failed { error, .. } if error.code == AuthErrorCode::AuthorizationDenied => {
                Ok(ProviderConnectionFlow::Denied)
            }
            AuthFlow::Failed { error, .. } => Err(auth_error(error.code)),
            AuthFlow::Expired { .. } => Ok(ProviderConnectionFlow::Expired),
            AuthFlow::Cancelled { .. } => Ok(ProviderConnectionFlow::Cancelled),
        }
    }))
}

fn pending(
    flow_id: AuthFlowId,
    expires_at: i64,
    retry_after_seconds: u64,
) -> ProviderConnectionFlow {
    ProviderConnectionFlow::Pending {
        flow_id: flow_id.0,
        expires_at_ms: expires_at as u64,
        retry_after_seconds,
    }
}

fn callback_unreachable() -> ApiError {
    ApiError::conflict(concat!(
        "Codex browser login requires direct access from the local gateway host. ",
        "Sign in on that host or choose another connection method.",
    ))
}

fn auth_error(error: AuthErrorCode) -> ApiError {
    match error {
        AuthErrorCode::CallbackUnreachable => callback_unreachable(),
        AuthErrorCode::Conflict => ApiError::conflict(
            "The Codex callback is already in use. Close the other login or choose another method.",
        ),
        AuthErrorCode::CodexOauthDuplicateAccount | AuthErrorCode::IdentityMismatch => {
            ApiError::conflict("Codex account identity changed or is already linked")
        }
        AuthErrorCode::UpstreamFailure => ApiError {
            status: StatusCode::BAD_GATEWAY,
            message: "Codex authorization is temporarily unavailable".into(),
        },
        _ => managed_account_error(error),
    }
}
