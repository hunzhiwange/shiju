//! Gateway operations for an independently authorized Kimi Code runtime.
use std::{
    collections::HashMap,
    convert::Infallible,
    path::PathBuf,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use acp_client::AcpClient;
use acp_types::{
    NonInteractivePermissionPolicy, PermissionMode, PromptEvent, PromptRequest, SessionStrategy,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path},
    http::header,
    response::{IntoResponse, Response, Sse, sse::Event},
    routing::post,
};
use gateway_provider::{ConnectionAction, ConnectionReply, ProviderHost, ScopedConnectionRequest};
use model_types::{ProviderConnectResult, ProviderConnectionChallenge, ProviderConnectionFlow};
use serde_json::{Value, json};
use tokio::sync::{Mutex as AsyncMutex, mpsc};
use tokio_stream::wrappers::ReceiverStream;
use tokio_util::sync::CancellationToken;
use vw_api_app_auth::AuthRegion;

use super::super::{AuthAccountStore, ConnectionCredential};
use super::runtime::{Kap, Launch, not_bound, runtime_error, runtime_missing};
use super::{
    ApiError, FlowOperation, METHOD, METHOD_ID, Registry, StatusCode, account_scope, authorize,
    check, invalid_input, on_storage_thread, unavailable,
};

type Slot = Arc<AsyncMutex<State>>;
static RUNTIMES: LazyLock<Mutex<HashMap<PathBuf, Slot>>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct State {
    kap: Option<Kap>,
    lock: Option<std::fs::File>,
    pending: Option<Pending>,
    completed: Option<uuid::Uuid>,
    generation: CancellationToken,
    sessions: HashMap<String, Arc<Session>>,
}

struct Pending {
    vendor_id: String,
    nonce: uuid::Uuid,
    deadline: Instant,
    expires_at_ms: u64,
    interval: u64,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum LoginState {
    Pending,
    Ready,
    Cancelled,
    Expired,
    Denied,
}

struct Session {
    acp: AcpClient,
    project: PathBuf,
    native_id: String,
    turn: Arc<AsyncMutex<()>>,
    stop: CancellationToken,
}

impl Session {
    async fn close(&self) -> Result<(), ApiError> {
        self.stop.cancel();
        let _turn = self.turn.lock().await;
        self.acp.close().await.map_err(|_| runtime_error())
    }
}

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Authorize,
    Poll,
    Cancel,
    Status,
    Models,
    Quota,
    Revoke,
    NewSession { model: Option<String> },
    CloseSession { session_id: String },
    Prompt { session_id: String, text: String },
}

pub(crate) fn routes<S: Clone + Send + Sync + 'static, H: ProviderHost>() -> Router<S> {
    Router::new()
        .route("/provider/connections/{id}/kimi-native", post(handle::<H>))
        .layer(DefaultBodyLimit::max(64 * 1024))
}

async fn handle<H: ProviderHost>(
    scoped: ScopedConnectionRequest<H>,
    Path(id): Path<String>,
    Json(action): Json<Action>,
) -> Result<Response, ApiError> {
    let context = scoped.0;
    let response = H::with_context(context.tenant.clone(), context.directory.clone(), move || {
        Box::pin(async move {
            let registry = super::super::open_runtime_registry(context).await?;
            run(Arc::new(registry), id, action).await
        })
    })
    .await;
    let mut response = response.into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    Ok(response)
}

struct Access {
    launch: Launch,
    region: AuthRegion,
    identity: [u8; 32],
    account_generation: vw_api_transport::TimestampMs,
}

impl Access {
    fn load(registry: &Registry, id: &str, ready: bool) -> Result<Self, ApiError> {
        let (authorization, account_id) = inspect(registry, id, ready)?;
        let credential_root =
            authorization.host.credential_root.as_deref().ok_or_else(unavailable)?;
        let accounts = AuthAccountStore::new(registry.database.clone(), credential_root)
            .map_err(|_| unavailable())?;
        let metadata = accounts
            .read_metadata(&account_scope(registry, &authorization), &account_id)
            .map_err(super::flow_error)?;
        Ok(Self {
            launch: Launch::resolve(&authorization, id)?,
            region: metadata.region.ok_or_else(unavailable)?,
            identity: metadata.external_identity_sha256,
            account_generation: metadata.authenticated_at,
        })
    }
}

fn inspect(
    registry: &Registry,
    id: &str,
    ready: bool,
) -> Result<(super::Authorization, String), ApiError> {
    let (summary, credential) = registry.resolve_connection(&registry.owner(), id)?;
    if summary.method_id != METHOD_ID {
        return Err(ApiError::not_found("Kimi native connection not found"));
    }
    check(registry, &summary, &credential, ready)?;
    let ConnectionCredential::Managed { account_id, .. } = credential else {
        return Err(unavailable());
    };
    Ok((authorize(registry)?, account_id))
}

async fn cleanup_launch(registry: &Arc<Registry>, id: &str) -> Result<Launch, ApiError> {
    let registry = registry.clone();
    let id = id.to_owned();
    on_storage_thread(move || {
        let (authorization, _) = inspect(&registry, &id, false)?;
        Launch::resolve(&authorization, &id)
    })
    .await
}

async fn load(registry: &Arc<Registry>, id: &str, ready: bool) -> Result<Access, ApiError> {
    let registry = registry.clone();
    let id = id.to_owned();
    on_storage_thread(move || Access::load(&registry, &id, ready)).await
}

async fn ensure_current(
    registry: &Arc<Registry>,
    id: &str,
    expected: &Access,
) -> Result<(), ApiError> {
    let current = load(registry, id, true).await?;
    if current.account_generation != expected.account_generation
        || current.identity != expected.identity
        || current.region != expected.region
        || current.launch.root != expected.launch.root
    {
        return Err(not_bound());
    }
    Ok(())
}

fn slot(launch: &Launch) -> Result<Slot, ApiError> {
    Ok(RUNTIMES.lock().map_err(|_| unavailable())?.entry(launch.root.clone()).or_default().clone())
}

impl State {
    fn acquire(&mut self, launch: &Launch) -> Result<(), ApiError> {
        if self.lock.is_none() {
            self.lock = Some(launch.lock()?);
        }
        Ok(())
    }

    async fn kap(&mut self, launch: &Launch) -> Result<&Kap, ApiError> {
        self.acquire(launch)?;
        if self.kap.as_mut().is_none_or(|kap| !kap.alive()) {
            launch.prepare()?;
            self.kap = Some(Kap::start(launch).await?);
        }
        self.kap.as_ref().ok_or_else(runtime_error)
    }

    async fn clear(&mut self, launch: &Launch) -> Result<(), ApiError> {
        self.acquire(launch)?;
        self.generation.cancel();
        for session in self.sessions.drain().map(|(_, session)| session) {
            session.close().await?;
        }
        self.pending = None;
        self.completed = None;
        // The account binding is revoked even if KAP has lost its listener.
        if let Some(kap) = self.kap.take() {
            kap.stop().await?;
        }
        launch.erase()?;
        self.generation = CancellationToken::new();
        Ok(())
    }

    async fn require_binding(&mut self, access: &Access) -> Result<(), ApiError> {
        if !access.launch.was_bound(access.account_generation.0) {
            return Err(not_bound());
        }
        access.launch.check_policy()?;
        self.kap(&access.launch).await?.verify(access.region, &access.identity).await
    }
}

pub(in crate::provider::connections) async fn select(
    registry: Registry,
    id: String,
) -> Result<ConnectionReply, ApiError> {
    let registry = Arc::new(registry);
    let access = load(&registry, &id, true).await?;
    if !access.launch.was_bound(access.account_generation.0) {
        return Err(runtime_missing());
    }
    let runtime = slot(&access.launch)?;
    let mut state = runtime.lock().await;
    state.require_binding(&access).await?;
    ensure_current(&registry, &id, &access).await?;
    select_summary(registry, id).await.map(ConnectionReply::Selected)
}

pub(in crate::provider::connections) async fn disconnect(
    registry: Registry,
    id: String,
) -> Result<ConnectionReply, ApiError> {
    let registry = Arc::new(registry);
    let launch = cleanup_launch(&registry, &id).await?;
    let runtime = slot(&launch)?;
    let mut state = runtime.lock().await;
    state.clear(&launch).await?;
    let result = on_storage_thread(move || registry.apply(ConnectionAction::Disconnect(id))).await;
    state.lock = None;
    result
}

async fn run(registry: Arc<Registry>, id: String, action: Action) -> Result<Response, ApiError> {
    if matches!(action, Action::Revoke) {
        let launch = cleanup_launch(&registry, &id).await?;
        let runtime = slot(&launch)?;
        let mut state = runtime.lock().await;
        state.generation.cancel();
        if let Ok(access) = load(&registry, &id, true).await
            && launch.was_bound(access.account_generation.0)
            && let Ok(kap) = state.kap(&launch).await
        {
            kap.logout().await;
        }
        state.clear(&launch).await?;
        on_storage_thread(move || registry.store.clear_selection(&registry.owner(), &id)).await?;
        state.lock = None;
        return Ok(Json(json!({"state":"revoked"})).into_response());
    }
    let access = load(&registry, &id, true).await?;
    let runtime = slot(&access.launch)?;
    let mut state = runtime.lock().await;
    ensure_current(&registry, &id, &access).await?;
    if matches!(action, Action::Status) && !access.launch.was_bound(access.account_generation.0) {
        return Ok(Json(json!({"state":"authorization_required"})).into_response());
    }
    let result = match action {
        Action::Authorize => {
            let challenge = begin(&mut state, &access, &runtime).await?;
            match challenge {
                Some(challenge) => {
                    let pending = state.pending.as_ref().ok_or_else(not_bound)?;
                    json!({
                        "state":"pending", "verification_url":challenge.verification_url,
                        "user_code":challenge.user_code,
                        "expires_at_ms":pending.expires_at_ms,"retry_after_seconds":pending.interval,
                    })
                }
                None => json!({"state":"ready"}),
            }
        }
        Action::Poll | Action::Cancel => {
            let status =
                advance(&mut state, &registry, &id, &access, matches!(action, Action::Cancel))
                    .await?;
            json!({"state":status})
        }
        other => {
            state.require_binding(&access).await?;
            match other {
                Action::Status => json!({"state":"ready"}),
                Action::Models => state.kap(&access.launch).await?.models().await?,
                Action::Quota => state.kap(&access.launch).await?.quota().await?,
                Action::NewSession { model } => {
                    if let Some(ref id) = model {
                        let models = state.kap(&access.launch).await?.models().await?;
                        if !models.as_array().is_some_and(|items| {
                            items.iter().any(|item| item["id"].as_str() == Some(id))
                        }) {
                            return Err(ApiError::not_found(
                                "Kimi model is unavailable for this account",
                            ));
                        }
                    }
                    create_session(&mut state, &registry, &access, model).await?
                }
                Action::CloseSession { session_id } => {
                    let project = project(&registry, &access)?;
                    if !state
                        .sessions
                        .get(&session_id)
                        .is_some_and(|session| session.project == project)
                    {
                        return Err(ApiError::not_found("Kimi session not found"));
                    }
                    if let Some(session) = state.sessions.remove(&session_id) {
                        session.close().await?;
                    }
                    json!({"state":"closed"})
                }
                Action::Prompt { session_id, text } => {
                    if text.trim().is_empty() {
                        return Err(invalid_input());
                    }
                    let project = project(&registry, &access)?;
                    let session = state
                        .sessions
                        .get(&session_id)
                        .filter(|session| session.project == project)
                        .ok_or_else(|| ApiError::not_found("Kimi session not found"))?
                        .clone();
                    let turn = session
                        .turn
                        .clone()
                        .try_lock_owned()
                        .map_err(|_| ApiError::conflict("Kimi session is busy"))?;
                    let lease = state.generation.clone();
                    drop(state);
                    return Ok(prompt(registry, id, access, session, turn, lease, text));
                }
                _ => unreachable!("handled by the account control path"),
            }
        }
    };
    ensure_current(&registry, &id, &access).await?;
    Ok(Json(result).into_response())
}

async fn begin(
    state: &mut State,
    access: &Access,
    runtime: &Slot,
) -> Result<Option<ProviderConnectionChallenge>, ApiError> {
    if access.launch.was_bound(access.account_generation.0) {
        match state.require_binding(access).await {
            Ok(()) => return Ok(None),
            Err(error) if error.status == StatusCode::CONFLICT => {}
            Err(error) => return Err(error),
        }
    }
    state.clear(&access.launch).await?;
    let login = state.kap(&access.launch).await?.start_login(access.region).await?;
    let (challenge, interval) = login_challenge(&login, access.region)?;
    let vendor_id = login["flow_id"].as_str().ok_or_else(runtime_error)?.to_owned();
    let expires = login["expires_in"]
        .as_u64()
        .filter(|n| (1..=3600).contains(n))
        .ok_or_else(runtime_error)?;
    let nonce = uuid::Uuid::new_v4();
    let deadline = Instant::now() + Duration::from_secs(expires);
    state.pending = Some(Pending {
        vendor_id,
        nonce,
        deadline,
        expires_at_ms: u64::try_from(runtime_time::unix_millis()).map_err(|_| runtime_error())?
            + expires * 1000,
        interval,
    });
    let runtime = runtime.clone();
    let launch = access.launch.clone();
    tokio::spawn(async move {
        tokio::time::sleep_until(deadline.into()).await;
        let mut state = runtime.lock().await;
        if state.pending.as_ref().is_some_and(|pending| pending.nonce == nonce) {
            let _ = state.clear(&launch).await;
        }
    });
    Ok(Some(challenge))
}

async fn advance(
    state: &mut State,
    registry: &Arc<Registry>,
    id: &str,
    access: &Access,
    cancel: bool,
) -> Result<LoginState, ApiError> {
    let pending = state.pending.as_ref().ok_or_else(not_bound)?;
    if cancel || Instant::now() >= pending.deadline {
        state.clear(&access.launch).await?;
        return Ok(if cancel { LoginState::Cancelled } else { LoginState::Expired });
    }
    let vendor_id = pending.vendor_id.clone();
    let nonce = pending.nonce;
    let kap = state.kap(&access.launch).await?;
    let login = kap.poll_login().await?;
    if login["flow_id"].as_str() != Some(vendor_id.as_str()) {
        return Err(not_bound());
    }
    match login["status"].as_str() {
        Some("pending") => Ok(LoginState::Pending),
        Some("authenticated") => {
            if let Err(error) = kap.verify(access.region, &access.identity).await {
                state.clear(&access.launch).await?;
                return Err(error);
            }
            ensure_current(registry, id, access).await?;
            access.launch.check_policy()?;
            access.launch.mark_bound(access.account_generation.0)?;
            state.pending = None;
            state.completed = Some(nonce);
            Ok(LoginState::Ready)
        }
        _ => {
            state.clear(&access.launch).await?;
            Ok(LoginState::Denied)
        }
    }
}

pub(super) fn is_runtime_flow(flow_id: &str) -> bool {
    flow_id.starts_with("native:")
}

pub(super) async fn authorize_flow(
    registry: Registry,
    id: String,
) -> Result<ProviderConnectResult, ApiError> {
    let registry = Arc::new(registry);
    let access = load(&registry, &id, true).await?;
    let runtime = slot(&access.launch)?;
    let mut state = runtime.lock().await;
    ensure_current(&registry, &id, &access).await?;
    let Some(challenge) = begin(&mut state, &access, &runtime).await? else {
        return Ok(ProviderConnectResult::Connected {
            connection: select_summary(registry, id).await?,
        });
    };
    Ok(ProviderConnectResult::Pending {
        flow: state.pending.as_ref().ok_or_else(not_bound)?.public_flow(&id),
        challenge: Some(challenge),
    })
}

pub(super) async fn runtime_flow(
    registry: Registry,
    flow_id: String,
    operation: FlowOperation,
) -> Result<ProviderConnectionFlow, ApiError> {
    let rest = flow_id.strip_prefix("native:").ok_or_else(invalid_input)?;
    let (id, nonce) = rest.split_once(':').ok_or_else(invalid_input)?;
    let nonce = uuid::Uuid::parse_str(nonce).map_err(|_| invalid_input())?;
    let registry = Arc::new(registry);
    let access = load(&registry, id, true).await?;
    let runtime = slot(&access.launch)?;
    let mut state = runtime.lock().await;
    ensure_current(&registry, id, &access).await?;
    if state.completed == Some(nonce) {
        state.require_binding(&access).await?;
        return Ok(ProviderConnectionFlow::Connected {
            connection: select_summary(registry, id.to_owned()).await?,
        });
    }
    if !state.pending.as_ref().is_some_and(|pending| pending.nonce == nonce) {
        return Err(ApiError::not_found("Kimi isolated authorization flow not found"));
    }
    let status =
        advance(&mut state, &registry, id, &access, matches!(operation, FlowOperation::Cancel))
            .await?;
    match status {
        LoginState::Pending => Ok(state.pending.as_ref().ok_or_else(not_bound)?.public_flow(id)),
        LoginState::Ready => Ok(ProviderConnectionFlow::Connected {
            connection: select_summary(registry, id.to_owned()).await?,
        }),
        LoginState::Cancelled => Ok(ProviderConnectionFlow::Cancelled),
        LoginState::Expired => Ok(ProviderConnectionFlow::Expired),
        LoginState::Denied => Ok(ProviderConnectionFlow::Denied),
    }
}

impl Pending {
    fn public_flow(&self, id: &str) -> ProviderConnectionFlow {
        ProviderConnectionFlow::Pending {
            flow_id: format!("native:{id}:{}", self.nonce),
            expires_at_ms: self.expires_at_ms,
            retry_after_seconds: self.interval,
        }
    }
}

async fn select_summary(
    registry: Arc<Registry>,
    id: String,
) -> Result<model_types::ProviderConnectionSummary, ApiError> {
    on_storage_thread(move || {
        let owner = registry.owner();
        let (summary, credential) = registry.resolve_connection(&owner, &id)?;
        check(&registry, &summary, &credential, true)?;
        let mut summary = registry.store.select(&owner, &id)?;
        super::describe(&mut summary);
        Ok(summary)
    })
    .await
}

fn login_challenge(
    login: &Value,
    region: AuthRegion,
) -> Result<(ProviderConnectionChallenge, u64), ApiError> {
    if login["status"] != "pending" {
        return Err(runtime_error());
    }
    let method = METHOD.describe(super::PROVIDER.into());
    let url = login["verification_uri_complete"]
        .as_str()
        .filter(|url| !url.is_empty())
        .or_else(|| login["verification_uri"].as_str())
        .and_then(|url| method.trusted_login_url(url))
        .ok_or_else(runtime_error)?;
    let suffix = if region == AuthRegion::Global { "kimi.ai" } else { "kimi.com" };
    if url.fragment().is_some()
        || !url.host_str().is_some_and(|host| {
            host == suffix || host.strip_suffix(suffix).is_some_and(|prefix| prefix.ends_with('.'))
        })
        || url.query_pairs().any(|(name, _)| name == "device_code")
    {
        return Err(runtime_error());
    }
    let code = login["user_code"]
        .as_str()
        .filter(|code| {
            (1..=32).contains(&code.len())
                && code
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b' ')
        })
        .ok_or_else(runtime_error)?;
    let interval = login["interval"]
        .as_u64()
        .filter(|interval| (1..=300).contains(interval))
        .ok_or_else(runtime_error)?;
    Ok((
        ProviderConnectionChallenge {
            verification_url: url.into(),
            user_code: Some(code.to_owned()),
        },
        interval,
    ))
}

fn project(registry: &Registry, access: &Access) -> Result<PathBuf, ApiError> {
    let project =
        PathBuf::from(&registry.context.directory).canonicalize().map_err(|_| invalid_input())?;
    // A project must never encompass any account's private execution-host state.
    let private_root = access
        .launch
        .root
        .parent()
        .and_then(std::path::Path::parent)
        .ok_or_else(unavailable)?
        .canonicalize()
        .map_err(|_| unavailable())?;
    if !project.is_dir() || private_root.starts_with(&project) || project.starts_with(private_root)
    {
        return Err(ApiError::bad_request(
            "Kimi needs a project outside its private runtime directory",
        ));
    }
    Ok(project)
}

async fn create_session(
    state: &mut State,
    registry: &Registry,
    access: &Access,
    model: Option<String>,
) -> Result<Value, ApiError> {
    if state.sessions.len() >= 32 {
        return Err(ApiError::conflict("Kimi runtime session limit reached"));
    }
    let project = project(registry, access)?;
    let acp = AcpClient::new("kimi", access.launch.acp_config()?)
        .with_desktop_workspace(Some(project.clone()))
        .with_permission_mode(PermissionMode::ApproveReads)
        .with_non_interactive_permissions(Some(NonInteractivePermissionPolicy::Deny));
    let setup = async {
        let session = acp.create_session(&project).await?;
        if let Some(model) = model {
            acp.set_session_model(&session.session_id, &project, model).await?;
        }
        Ok::<_, acp_types::AcpError>(session)
    };
    let session = match tokio::time::timeout(Duration::from_secs(25), setup).await {
        Ok(Ok(session)) => session,
        _ => {
            let _ = acp.close().await;
            return Err(runtime_error());
        }
    };
    let id = uuid::Uuid::new_v4().to_string();
    state.sessions.insert(
        id.clone(),
        Arc::new(Session {
            acp,
            project,
            native_id: session.session_id,
            turn: Arc::new(AsyncMutex::new(())),
            stop: CancellationToken::new(),
        }),
    );
    Ok(json!({"session_id":id}))
}

fn prompt(
    registry: Arc<Registry>,
    id: String,
    access: Access,
    session: Arc<Session>,
    turn: tokio::sync::OwnedMutexGuard<()>,
    lease: CancellationToken,
    text: String,
) -> Response {
    let (send, receive) = mpsc::channel::<Result<Event, Infallible>>(128);
    tokio::spawn(async move {
        let _turn = turn;
        let request = PromptRequest::new(session.project.clone(), text)
            .with_session_strategy(SessionStrategy::ResumeOrLoad(session.native_id.clone()));
        let overflow = CancellationToken::new();
        let result = {
            let mut events = |event| {
                if let PromptEvent::TextDelta(text) = event
                    && send.try_send(Ok(Event::default().event("text").data(text))).is_err()
                {
                    overflow.cancel();
                }
            };
            let run = session.acp.run_prompt(request, &mut events);
            tokio::pin!(run);
            let mut checks = tokio::time::interval(Duration::from_secs(1));
            let deadline = tokio::time::sleep(Duration::from_secs(180));
            tokio::pin!(deadline);
            loop {
                tokio::select! {
                    biased;
                    _ = lease.cancelled() => break None,
                    _ = session.stop.cancelled() => break None,
                    _ = overflow.cancelled() => break None,
                    _ = send.closed() => break None,
                    _ = &mut deadline => break None,
                    _ = checks.tick() => {
                        if ensure_current(&registry, &id, &access).await.is_err() {
                            break None;
                        }
                    }
                    result = &mut run => break result.ok(),
                }
            }
        };
        let event = if let Some(done) = result {
            Event::default()
                .event("done")
                .json_data(json!({"stop_reason":done.finish_reason}))
                .unwrap_or_else(|_| Event::default().event("done"))
        } else {
            let _ = session.acp.request_cancel_active_prompt().await;
            let _ = session.acp.close().await;
            Event::default().event("error").data("Kimi session stopped")
        };
        drop(_turn);
        let _ = send.send(Ok(event)).await;
    });
    Sse::new(ReceiverStream::new(receive)).into_response()
}
