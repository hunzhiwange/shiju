//! Local Sign in with ChatGPT registrations and account-scoped plan grants.

mod oauth;
use self::oauth::OAuth;
use super::*;
use app_auth_core::{
    browser_callback::LoopbackCallback,
    flow::{AuthFlowTiming, AuthFlows},
};
use axum::{
    extract::{ConnectInfo, Request},
    middleware::Next,
    response::Response,
};
use model_types::ProviderConnectionChallenge;
use std::{
    collections::{BTreeSet, HashMap},
    io::Write,
    net::SocketAddr,
    path::Path,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;
use vw_agent_apps::auth::{
    credential_file::{AccountCredential, ChatGptCredential},
    credential_lease::CredentialLease,
};
use vw_api_app_auth::{AuthAccount, AuthFlow, AuthFlowId, AuthLoginMethod, AuthStartRequest};
use vw_api_transport::{TenantScope, TimestampMs};

pub(crate) use gateway_provider::CHATGPT_METHOD_ID as METHOD_ID;
const PROVIDER: &str = "openai";
const SERVICE: AuthService = AuthService::ChatGpt;
const CALLBACK: &str = "/auth/callback";
const LIFETIME: Duration = Duration::from_secs(600);
const PLAN_SCOPE: &str = "chatgpt.tokens.use.direct";
pub(crate) const API_BASE: &str = "https://api.openai.com/v1";

tokio::task_local! {
    static LOCAL: Local;
}

#[derive(Clone, Default)]
pub struct Local {
    enabled: bool,
    #[cfg(any(test, feature = "model-connection-test-support"))]
    fixture: Option<Arc<Fixture>>,
}

#[cfg(any(test, feature = "model-connection-test-support"))]
pub(super) struct Fixture {
    pub(super) root: std::path::PathBuf,
    pub(super) database: GlobalDatabase,
    pub(super) issuer: String,
    pub(super) api: String,
    pub(super) inference: Option<SocketAddr>,
}

#[cfg(any(test, feature = "model-connection-test-support"))]
pub(super) fn fixture_scope(fixture: Fixture) -> Local {
    Local { enabled: true, fixture: Some(Arc::new(fixture)) }
}

pub(crate) fn local() -> Local {
    LOCAL.try_with(Clone::clone).unwrap_or_default()
}

#[cfg(test)]
pub(crate) fn local_enabled_for_test() -> bool {
    local().enabled
}

#[cfg(any(test, feature = "model-connection-test-support"))]
pub(crate) fn fixture_inference() -> Option<SocketAddr> {
    local().fixture.as_ref().and_then(|fixture| fixture.inference)
}

pub(crate) fn with_local_sync<T>(scope: Local, action: impl FnOnce() -> T) -> T {
    LOCAL.sync_scope(scope, action)
}

pub(in crate::provider) fn available_locally() -> bool {
    let scope = local();
    if !scope.enabled {
        return false;
    }
    // Exercise the Windows storage adapter with loopback OAuth fixtures until
    // native x64 and ARM64 authorization and isolation have been verified.
    #[cfg(all(windows, test))]
    if scope.fixture.is_some() {
        return true;
    }
    cfg!(unix)
}

pub(crate) async fn with_local<T>(local: Local, action: impl Future<Output = T>) -> T {
    LOCAL.scope(local, action).await
}

pub(crate) fn spawn_with_local<T: Send + 'static>(
    action: impl Future<Output = T> + Send + 'static,
) -> tokio::task::JoinHandle<T> {
    tokio::spawn(with_local(local(), action))
}

fn is_direct_loopback(request: &Request) -> bool {
    let host = request.uri().authority().cloned().or_else(|| {
        request
            .headers()
            .get(axum::http::header::HOST)
            .and_then(|value| value.to_str().ok()?.parse::<axum::http::uri::Authority>().ok())
    });
    request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .is_some_and(|peer| peer.0.ip().is_loopback())
        && host.is_some_and(|host| {
            let host = host.host().trim_matches(['[', ']']);
            host.eq_ignore_ascii_case("localhost")
                || host.parse::<std::net::IpAddr>().is_ok_and(|address| address.is_loopback())
        })
        && !request
            .headers()
            .keys()
            .any(|name| name.as_str() == "forwarded" || name.as_str().starts_with("x-forwarded-"))
}

pub(crate) async fn with_delegated_local(
    local: Local,
    request: Request,
    next: Next,
) -> Response {
    let scope = if is_direct_loopback(&request) { local } else { Local::default() };
    with_local(scope, next.run(request)).await
}

pub(crate) async fn local_gateway(request: Request, next: Next) -> Response {
    let direct = is_direct_loopback(&request);
    let scope = Local {
        enabled: direct,
        #[cfg(any(test, feature = "model-connection-test-support"))]
        fixture: request
            .extensions()
            .get::<Local>()
            .filter(|_| direct)
            .and_then(|scope| scope.fixture.clone()),
    };
    with_local(scope, next.run(request)).await
}

pub(super) const METHOD: Method = Method {
    id: METHOD_ID,
    label: "Continue with ChatGPT",
    kind: ProviderConnectionKind::Browser,
    trusted_login_hosts: &["auth.openai.com"],
    fields: &[],
    capabilities: &["reauthorize"],
    available: |_| {
        if available_locally() { vec![PROVIDER.into()] } else { Vec::new() }
    },
    connect: start,
    flow: Some(flow_status),
};

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Input {
    connection_id: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
struct Owner {
    tenant: TenantScope,
    principal: String,
    directory: String,
}

impl Owner {
    fn new(owner: &ConnectionOwner<'_>) -> Self {
        Self {
            principal: format!("gateway-user:{}", owner.tenant.user_id().as_ref()),
            tenant: owner.tenant.clone(),
            directory: owner.directory.into(),
        }
    }

    fn scope(&self) -> AuthAccountScope<'_> {
        AuthAccountScope {
            tenant: &self.tenant,
            principal: &self.principal,
            host: LOCAL_HOST_ID,
            service: SERVICE,
        }
    }
}

struct Attempt {
    flow: AuthFlows,
    owner: Owner,
    callback: LoopbackCallback,
    nonce: String,
    redirect: String,
    returning: Option<Returning>,
    select: bool,
    poll: tokio::sync::Mutex<()>,
}

struct Returning {
    client_id: String,
    subject: String,
    id_token: Option<String>,
    generation: String,
    request_consent: bool,
}

impl From<ChatGptCredential> for Returning {
    fn from(credential: ChatGptCredential) -> Self {
        let request_consent = !inference_allowed(&credential);
        Self {
            client_id: credential.client_id,
            subject: credential.subject,
            id_token: credential.id_token,
            generation: credential.generation,
            request_consent,
        }
    }
}

static ATTEMPTS: LazyLock<Mutex<HashMap<String, Arc<Attempt>>>> = LazyLock::new(Mutex::default);

fn attempts() -> Result<std::sync::MutexGuard<'static, HashMap<String, Arc<Attempt>>>, ApiError> {
    ATTEMPTS.lock().map_err(|_| unavailable())
}

fn start(
    registry: Registry,
    request: ProviderConnectRequest,
    select: bool,
) -> HostFuture<Result<ProviderConnectResult, ApiError>> {
    Box::pin(async move {
        let oauth = OAuth::new()?;
        on_storage_thread(move || begin(&registry, request, select, &oauth)).await
    })
}

fn begin(
    registry: &Registry,
    request: ProviderConnectRequest,
    select: bool,
    oauth: &OAuth,
) -> Result<ProviderConnectResult, ApiError> {
    if request.provider_id != PROVIDER || !available_locally() {
        return Err(unsupported());
    }
    let input: Input = if request.input.is_null() {
        Input::default()
    } else {
        serde_json::from_value(request.input).map_err(|_| invalid_input())?
    };
    let owner = Owner::new(&registry.owner());
    let target =
        input.connection_id.as_deref().map(|id| account_reference(registry, id)).transpose()?;
    let returning =
        target.as_deref().map(|id| read(registry, &owner, id).map(Returning::from)).transpose()?;
    let host_id = host_id(&private_root())?;
    let deadline = Instant::now() + LIFETIME;
    let (callback, challenge) =
        LoopbackCallback::bind(0, CALLBACK, "shiju-chatgpt-oauth", deadline).map_err(auth_error)?;
    let redirect = format!("http://127.0.0.1:{}{CALLBACK}", challenge.port);
    let nonce = Uuid::new_v4().simple().to_string();
    let verification_url =
        oauth.authorize(&host_id, &redirect, &nonce, &challenge, returning.as_ref());
    let flow = AuthFlows::default();
    let snapshot = flow
        .start_with_cleanup(
            owner.scope(),
            AuthStartRequest {
                method: AuthLoginMethod::Browser,
                github_domain: None,
                region: None,
                target_account_id: target,
            },
            AuthFlowTiming {
                deadline,
                retry_after_seconds: 1,
                expires_at: TimestampMs(now_ms() + LIFETIME.as_millis() as i64),
            },
            callback.cleanup(),
        )
        .map_err(auth_error)?;
    let AuthFlow::Pending { flow_id, expires_at, retry_after_seconds } = snapshot else {
        return Err(unavailable());
    };
    let mut pending = attempts()?;
    if pending.len() >= 64 {
        return Err(ApiError::conflict("too many ChatGPT sign-in attempts"));
    }
    pending.insert(
        flow_id.0.clone(),
        Arc::new(Attempt {
            flow,
            owner,
            callback,
            nonce,
            redirect,
            returning,
            select,
            poll: tokio::sync::Mutex::new(()),
        }),
    );
    drop(pending);
    let id = flow_id.0.clone();
    // Retain the terminal result briefly so status reads can observe expiration.
    tokio::spawn(async move {
        tokio::time::sleep(LIFETIME + Duration::from_secs(60)).await;
        let _ = on_storage_thread(move || {
            let attempt = attempts()?.remove(&id);
            drop(attempt);
            Ok(())
        })
        .await;
    });
    Ok(ProviderConnectResult::Pending {
        flow: ProviderConnectionFlow::Pending {
            flow_id: flow_id.0,
            expires_at_ms: expires_at.0 as u64,
            retry_after_seconds,
        },
        challenge: Some(ProviderConnectionChallenge { verification_url, user_code: None }),
    })
}

fn flow_status(
    registry: Registry,
    id: String,
    operation: FlowOperation,
) -> HostFuture<Result<ProviderConnectionFlow, ApiError>> {
    Box::pin(async move {
        let oauth = OAuth::new()?;
        tokio::spawn(with_local(
            local(),
            async move { poll(registry, id, operation, &oauth).await },
        ))
        .await
        .map_err(|_| unavailable())?
    })
}

async fn poll(
    registry: Registry,
    id: String,
    operation: FlowOperation,
    oauth: &OAuth,
) -> Result<ProviderConnectionFlow, ApiError> {
    let owner = Owner::new(&registry.owner());
    let attempt = attempts()?
        .get(&id)
        .filter(|attempt| available_locally() && attempt.owner == owner)
        .cloned()
        .ok_or_else(|| ApiError::not_found("ChatGPT sign-in attempt not found"))?;
    let id = AuthFlowId(id);
    if matches!(operation, FlowOperation::Cancel) {
        return on_storage_thread(move || {
            attempt.flow.cancel(attempt.owner.scope(), &id, Instant::now).map_err(auth_error)?;
            Ok(ProviderConnectionFlow::Cancelled)
        })
        .await;
    }

    let _poll = attempt.poll.lock().await;
    let scope = attempt.owner.scope();
    let snapshot = attempt.flow.snapshot(scope, &id, Instant::now).map_err(auth_error)?;
    if matches!(snapshot, AuthFlow::Pending { .. }) {
        let callback = attempt.clone();
        let grant = on_storage_thread(move || callback.callback.take().map_err(auth_error)).await?;
        if let Some(grant) = grant {
            let credential = match grant {
                Ok(code) => oauth.exchange(&attempt, code).await,
                Err(error) => Err(error),
            };
            let attempt = attempt.clone();
            return on_storage_thread(move || {
                let (account, material) = match credential {
                    Ok(material) => {
                        let account_id = account_id(&material.client_id);
                        let account = AuthAccount {
                            account_id,
                            service: SERVICE,
                            label: "ChatGPT".into(),
                            credential_state: AuthCredentialState::Ready,
                            is_default: false,
                            authenticated_at: Some(TimestampMs(now_ms())),
                            login_expires_at: None,
                            github_domain: None,
                            region: None,
                        };
                        (Ok(account), Some(material))
                    }
                    Err(error) => (Err(error), None),
                };
                let snapshot = attempt
                    .flow
                    .complete(attempt.owner.scope(), &id, Instant::now, account, |_, _, account| {
                        let material = material.ok_or(AuthErrorCode::StorageUnavailable)?;
                        commit(
                            &registry,
                            &attempt.owner,
                            &account.account_id,
                            material,
                            attempt.returning.as_ref(),
                            attempt.select,
                        )
                    })
                    .or_else(|error| {
                        if error != AuthErrorCode::Conflict {
                            return Err(error);
                        }
                        attempt.flow.snapshot(attempt.owner.scope(), &id, Instant::now)
                    })
                    .map_err(auth_error)?;
                project(&registry, &owner, snapshot)
            })
            .await;
        }
    }
    project(&registry, &owner, snapshot)
}

fn project(
    registry: &Registry,
    owner: &Owner,
    snapshot: AuthFlow,
) -> Result<ProviderConnectionFlow, ApiError> {
    Ok(match snapshot {
        AuthFlow::Pending { flow_id, expires_at, retry_after_seconds } => {
            ProviderConnectionFlow::Pending {
                flow_id: flow_id.0,
                expires_at_ms: expires_at.0 as u64,
                retry_after_seconds,
            }
        }
        AuthFlow::Approved { account, .. } => {
            let (mut connection, credential) = registry
                .store
                .list_with_credentials(&registry.owner())?
                .into_iter()
                .find_map(|(summary, material)| {
                    matches!(&material, ConnectionCredential::Managed { principal, account_id }
                        if *principal == owner.principal && *account_id == account.account_id)
                    .then_some(())
                    .filter(|_| summary.method_id == METHOD_ID)
                    .map(|_| (summary, material))
                })
                .ok_or_else(|| ApiError::not_found("ChatGPT connection not found"))?;
            describe(registry, &mut connection, &credential)?;
            ProviderConnectionFlow::Connected { connection }
        }
        AuthFlow::Expired { .. } => ProviderConnectionFlow::Expired,
        AuthFlow::Cancelled { .. } => ProviderConnectionFlow::Cancelled,
        AuthFlow::Failed { error, .. }
            if matches!(
                error.code,
                AuthErrorCode::AuthorizationDenied
                    | AuthErrorCode::IdentityMismatch
                    | AuthErrorCode::InvalidInput
                    | AuthErrorCode::ReauthRequired
            ) =>
        {
            ProviderConnectionFlow::Denied
        }
        AuthFlow::Failed { error, .. } => return Err(auth_error(error.code)),
    })
}

fn account_id(client_id: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(client_id.as_bytes()))
}

fn account_reference(registry: &Registry, id: &str) -> Result<String, ApiError> {
    let (summary, credential) = registry.resolve_connection(&registry.owner(), id)?;
    reference(&registry.owner(), &summary, &credential).map(str::to_owned)
}

fn reference<'a>(
    owner: &ConnectionOwner<'_>,
    summary: &ProviderConnectionSummary,
    credential: &'a ConnectionCredential,
) -> Result<&'a str, ApiError> {
    if summary.provider_id == PROVIDER
        && summary.method_id == METHOD_ID
        && owner.host == LOCAL_HOST_ID
        && let ConnectionCredential::Managed { principal, account_id } = credential
        && *principal == Owner::new(owner).principal
    {
        return Ok(account_id);
    }
    Err(ApiError::not_found("ChatGPT connection not found"))
}

fn account_store(registry: &Registry) -> Result<AuthAccountStore, ApiError> {
    #[cfg(windows)]
    let open = AuthAccountStore::new_chatgpt;
    #[cfg(not(windows))]
    let open = AuthAccountStore::new;
    open(registry.database.clone(), &private_root()).map_err(|_| unavailable())
}

fn read(registry: &Registry, owner: &Owner, id: &str) -> Result<ChatGptCredential, ApiError> {
    let lease =
        account_store(registry)?.chatgpt_lease(owner.scope(), id, false).map_err(auth_error)?;
    material(&lease)
}

fn material(lease: &CredentialLease) -> Result<ChatGptCredential, ApiError> {
    match lease.read() {
        Ok(AccountCredential::ChatGpt(credential)) => Ok(credential),
        _ => Err(ApiError::conflict("ChatGPT account needs authorization")),
    }
}

fn commit(
    registry: &Registry,
    owner: &Owner,
    id: &str,
    credential: ChatGptCredential,
    returning: Option<&Returning>,
    select: bool,
) -> Result<(), AuthErrorCode> {
    let accounts = account_store(registry).map_err(|_| AuthErrorCode::StorageUnavailable)?;
    let lease = accounts.chatgpt_lease(owner.scope(), id, true)?;
    let previous = lease.read().ok();
    if let Some(returning) = returning
        && !matches!(previous.as_ref(), Some(AccountCredential::ChatGpt(current))
            if current.generation == returning.generation)
    {
        return Err(AuthErrorCode::ReauthRequired);
    }
    let select = select && inference_allowed(&credential);
    lease
        .save(&AccountCredential::ChatGpt(credential))
        .map_err(|_| AuthErrorCode::StorageUnavailable)?;
    let result = registry.store.save_managed_connection(
        &registry.owner(),
        PROVIDER,
        METHOD_ID,
        owner.principal.clone(),
        id.into(),
        select,
    );
    if result.is_err() {
        if let Some(previous) = previous {
            lease.save(&previous).map_err(|_| AuthErrorCode::StorageUnavailable)?;
        } else {
            lease.remove_unpublished_oauth().map_err(|_| AuthErrorCode::StorageUnavailable)?;
        }
        return Err(AuthErrorCode::StorageUnavailable);
    }
    Ok(())
}

pub(in crate::provider) fn authorize(
    registry: &Registry,
    summary: &ProviderConnectionSummary,
    credential: &ConnectionCredential,
    require_ready: bool,
) -> Result<(), ApiError> {
    if !available_locally() {
        return Err(ApiError::not_found("ChatGPT connection not found"));
    }
    let owner = registry.owner();
    let account_id = reference(&owner, summary, credential)?;
    if require_ready && !inference_allowed(&read(registry, &Owner::new(&owner), account_id)?) {
        return Err(ApiError::conflict(
            "Authorize ChatGPT plan use to run inference with this account",
        ));
    }
    Ok(())
}

pub(super) fn describe(
    registry: &Registry,
    summary: &mut ProviderConnectionSummary,
    credential: &ConnectionCredential,
) -> Result<(), ApiError> {
    authorize(registry, summary, credential, false)?;
    let owner = registry.owner();
    let id = reference(&owner, summary, credential)?;
    summary.inference_available =
        Some(inference_allowed(&read(registry, &Owner::new(&owner), id)?));
    Ok(())
}

fn inference_allowed(credential: &ChatGptCredential) -> bool {
    credential.access_token.is_some()
        && (credential.expires_at.0 > now_ms() || credential.refresh_token.is_some())
        && credential.scopes.split_ascii_whitespace().any(|scope| scope == PLAN_SCOPE)
}

pub(super) async fn disconnect(
    registry: Registry,
    connection_id: String,
) -> Result<ConnectionReply, ApiError> {
    tokio::spawn(with_local(local(), revoke_session(registry, connection_id)))
        .await
        .map_err(|_| unavailable())?
}

async fn revoke_session(
    registry: Registry,
    connection_id: String,
) -> Result<ConnectionReply, ApiError> {
    let (lease, mut credential) = on_storage_thread(move || {
        if !available_locally() {
            return Err(unsupported());
        }
        let id = account_reference(&registry, &connection_id)?;
        let accounts = account_store(&registry)?;
        let owner = Owner::new(&registry.owner());
        let lease = accounts.chatgpt_lease(owner.scope(), &id, false).map_err(auth_error)?;
        let credential = material(&lease)?;
        Ok((lease, credential))
    })
    .await?;
    let revocation = match credential.refresh_token.as_deref() {
        Some(token) => OAuth::new()?.revoke(&credential.client_id, token).await,
        None => Ok(()),
    };
    // Retain the registration reference for later sign-in and keep the selection
    // pinned to the unavailable connection until the user explicitly changes it.
    credential.access_token = None;
    credential.refresh_token = None;
    credential.id_token = None;
    credential.scopes.clear();
    credential.generation = Uuid::new_v4().to_string();
    on_storage_thread(move || {
        lease.save(&AccountCredential::ChatGpt(credential)).map_err(|_| unavailable())
    })
    .await?;
    revocation?;
    Ok(ConnectionReply::Removed(true))
}

pub(in crate::provider) fn selected_account(
    registry: &Registry,
    summary: &ProviderConnectionSummary,
    credential: &ConnectionCredential,
) -> Result<Account, ApiError> {
    if !available_locally() {
        return Err(unsupported());
    }
    let owner = Owner::new(&registry.owner());
    let id = reference(&registry.owner(), summary, credential)?.to_owned();
    Ok(Account { owner, id, accounts: account_store(registry)? })
}

pub(in crate::provider) fn catalog_account(
    tenant: &TenantScope,
    directory: &str,
    connection_id: &str,
) -> Result<Account, ApiError> {
    if !available_locally() {
        return Err(unsupported());
    }
    let registry = open_registry(tenant, directory)?;
    let (summary, credential) = registry.resolve_connection(&registry.owner(), connection_id)?;
    if !summary.selected {
        return Err(ApiError::not_found("selected ChatGPT connection not found"));
    }
    authorize(&registry, &summary, &credential, true)?;
    selected_account(&registry, &summary, &credential)
}

pub(in crate::provider) struct Account {
    owner: Owner,
    id: String,
    accounts: AuthAccountStore,
}

impl Account {
    pub(in crate::provider) async fn access_token(self) -> Result<String, ApiError> {
        self.access_token_with(&OAuth::new()?).await
    }

    async fn access_token_with(self, oauth: &OAuth) -> Result<String, ApiError> {
        let (lease, current) = on_storage_thread(move || {
            let lease = self
                .accounts
                .chatgpt_lease(self.owner.scope(), &self.id, false)
                .map_err(auth_error)?;
            let current = material(&lease)?;
            Ok((lease, current))
        })
        .await?;
        refresh_access(lease, current, oauth).await
    }
}

async fn refresh_access(
    lease: CredentialLease,
    mut credential: ChatGptCredential,
    oauth: &OAuth,
) -> Result<String, ApiError> {
    let no_plan = || ApiError::conflict("ChatGPT plan use requires authorization");
    if !inference_allowed(&credential) {
        return Err(no_plan());
    }
    if credential.expires_at.0 > now_ms() + 60_000 || credential.refresh_token.is_none() {
        return credential.access_token.ok_or_else(no_plan);
    }
    let refresh = credential.refresh_token.as_deref().ok_or_else(no_plan)?;
    match oauth.refresh(&credential.client_id, refresh).await {
        Ok(tokens) => {
            let Some(access) = tokens.access_token else {
                return Err(auth_error(AuthErrorCode::UpstreamFailure));
            };
            if let Some(refresh) = tokens.refresh_token {
                credential.refresh_token = Some(refresh);
            }
            credential.access_token = Some(access);
            credential.expires_at = tokens.expires_at;
            if let Some(scopes) = tokens.scope {
                credential.scopes = scopes;
            }
        }
        Err(AuthErrorCode::ReauthRequired) => {
            credential.access_token = None;
            credential.refresh_token = None;
            credential.scopes.clear();
        }
        Err(error) => return Err(auth_error(error)),
    }
    let bearer = inference_allowed(&credential).then(|| credential.access_token.clone()).flatten();
    on_storage_thread(move || {
        lease.save(&AccountCredential::ChatGpt(credential)).map_err(|_| unavailable())
    })
    .await?;
    bearer.ok_or_else(no_plan)
}

pub(crate) async fn models(bearer: &str) -> Result<BTreeSet<String>, ApiError> {
    OAuth::new()?.models(bearer).await
}

pub(in crate::provider) fn open_registry(
    tenant: &TenantScope,
    directory: &str,
) -> Result<Registry, ApiError> {
    let (database, private_root) = registry_storage()?;
    let store = ConnectionStore::new(database.clone(), &private_root)?;
    let context = ConnectionContext {
        tenant: tenant.clone(),
        directory: directory.into(),
        ..Default::default()
    };
    Ok(Registry { context, database, store, providers: Vec::new() })
}

fn registry_storage() -> Result<(GlobalDatabase, std::path::PathBuf), ApiError> {
    #[cfg(all(windows, test))]
    if let Some(fixture) = local().fixture {
        return Ok((fixture.database.clone(), fixture.root.clone()));
    }
    let paths = agent_paths::paths();
    let database = GlobalDatabase::for_home(&paths.home).map_err(|_| unavailable())?;
    Ok((database, config_runtime_paths::home_config_dir(&paths.home)))
}

fn private_root() -> std::path::PathBuf {
    #[cfg(any(test, feature = "model-connection-test-support"))]
    if let Some(fixture) = local().fixture {
        return fixture.root.join("chatgpt-accounts");
    }
    config_runtime_paths::home_config_dir(&agent_paths::paths().home).join("chatgpt-accounts")
}

#[cfg(not(windows))]
fn host_id(root: &Path) -> Result<String, ApiError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let result = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(root);
        result.map_err(|_| unavailable())?;
    }
    // Check ownership and permissions before writing the stable host identifier.
    vw_agent_apps::auth::credential_file::CredentialFileStore::new(root)
        .map_err(|_| unavailable())?;
    let file = root.join("host-id");
    if !file.is_file() {
        let mut candidate = tempfile::NamedTempFile::new_in(root).map_err(|_| unavailable())?;
        write!(candidate, "urn:uuid:{}", Uuid::new_v4()).map_err(|_| unavailable())?;
        candidate.as_file().sync_all().map_err(|_| unavailable())?;
        if let Err(error) = candidate.persist_noclobber(&file)
            && error.error.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(unavailable());
        }
    }
    let metadata = std::fs::symlink_metadata(&file).map_err(|_| unavailable())?;
    if !metadata.is_file() || metadata.len() != 45 {
        return Err(unavailable());
    }
    let id = std::fs::read_to_string(file).map_err(|_| unavailable())?;
    validate_host_id(id)
}

#[cfg(windows)]
fn host_id(root: &Path) -> Result<String, ApiError> {
    use config_runtime_paths::windows_private_dir::{
        DirectoryGuard, open_credential_file, verify_credential_file,
    };
    use std::io::{ErrorKind, Read};

    let directory = DirectoryGuard::open_private(root, true).map_err(|_| unavailable())?;
    let root = std::fs::canonicalize(root).map_err(|_| unavailable())?;
    let path = root.join("host-id");
    let file = match open_credential_file(&path, false) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let mut candidate = tempfile::NamedTempFile::new_in(&root).map_err(|_| unavailable())?;
            verify_credential_file(candidate.as_file()).map_err(|_| unavailable())?;
            write!(candidate, "urn:uuid:{}", Uuid::new_v4()).map_err(|_| unavailable())?;
            candidate.as_file().sync_all().map_err(|_| unavailable())?;
            directory.verify_private().map_err(|_| unavailable())?;
            verify_credential_file(candidate.as_file()).map_err(|_| unavailable())?;
            if let Err(error) = candidate.persist_noclobber(&path)
                && error.error.kind() != ErrorKind::AlreadyExists
            {
                return Err(unavailable());
            }
            open_credential_file(&path, false).map_err(|_| unavailable())?
        }
        Err(_) => return Err(unavailable()),
    };
    let mut id = String::new();
    file.take(46).read_to_string(&mut id).map_err(|_| unavailable())?;
    validate_host_id(id)
}

fn validate_host_id(id: String) -> Result<String, ApiError> {
    let uuid = id.strip_prefix("urn:uuid:").and_then(|id| Uuid::parse_str(id).ok());
    if id.len() != 45 || uuid.is_none_or(|uuid| uuid.get_version_num() != 4) {
        return Err(unavailable());
    }
    Ok(id)
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn auth_error(error: AuthErrorCode) -> ApiError {
    match error {
        AuthErrorCode::NotFound => {
            ApiError::not_found("ChatGPT account or sign-in attempt not found")
        }
        AuthErrorCode::Conflict => ApiError::conflict("ChatGPT account or sign-in attempt is busy"),
        AuthErrorCode::ReauthRequired => ApiError::conflict("ChatGPT account needs authorization"),
        AuthErrorCode::UpstreamFailure => ApiError {
            status: StatusCode::BAD_GATEWAY,
            message: "ChatGPT authorization service unavailable".into(),
        },
        _ => unavailable(),
    }
}
