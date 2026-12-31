use std::{collections::HashMap, path::Path as FsPath, sync::LazyLock, time::Duration};

use axum::{
    Extension, Json, Router,
    extract::{Path, Query},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    middleware::from_fn,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use gateway_chat_stream::{GatewayChatToolEvent, normalize_chat_tool_event};
use gateway_session::{
    message_host::MessageHost,
    stream_host::{EmployeeAuthorization, StreamHost},
};
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};
use vw_api_chat::chat::GatewayChatStreamRequest;
use vw_api_transport::{ProjectScope, TenantScope};
use vw_api_types::cli_workbench::{
    CliWorkbenchAcpOptions, CliWorkbenchCapabilities, CliWorkbenchDeliveryCapability,
    CliWorkbenchError, CliWorkbenchErrorCode as ErrorCode, CliWorkbenchMessage,
    CliWorkbenchMessageId, CliWorkbenchMessageState as MessageState,
    CliWorkbenchProcessState as ProcessState, CliWorkbenchProject, CliWorkbenchProjects,
    CliWorkbenchSession, CliWorkbenchTarget, MAX_WORKBENCH_MESSAGE_BYTES as MAX_TEXT,
    SendCliWorkbenchMessage, StartCliWorkbenchSession,
};

use super::session::stream::Host;
#[cfg(not(target_arch = "wasm32"))]
use crate::provider::connections::chatgpt;

#[cfg(not(target_arch = "wasm32"))]
mod child_access;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use child_access::cli_search_path;
#[cfg(target_os = "macos")]
pub(crate) use recovery_acp::{
    anchor as acp_recovery_anchor, record_peer as record_acp_recovery_peer,
};

mod drafts;
mod employee;
use employee::{AcpSession, EmployeeRequest};
#[cfg(not(target_arch = "wasm32"))]
mod native_options;
#[cfg(target_os = "macos")]
mod recovery;
#[cfg(target_os = "macos")]
mod recovery_acp;
#[cfg(not(target_arch = "wasm32"))]
mod recovery_store;
#[cfg(unix)]
mod ssh;
mod terminal;
pub(crate) use terminal::LocalWorkbenchGateway;

const SESSIONS: &str = "/projects/{project}/cli-workbench/sessions";
pub(crate) const TURN_OPTION: &str = "cli_workbench_turn_id";
const MAX_SESSIONS_PER_PROJECT: usize = 256;
const MAX_REQUESTS_PER_PROJECT: usize = 4096;
const RECENT_REQUESTS_PER_SESSION: usize = 16;
const MAX_OUTPUT: usize = 16 * 1024;
const TURN_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(15);
const SUBSCRIPTION_WAIT: Duration = Duration::from_secs(20);

const MAX_LEGACY_SUBMODULE_CACHE: usize = 512;
const MAX_PROJECTS_ETAG_CACHE: usize = 256;

static WORKBENCH: LazyLock<Mutex<Workbench>> = LazyLock::new(|| Mutex::new(Workbench::default()));
static LEGACY_SUBMODULE_CACHE: LazyLock<Mutex<HashMap<(String, Vec<String>), Option<String>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Default)]
struct ProjectsEtagCache {
    revision: u64,
    entries: HashMap<(TenantScope, Option<String>, bool, Option<String>), ([u8; 32], u64)>,
}

static PROJECTS_ETAG_CACHE: LazyLock<Mutex<ProjectsEtagCache>> =
    LazyLock::new(|| Mutex::new(ProjectsEtagCache::default()));

#[derive(Default)]
struct Workbench {
    #[cfg(not(target_arch = "wasm32"))]
    native_edits: std::collections::HashSet<String>,
    sessions: HashMap<String, Session>,
    #[cfg(target_os = "macos")]
    acp_recovery: HashMap<String, recovery_acp::Tracked>,
    deliveries: HashMap<(ProjectScope, String), Delivery>,
}

struct Session {
    scope: ProjectScope,
    info: CliWorkbenchSession,
    acp: Option<AcpSession>,
    turn: Option<Turn>,
    #[cfg(unix)]
    terminal: Option<std::sync::Arc<terminal::Pty>>,
    #[cfg(not(target_arch = "wasm32"))]
    child_access: Option<child_access::ChildAccess>,
}

struct Turn {
    id: String,
    updates: watch::Sender<CliWorkbenchMessage>,
    cancel: CancellationToken,
    #[cfg(not(target_arch = "wasm32"))]
    chatgpt_local: chatgpt::Local,
    assistant_message_id: Option<String>,
    pending_approvals: Vec<String>,
}

impl Session {
    #[cfg(unix)]
    fn status_app_id(&self) -> Option<&str> {
        match &self.info.target {
            CliWorkbenchTarget::NativeCli { app_id } => Some(app_id.as_str()),
            CliWorkbenchTarget::ManagedCodex { .. } => Some("codex"),
            _ => None,
        }
    }

    #[cfg(unix)]
    fn needs_activity_refresh(&self, pty: &terminal::Pty) -> bool {
        self.info.state == ProcessState::Running
            || (self.info.state == ProcessState::Disconnected && pty.is_ipc_disconnected())
    }

    fn refresh_process_state(&mut self) {
        #[cfg(unix)]
        self.refresh_process_state_with(None);
        #[cfg(not(unix))]
        self.refresh_non_terminal_process_state();
    }

    #[cfg(unix)]
    fn refresh_process_state_with(&mut self, prefetched: Option<terminal::RefreshStatusOutcome>) {
        if let Some(pty) = &self.terminal {
            let app_id = self.needs_activity_refresh(pty).then(|| self.status_app_id()).flatten();
            let outcome = prefetched.unwrap_or_else(|| pty.query_status(app_id));
            let revoke = pty.apply_refresh_outcome(
                &mut self.info.state,
                &mut self.info.agent_activity,
                outcome,
            );
            if revoke {
                self.revoke_child_access();
            }
            return;
        }
        self.refresh_non_terminal_process_state();
    }

    fn refresh_non_terminal_process_state(&mut self) {
        if self.info.state == ProcessState::Ready
            && self.employee_scope().is_none()
            && llm_runtime::acp::session::logical_session_exited(
                self.scope.tenant_scope(),
                &self.info.id,
                &self.info.directory,
            )
        {
            self.info.state = ProcessState::Exited;
            self.revoke_child_access();
        }
    }

    fn revoke_child_access(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.child_access.take();
        }
    }
}

struct Delivery {
    text_hash: [u8; 32],
    draft: Option<drafts::Draft>,
    updates: watch::Receiver<CliWorkbenchMessage>,
}

#[derive(Debug)]
struct WorkbenchError(StatusCode, CliWorkbenchError);

impl IntoResponse for WorkbenchError {
    fn into_response(self) -> Response {
        (self.0, Json(self.1)).into_response()
    }
}

fn error(status: StatusCode, code: ErrorCode, message: &'static str) -> WorkbenchError {
    WorkbenchError(status, CliWorkbenchError { code, message: message.into() })
}

fn not_found() -> WorkbenchError {
    error(StatusCode::NOT_FOUND, ErrorCode::NotFound, "workbench resource not found")
}

fn unavailable() -> WorkbenchError {
    error(
        StatusCode::SERVICE_UNAVAILABLE,
        ErrorCode::Unavailable,
        "workbench target is unavailable",
    )
}

fn project_scope(tenant: TenantScope, project: String) -> Result<ProjectScope, WorkbenchError> {
    gateway_project::project_scope(tenant, project)
        .map_err(|_| error(StatusCode::BAD_REQUEST, ErrorCode::InvalidRequest, "invalid project"))
}

impl Workbench {
    fn session_mut(
        &mut self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<&mut Session, WorkbenchError> {
        self.sessions
            .get_mut(session_id)
            .filter(|session| &session.scope == scope)
            .ok_or_else(not_found)
    }

    fn delivery(
        &self,
        scope: ProjectScope,
        session_id: &str,
        request_id: String,
        account: Option<&str>,
    ) -> Result<&Delivery, WorkbenchError> {
        self.sessions
            .get(session_id)
            .filter(|session| session.scope == scope && session.visible_to(account))
            .ok_or_else(not_found)?;
        self.deliveries
            .get(&(scope, request_id))
            .filter(|delivery| delivery.updates.borrow().id.target_session_id == session_id)
            .ok_or_else(not_found)
    }
}

impl Turn {
    fn update(&self, apply: impl FnOnce(&mut CliWorkbenchMessage) -> bool) {
        self.updates.send_if_modified(|message| {
            if !apply(message) {
                return false;
            }
            message.revision += 1;
            true
        });
    }
}

pub(crate) fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    let router = collaboration_routes();
    #[cfg(not(target_arch = "wasm32"))]
    let router = router.merge(native_options::routes());
    router
        .route("/cli-workbench/projects", get(projects))
        .route("/cli-workbench/projects/resolve", post(resolve_project))
        .merge(terminal::routes())
        .merge(terminal::recovery_routes())
        .merge(drafts::routes())
        .route(&format!("{SESSIONS}/{{session}}/stop"), post(stop))
        .layer(from_fn(crate::gateway::user_scope::session_user))
}

#[derive(Deserialize)]
struct ProjectsQuery {
    directory: Option<String>,
    #[serde(default)]
    catalog_only: bool,
}

async fn projects(
    Extension(tenant): Extension<TenantScope>,
    terminal: terminal::Authority,
    employee: EmployeeRequest,
    headers: HeaderMap,
    Query(query): Query<ProjectsQuery>,
) -> Result<Response, WorkbenchError> {
    let records =
        gateway_project::list_project_catalog(&tenant).await.map_err(|_| unavailable())?;
    let records = resolve_legacy_submodule_checkouts(records).await?;
    let mut preferred_project = query
        .directory
        .as_deref()
        .and_then(|directory| registered_project_at(&records, FsPath::new(directory)));
    if let Some(directory) =
        query.directory.as_deref().filter(|directory| FsPath::new(directory).is_absolute())
        && preferred_project.is_none()
        && let Ok(canonical) = tokio::fs::canonicalize(directory).await
        && tokio::fs::metadata(&canonical).await.is_ok_and(|metadata| metadata.is_dir())
    {
        preferred_project =
            canonical.ancestors().find_map(|directory| registered_project_at(&records, directory));
    }
    let mut projects: Vec<_> = records
        .iter()
        .map(|record| {
            let directory = gateway_project::project_context_directory(record).unwrap_or_default();
            CliWorkbenchProject {
                id: record.id.as_str().to_owned(),
                name: gateway_project::project_display_name(record, &directory),
                directory,
                sessions: Vec::new(),
            }
        })
        .collect();
    let account = if !query.catalog_only {
        let account = employee.active_scope(&tenant);
        #[cfg(unix)]
        let mut prefetched = prefetch_hosted_statuses(
            |session| session.scope.tenant_scope() == &tenant,
            account.as_deref(),
        )
        .await;
        #[cfg(unix)]
        attach_project_sessions_with_prefetch(
            &mut WORKBENCH.lock(),
            &tenant,
            &mut projects,
            account.as_deref(),
            Some(&mut prefetched),
        );
        #[cfg(not(unix))]
        attach_project_sessions(&mut WORKBENCH.lock(), &tenant, &mut projects, account.as_deref());
        account
    } else {
        None
    };
    let payload = CliWorkbenchProjects {
        projects,
        preferred_project,
        terminal_available: terminal.available(),
    };
    let body = serde_json::to_vec(&payload).map_err(|_| unavailable())?;
    let digest: [u8; 32] = Sha256::digest(&body).into();
    let cache_key = (tenant, query.directory, query.catalog_only, account);
    let revision = {
        let mut cache = PROJECTS_ETAG_CACHE.lock();
        if let Some((existing_digest, rev)) = cache.entries.get(&cache_key)
            && *existing_digest == digest
        {
            *rev
        } else {
            if cache.entries.len() >= MAX_PROJECTS_ETAG_CACHE {
                cache.entries.clear();
            }
            cache.revision = cache.revision.saturating_add(1).max(1);
            let rev = cache.revision;
            cache.entries.insert(cache_key, (digest, rev));
            rev
        }
    };
    let short_hash = u64::from_be_bytes(digest[..8].try_into().expect("sha256 has >= 8 bytes"));
    let etag = format!("\"v{revision}-{short_hash:016x}\"");
    let etag_header = HeaderValue::from_str(&etag).map_err(|_| unavailable())?;
    let rev_header = HeaderValue::from_str(&revision.to_string()).map_err(|_| unavailable())?;
    let rev_name = HeaderName::from_static("x-vw-projects-revision");

    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|candidate| etag_matches(candidate, &etag))
    {
        return Ok((
            StatusCode::NOT_MODIFIED,
            [(header::ETAG, etag_header), (rev_name, rev_header)],
        )
            .into_response());
    }

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("application/json")),
            (header::ETAG, etag_header),
            (rev_name, rev_header),
        ],
        body,
    )
        .into_response())
}

fn etag_matches(if_none_match: &str, current_etag: &str) -> bool {
    let current_norm = current_etag.trim().strip_prefix("W/").unwrap_or(current_etag.trim());
    if_none_match.split(',').map(str::trim).any(|tag| {
        if tag == "*" {
            return true;
        }
        let candidate = tag.strip_prefix("W/").unwrap_or(tag);
        candidate == current_norm
    })
}

async fn resolve_legacy_submodule_checkouts(
    mut records: Vec<agent_project::Info>,
) -> Result<Vec<agent_project::Info>, WorkbenchError> {
    let mut missing_indices = Vec::new();
    {
        let cache = LEGACY_SUBMODULE_CACHE.lock();
        for (index, record) in records.iter_mut().enumerate() {
            let needs_check = record.vcs == Some(agent_project::Vcs::Git)
                && FsPath::new(&record.worktree)
                    .components()
                    .any(|part| part.as_os_str() == ".git");
            if !needs_check {
                continue;
            }
            let key = (record.worktree.clone(), record.sandboxes.clone());
            if let Some(cached) = cache.get(&key) {
                if let Some(worktree) = cached {
                    record.worktree.clone_from(worktree);
                }
            } else {
                missing_indices.push(index);
            }
        }
    }
    if missing_indices.is_empty() {
        return Ok(records);
    }
    let resolved = tokio::task::spawn_blocking(move || {
        let mut computed = Vec::with_capacity(missing_indices.len());
        for index in missing_indices {
            let record = &mut records[index];
            let key = (record.worktree.clone(), record.sandboxes.clone());
            let checkout = legacy_submodule_checkout(record);
            if let Some(worktree) = &checkout {
                record.worktree.clone_from(worktree);
            }
            computed.push((key, checkout));
        }
        (records, computed)
    })
    .await
    .map_err(|_| unavailable())?;
    let (records, computed) = resolved;
    {
        let mut cache = LEGACY_SUBMODULE_CACHE.lock();
        if cache.len().saturating_add(computed.len()) > MAX_LEGACY_SUBMODULE_CACHE {
            cache.clear();
        }
        for (key, value) in computed {
            cache.insert(key, value);
        }
    }
    Ok(records)
}

fn registered_project_at(records: &[agent_project::Info], directory: &FsPath) -> Option<String> {
    let directory = directory.to_str()?;
    records
        .iter()
        .find(|record| record.worktree == directory)
        .or_else(|| {
            records.iter().find(|record| gateway_project::project_owns_directory(record, directory))
        })
        .map(|record| record.id.as_str().to_owned())
}

fn legacy_submodule_checkout(project: &agent_project::Info) -> Option<String> {
    let recorded = FsPath::new(&project.worktree);
    if project.vcs != Some(agent_project::Vcs::Git)
        || !recorded.components().any(|part| part.as_os_str() == ".git")
    {
        return None;
    }
    let recorded = recorded.canonicalize().ok()?;
    let mut checkouts = project.sandboxes.iter().filter_map(|sandbox| {
        let checkout = FsPath::new(sandbox).canonicalize().ok()?;
        let repository = git_discovery::git_repository::discover(&checkout)?;
        (repository.workdir == checkout
            && repository.common_root == checkout
            && repository.common_dir.parent() == Some(recorded.as_path()))
        .then_some(checkout)
    });
    let checkout = checkouts.next()?;
    if checkouts.any(|other| other != checkout) {
        return None;
    }
    checkout.into_os_string().into_string().ok()
}

async fn resolve_project(
    Extension(tenant): Extension<TenantScope>,
    Json(query): Json<ProjectsQuery>,
) -> Result<Json<String>, WorkbenchError> {
    let invalid_directory = || {
        error(
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidRequest,
            "workbench directory must be an existing absolute directory on the gateway",
        )
    };
    let directory = query
        .directory
        .as_deref()
        .map(FsPath::new)
        .filter(|directory| directory.is_absolute())
        .ok_or_else(invalid_directory)?;
    let canonical = tokio::fs::canonicalize(directory).await.map_err(|_| invalid_directory())?;
    if canonical.to_str().is_none()
        || !tokio::fs::metadata(&canonical).await.is_ok_and(|metadata| metadata.is_dir())
    {
        return Err(invalid_directory());
    }
    let find_project = |records: &[agent_project::Info]| {
        canonical.ancestors().find_map(|directory| registered_project_at(records, directory))
    };
    let records = agent_project::list(&tenant).await.map_err(|_| unavailable())?;
    if let Some(id) = find_project(&records) {
        let scope = project_scope(tenant.clone(), id.clone())?;
        if agent_project::project_is_accessible(&scope).await.map_err(|_| unavailable())? {
            return Ok(Json(id));
        }
        return Err(error(StatusCode::NOT_FOUND, ErrorCode::InvalidRequest, "project not found"));
    }
    if let Ok((project, _)) =
        agent_project::from_directory_with_work_properties(&tenant, &canonical, None).await
    {
        return Ok(Json(project.id.as_str().to_owned()));
    }
    let records = agent_project::accessible_projects(&tenant).await.map_err(|_| unavailable())?;
    find_project(&records).map(Json).ok_or_else(unavailable)
}

#[cfg(unix)]
async fn prefetch_hosted_statuses(
    matches_scope: impl Fn(&Session) -> bool,
    account: Option<&str>,
) -> HashMap<String, terminal::RefreshStatusOutcome> {
    let targets: Vec<_> = {
        let workbench = WORKBENCH.lock();
        workbench
            .sessions
            .values()
            .filter(|session| matches_scope(session) && session.visible_to(account))
            .filter_map(|session| {
                let pty = session.terminal.as_ref().filter(|pty| pty.is_hosted())?;
                let app_id = session
                    .needs_activity_refresh(pty)
                    .then(|| session.status_app_id().map(str::to_owned))
                    .flatten();
                Some((session.info.id.clone(), app_id, std::sync::Arc::clone(pty)))
            })
            .collect()
    };
    if targets.is_empty() {
        return HashMap::new();
    }
    tokio::task::spawn_blocking(move || {
        targets
            .into_iter()
            .map(|(id, app_id, pty)| (id, pty.query_status(app_id.as_deref())))
            .collect()
    })
    .await
    .unwrap_or_default()
}

fn attach_project_sessions(
    workbench: &mut Workbench,
    tenant: &TenantScope,
    projects: &mut [CliWorkbenchProject],
    account: Option<&str>,
) {
    #[cfg(unix)]
    attach_project_sessions_with_prefetch(workbench, tenant, projects, account, None);
    #[cfg(not(unix))]
    {
        let mut by_id: HashMap<_, _> = projects
            .iter_mut()
            .map(|project| (project.id.as_str(), &mut project.sessions))
            .collect();
        for session in
            workbench.sessions.values_mut().filter(|session| session.scope.tenant_scope() == tenant)
        {
            if session.visible_to(account)
                && let Some(sessions) = by_id.get_mut(session.scope.project_id().as_ref())
            {
                session.refresh_process_state();
                sessions.push(session.info.clone());
            }
        }
        for sessions in by_id.values_mut() {
            sessions.sort_unstable_by(|left, right| left.id.cmp(&right.id));
        }
    }
}

#[cfg(unix)]
fn attach_project_sessions_with_prefetch(
    workbench: &mut Workbench,
    tenant: &TenantScope,
    projects: &mut [CliWorkbenchProject],
    account: Option<&str>,
    mut prefetched: Option<&mut HashMap<String, terminal::RefreshStatusOutcome>>,
) {
    let mut by_id: HashMap<_, _> =
        projects.iter_mut().map(|project| (project.id.as_str(), &mut project.sessions)).collect();
    for session in
        workbench.sessions.values_mut().filter(|session| session.scope.tenant_scope() == tenant)
    {
        if session.visible_to(account)
            && let Some(sessions) = by_id.get_mut(session.scope.project_id().as_ref())
        {
            let outcome = prefetched.as_mut().and_then(|map| map.remove(&session.info.id));
            session.refresh_process_state_with(outcome);
            sessions.push(session.info.clone());
        }
    }
    for sessions in by_id.values_mut() {
        sessions.sort_unstable_by(|left, right| left.id.cmp(&right.id));
    }
}

fn collaboration_routes<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route(SESSIONS, get(list).post(start))
        .route(&format!("{SESSIONS}/{{session}}/messages"), post(send))
        .route(&format!("{SESSIONS}/{{session}}/messages/{{request}}"), get(receive))
        .route(&format!("{SESSIONS}/{{session}}/messages/{{request}}/events"), get(subscribe))
}

async fn list(
    Extension(tenant): Extension<TenantScope>,
    Path(project): Path<String>,
    employee: EmployeeRequest,
) -> Result<Json<Vec<CliWorkbenchSession>>, WorkbenchError> {
    let scope = project_scope(tenant, project)?;
    gateway_project::load_project(&scope).await.map_err(|_| not_found())?;
    let account = employee.active_scope(scope.tenant_scope());
    #[cfg(unix)]
    let mut prefetched =
        prefetch_hosted_statuses(|session| session.scope == scope, account.as_deref()).await;
    #[cfg(unix)]
    return Ok(Json(list_project_sessions_with_prefetch(
        &mut WORKBENCH.lock(),
        &scope,
        account.as_deref(),
        Some(&mut prefetched),
    )));
    #[cfg(not(unix))]
    Ok(Json(list_project_sessions(&mut WORKBENCH.lock(), &scope, account.as_deref())))
}

fn list_project_sessions(
    workbench: &mut Workbench,
    scope: &ProjectScope,
    account: Option<&str>,
) -> Vec<CliWorkbenchSession> {
    #[cfg(unix)]
    return list_project_sessions_with_prefetch(workbench, scope, account, None);
    #[cfg(not(unix))]
    {
        let mut sessions: Vec<_> = workbench
            .sessions
            .values_mut()
            .filter(|session| &session.scope == scope && session.visible_to(account))
            .map(|session| {
                session.refresh_process_state();
                session.info.clone()
            })
            .collect();
        sessions.sort_unstable_by(|a, b| a.id.cmp(&b.id));
        sessions
    }
}

#[cfg(unix)]
fn list_project_sessions_with_prefetch(
    workbench: &mut Workbench,
    scope: &ProjectScope,
    account: Option<&str>,
    mut prefetched: Option<&mut HashMap<String, terminal::RefreshStatusOutcome>>,
) -> Vec<CliWorkbenchSession> {
    let mut sessions: Vec<_> = workbench
        .sessions
        .values_mut()
        .filter(|session| &session.scope == scope && session.visible_to(account))
        .map(|session| {
            let outcome = prefetched.as_mut().and_then(|map| map.remove(&session.info.id));
            session.refresh_process_state_with(outcome);
            session.info.clone()
        })
        .collect();
    sessions.sort_unstable_by(|a, b| a.id.cmp(&b.id));
    sessions
}

fn capabilities(target: &CliWorkbenchTarget) -> CliWorkbenchCapabilities {
    let acp = matches!(target, CliWorkbenchTarget::Acp { .. });
    let has_pty = match target {
        CliWorkbenchTarget::Acp { .. } => false,
        CliWorkbenchTarget::Ssh { .. } => cfg!(unix),
        CliWorkbenchTarget::ManagedCodex { .. } => {
            cfg!(all(target_os = "macos", target_arch = "aarch64"))
        }
        _ => cfg!(target_os = "macos"),
    };
    CliWorkbenchCapabilities {
        available: acp || has_pty,
        terminal: has_pty,
        delivery: match target {
            CliWorkbenchTarget::Acp { .. } => CliWorkbenchDeliveryCapability::Structured,
            CliWorkbenchTarget::NativeCli { .. } | CliWorkbenchTarget::ManagedCodex { .. } => {
                CliWorkbenchDeliveryCapability::Draft
            }
            CliWorkbenchTarget::Shell | CliWorkbenchTarget::Ssh { .. } => {
                CliWorkbenchDeliveryCapability::Unavailable
            }
        },
    }
}

async fn start(
    Extension(tenant): Extension<TenantScope>,
    Path(project): Path<String>,
    authority: terminal::Authority,
    employee: EmployeeRequest,
    Json(request): Json<StartCliWorkbenchSession>,
) -> Result<(StatusCode, Json<CliWorkbenchSession>), WorkbenchError> {
    let scope = project_scope(tenant.clone(), project)?;
    let capabilities = capabilities(&request.target);
    authority.require_target(&request.target)?;
    if let Some(prompt) = &request.initial_prompt {
        validate_initial_prompt(&request.target, request.auto_resume, prompt)?;
    }
    if request.continue_latest {
        validate_continue_latest(&request.target, request.initial_prompt.is_some())?;
    }
    if request.auto_resume {
        if matches!(&request.target, CliWorkbenchTarget::Acp { .. }) {
            authority.require()?;
        } else {
            terminal::require_recovery_target(&authority, &request.target)?;
        }
    }
    if request.ssh_surface.is_some() && !matches!(&request.target, CliWorkbenchTarget::Ssh { .. }) {
        return Err(error(
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidRequest,
            "surface requires SSH",
        ));
    }
    if !request.valid_acp_options() {
        return Err(error(
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidRequest,
            "ACP options do not match the target or model source",
        ));
    }
    if let Some(acp) = &request.acp
        && let Some(model) = acp.model.as_deref()
    {
        if acp.model_source != AcpModelSource::SessionModel {
            return Err(error(
                StatusCode::BAD_REQUEST,
                ErrorCode::InvalidRequest,
                "model requires the session_model source",
            ));
        }
        if model.chars().any(|c| c.is_whitespace() || c.is_control())
            || !model
                .split_once('/')
                .is_some_and(|(provider, id)| !provider.is_empty() && !id.is_empty())
        {
            return Err(error(
                StatusCode::BAD_REQUEST,
                ErrorCode::InvalidRequest,
                "model must be a provider/model reference",
            ));
        }
    }
    let project = gateway_project::load_project(&scope).await.map_err(|_| not_found())?;
    let (project, recovered_checkout) = tokio::task::spawn_blocking(move || {
        let recovered_checkout = legacy_submodule_checkout(&project);
        (project, recovered_checkout)
    })
    .await
    .map_err(|_| unavailable())?;
    let directory = match request.directory {
        Some(path) if !FsPath::new(&path).is_absolute() => return Err(not_found()),
        Some(path) if path == project.worktree => recovered_checkout.unwrap_or(path),
        Some(path) => path,
        None => match recovered_checkout {
            Some(path) => path,
            None => {
                gateway_project::project_context_directory(&project).map_err(|_| unavailable())?
            }
        },
    };
    let canonical = tokio::fs::canonicalize(directory).await.map_err(|_| unavailable())?;
    let mut registered = false;
    for path in std::iter::once(&project.worktree).chain(&project.sandboxes) {
        if tokio::fs::canonicalize(path).await.is_ok_and(|path| path == canonical) {
            registered = true;
            break;
        }
    }
    if !registered || !tokio::fs::metadata(&canonical).await.is_ok_and(|info| info.is_dir()) {
        return Err(not_found());
    }
    let directory = canonical.into_os_string().into_string().map_err(|_| unavailable())?;
    if WORKBENCH.lock().sessions.values().filter(|session| session.scope == scope).count()
        >= MAX_SESSIONS_PER_PROJECT
    {
        return Err(unavailable());
    }
    let id = ordered_id::ascending(ordered_id::Prefix::Session, None).map_err(|_| {
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            ErrorCode::GatewayFailure,
            "could not allocate session ID",
        )
    })?;
    #[cfg(target_os = "macos")]
    if request.auto_resume && request.acp.is_none() {
        return recovery::start(
            scope,
            id,
            directory,
            request.target,
            request.continue_latest,
            authority,
        )
        .await;
    }
    let (CliWorkbenchTarget::Acp { agent }, Some(acp)) = (&request.target, request.acp) else {
        return terminal::start(
            scope,
            directory,
            id,
            request.target,
            request.ssh_surface,
            request.initial_prompt,
            request.continue_latest,
            authority,
        )
        .await;
    };
    let workspace = directory.clone();
    let expected_project = project.id.clone();
    let selected = agent.clone();
    let session_id = id.clone();
    let auto_resume = request.auto_resume;
    let options = acp.clone();
    let employee_scope = Host::with_tenant_instance(tenant.clone(), directory.clone(), move || {
        Box::pin(async move {
            Ok(validate_acp_start(
                &expected_project,
                &session_id,
                &selected,
                &options,
                FsPath::new(&workspace),
                auto_resume,
                &tenant,
                &employee,
            )
            .await)
        })
    })
    .await
    .map_err(|_| unavailable())??;

    #[cfg(not(target_arch = "wasm32"))]
    let child_access = if employee_scope.is_none() {
        Some(child_access::ChildAccess::start(&scope, &id).await.map_err(|_| unavailable())?)
    } else {
        None
    };
    let info = CliWorkbenchSession {
        id: id.clone(),
        project_id: project.id,
        directory,
        target: request.target,
        acp_model_source: Some(acp.model_source),
        acp_model: acp.model.clone(),
        acp_native_selection: acp.acp_native_selection.clone(),
        reasoning_effort: acp.reasoning_effort,
        state: ProcessState::Ready,
        capabilities,
        agent_activity: None,
        ssh_surface: None,
        recent_request_ids: Vec::new(),
    };
    let session = Session {
        scope,
        info,
        acp: Some(AcpSession { options: acp, employee_scope }),
        turn: None,
        #[cfg(unix)]
        terminal: None,
        #[cfg(not(target_arch = "wasm32"))]
        child_access,
    };
    #[cfg(target_os = "macos")]
    if auto_resume {
        return recovery_acp::start(session, authority).await;
    }
    insert_session(session, None)
}

fn validate_initial_prompt(
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))] target: &CliWorkbenchTarget,
    auto_resume: bool,
    prompt: &str,
) -> Result<(), WorkbenchError> {
    let invalid = |message| error(StatusCode::BAD_REQUEST, ErrorCode::InvalidRequest, message);
    #[cfg(not(target_arch = "wasm32"))]
    let supported = matches!(target, CliWorkbenchTarget::NativeCli { app_id }
        if gateway_agent_apps::launch::workbench_supports_initial_prompt(app_id));
    #[cfg(target_arch = "wasm32")]
    let supported = false;
    if auto_resume || !supported {
        return Err(invalid(
            "initial prompt requires a new native terminal that supports startup prompts",
        ));
    }
    if prompt.trim().is_empty() || prompt.len() > MAX_TEXT || prompt.contains('\0') {
        return Err(invalid("invalid native terminal initial prompt"));
    }
    Ok(())
}

fn validate_continue_latest(
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))] target: &CliWorkbenchTarget,
    has_initial_prompt: bool,
) -> Result<(), WorkbenchError> {
    let invalid = |message| error(StatusCode::BAD_REQUEST, ErrorCode::InvalidRequest, message);
    #[cfg(not(target_arch = "wasm32"))]
    let supported = matches!(target, CliWorkbenchTarget::NativeCli { app_id }
        if gateway_agent_apps::launch::workbench_supports_continue(app_id));
    #[cfg(target_arch = "wasm32")]
    let supported = false;
    if has_initial_prompt || !supported {
        return Err(invalid(
            "continue_latest requires a native terminal target that supports conversation continuation",
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn validate_acp_start(
    expected_project: &str,
    session_id: &str,
    selected: &str,
    options: &CliWorkbenchAcpOptions,
    workspace: &FsPath,
    auto_resume: bool,
    tenant: &TenantScope,
    employee: &EmployeeRequest,
) -> Result<Option<String>, WorkbenchError> {
    use session_engine::admission::EmployeeAdmission;
    let source = options.model_source;
    let invalid = |message| error(StatusCode::BAD_REQUEST, ErrorCode::InvalidRequest, message);
    if agent_project::instance::project().is_none_or(|actual| actual.id != expected_project) {
        return Err(not_found());
    }
    let profile = Host::agent(selected).await.ok_or_else(not_found)?;
    let config_agent_profile::AgentRuntime::Acp { backend } = profile.runtime else {
        return Err(invalid("ACP profile required"));
    };
    if options.acp_native_selection.as_ref().is_some_and(|selection| selection.backend != backend) {
        return Err(invalid("ACP native selection backend mismatch"));
    }
    if source == AcpModelSource::CliLocal && profile.force_model_selection {
        return Err(invalid("ACP profile requires its bound gateway model"));
    }
    if auto_resume
        && (backend == acp_agent_registry::EMPLOYEE_ACP_BACKEND
            || acp_client::AcpClient::ensure_desktop_native_access(&backend, false).is_err())
    {
        return Err(invalid("ACP recovery is unavailable for this profile"));
    }
    let employee_backend = backend == acp_agent_registry::EMPLOYEE_ACP_BACKEND;
    if !employee_backend
        && !llm_runtime::acp::model_source::drivers::capabilities(&backend)
            .contains(&AcpModelSourceCapability::Supported { source })
    {
        return Err(invalid("ACP model source unavailable"));
    }
    let authorization = match (&options.employee_target, employee_backend) {
        (Some(_), true)
            if selected == acp_agent_registry::EMPLOYEE_ACP_PROFILE
                && source == AcpModelSource::CliLocal
                && options.model.is_none() =>
        {
            Some(employee.authorize(tenant).await?)
        }
        (None, false) => None,
        _ => return Err(invalid("employee target and ACP profile do not match")),
    };
    let admission = match &authorization {
        Some(auth) => EmployeeAdmission::Verified {
            target: options.employee_target.as_ref(),
            account_scope: &auth.account_scope,
        },
        None => EmployeeAdmission::Unverified,
    };
    Host::prepare_binding(
        session_id,
        Some(selected),
        options.model.as_deref(),
        workspace,
        admission,
    )
    .await
    .and_then(|(binding, _)| binding.validate_selection(Some(selected), Some(&backend)))
    .map_err(|_| invalid("ACP profile unavailable"))?;
    if let Some(effort) = options.reasoning_effort {
        let (provider, model) = options
            .model
            .as_deref()
            .filter(|_| source == AcpModelSource::SessionModel)
            .and_then(|model| model.split_once('/'))
            .ok_or_else(|| invalid("reasoning effort requires a session model"))?;
        let entry = crate::provider::provider::get_model(provider, model)
            .await
            .map_err(|_| invalid("ACP model unavailable"))?;
        let level = json!(effort);
        if !entry.capabilities.reasoning
            || !model_reasoning::reasoning_levels(
                &entry.api.id,
                &entry.api.adapter,
                &entry.provider_id,
                &entry.api.url,
                entry.capabilities.reasoning_options.as_deref(),
            )
            .iter()
            .any(|value| level.as_str() == Some(value.as_str()))
        {
            return Err(invalid("reasoning effort unavailable for this model"));
        }
    }
    Ok(authorization.map(|auth| auth.account_scope))
}

fn insert_session(
    session: Session,
    authority: Option<&terminal::Authority>,
) -> Result<(StatusCode, Json<CliWorkbenchSession>), WorkbenchError> {
    let mut workbench = WORKBENCH.lock();
    if let Some(authority) = authority {
        authority.require_target(&session.info.target)?;
    }
    if workbench.sessions.values().filter(|other| other.scope == session.scope).count()
        >= MAX_SESSIONS_PER_PROJECT
    {
        return Err(unavailable());
    }
    let info = session.info.clone();
    workbench.sessions.insert(info.id.clone(), session);
    Ok((StatusCode::CREATED, Json(info)))
}

async fn stop(
    Extension(tenant): Extension<TenantScope>,
    Path((project, session_id)): Path<(String, String)>,
    #[cfg(unix)] authority: terminal::Authority,
    employee: EmployeeRequest,
) -> Result<Json<CliWorkbenchSession>, WorkbenchError> {
    let account = employee.active_scope(&tenant);
    let scope = project_scope(tenant, project)?;
    #[cfg(target_os = "macos")]
    if let Some(session) = recovery::stop(&authority, &scope, &session_id).await? {
        return Ok(Json(session));
    }
    let mut workbench = WORKBENCH.lock();
    #[cfg(target_os = "macos")]
    if workbench.acp_recovery.contains_key(&session_id) {
        workbench.session_mut(&scope, &session_id)?;
        authority.require()?;
    }
    let session = workbench.session_mut(&scope, &session_id)?;
    if !session.visible_to(account.as_deref()) {
        return Err(not_found());
    }
    #[cfg(unix)]
    if session.info.capabilities.terminal {
        authority.require_target(&session.info.target)?;
        return Ok(Json(terminal::stop(session)));
    }
    Ok(Json(stop_acp(session, session_id)))
}

fn stop_acp(session: &mut Session, session_id: String) -> CliWorkbenchSession {
    if !matches!(session.info.state, ProcessState::Exited | ProcessState::Stopping) {
        session.info.state = ProcessState::Stopping;
        session.revoke_child_access();
        if let Some(turn) = &session.turn {
            turn.cancel.cancel();
        } else {
            let directory = session.info.directory.clone();
            tokio::spawn(close_session(
                session.scope.tenant_scope().clone(),
                session_id,
                directory,
            ));
        }
    }
    session.info.clone()
}

async fn close_session(tenant: TenantScope, session_id: String, directory: String) {
    let closed = llm_runtime::acp::session::close_logical_session(&tenant, &session_id, &directory)
        .await
        .is_ok();
    let update = move || {
        let mut workbench = WORKBENCH.lock();
        let Some(session) = workbench.sessions.get_mut(&session_id) else { return };
        session.info.state = if closed { ProcessState::Exited } else { ProcessState::Disconnected };
        #[cfg(target_os = "macos")]
        if closed {
            let scope = session.scope.clone();
            if let Some(tracked) = workbench.acp_recovery.get(&session_id) {
                tracked.release_stopped(&scope, &session_id);
            }
        }
    };
    #[cfg(target_os = "macos")]
    let _ = tokio::task::spawn_blocking(update).await;
    #[cfg(not(target_os = "macos"))]
    update();
}

async fn send(
    Extension(tenant): Extension<TenantScope>,
    Path((project, session_id)): Path<(String, String)>,
    employee: EmployeeRequest,
    Json(request): Json<SendCliWorkbenchMessage>,
) -> Result<Json<CliWorkbenchMessage>, WorkbenchError> {
    if request.request_id.is_empty()
        || request.request_id.len() > 128
        || !request
            .request_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(error(
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidRequest,
            "invalid workbench message",
        ));
    }
    let scope = project_scope(tenant, project)?;
    let bound =
        WORKBENCH.lock().session_mut(&scope, &session_id)?.employee_scope().map(str::to_owned);
    let authorization = if let Some(bound) = bound {
        let auth = employee.authorize(scope.tenant_scope()).await?;
        if auth.account_scope != bound || auth.revoked.is_cancelled() {
            return Err(employee::unauthorized());
        }
        Some(auth)
    } else {
        None
    };
    #[cfg(target_os = "macos")]
    {
        let local = chatgpt::local();
        return recovery::blocking(move || {
            chatgpt::with_local_sync(local, || {
                send_message(scope, session_id, request, authorization)
            })
        })
        .await;
    }
    #[cfg(not(target_os = "macos"))]
    send_message(scope, session_id, request, authorization)
}

fn send_message(
    scope: ProjectScope,
    session_id: String,
    request: SendCliWorkbenchMessage,
    authorization: Option<EmployeeAuthorization>,
) -> Result<Json<CliWorkbenchMessage>, WorkbenchError> {
    let key = (scope.clone(), request.request_id.clone());
    let text_hash: [u8; 32] = Sha256::digest(request.text.as_bytes()).into();
    let mut workbench = WORKBENCH.lock();
    let session = workbench.session_mut(&scope, &session_id)?;
    if session.employee_scope() != authorization.as_ref().map(|auth| auth.account_scope.as_str()) {
        return Err(employee::unauthorized());
    }
    if let Some(delivery) = workbench.deliveries.get(&key) {
        let previous = delivery.updates.borrow();
        if delivery.text_hash != text_hash || previous.id.target_session_id != session_id {
            return Err(error(
                StatusCode::CONFLICT,
                ErrorCode::RequestConflict,
                "request ID already used",
            ));
        }
        return Ok(Json(previous.clone()));
    }
    if request.text.trim().is_empty() || request.text.len() > MAX_TEXT {
        return Err(error(
            StatusCode::BAD_REQUEST,
            ErrorCode::InvalidRequest,
            "invalid workbench message text",
        ));
    }
    if workbench.deliveries.keys().filter(|(project, _)| project == &scope).count()
        >= MAX_REQUESTS_PER_PROJECT
    {
        return Err(unavailable());
    }
    let pending_drafts = workbench
        .deliveries
        .iter()
        .filter(|((project, _), delivery)| project == &scope && delivery.draft.is_some())
        .count();
    #[cfg(not(target_arch = "wasm32"))]
    if workbench.native_edits.contains(&session_id) {
        return Err(error(StatusCode::CONFLICT, ErrorCode::Busy, "ACP options are being updated"));
    }
    let session = workbench.session_mut(&scope, &session_id)?;
    let delivery = session.info.capabilities.delivery;
    if delivery == CliWorkbenchDeliveryCapability::Unavailable {
        return Err(unavailable());
    }
    let draft = delivery == CliWorkbenchDeliveryCapability::Draft;
    session.refresh_process_state();
    match session.info.state {
        ProcessState::Ready => {}
        ProcessState::WaitingForApproval => {
            return Err(error(
                StatusCode::CONFLICT,
                ErrorCode::AwaitingApproval,
                "workbench target is waiting for approval",
            ));
        }
        ProcessState::Running if draft => {}
        ProcessState::Running => {
            return Err(error(StatusCode::CONFLICT, ErrorCode::Busy, "workbench target is busy"));
        }
        ProcessState::Exited | ProcessState::Stopping => {
            return Err(error(StatusCode::GONE, ErrorCode::Closed, "workbench target is closed"));
        }
        ProcessState::Disconnected => {
            return Err(error(
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorCode::Disconnected,
                "workbench target disconnected",
            ));
        }
    }
    let message = CliWorkbenchMessage {
        id: CliWorkbenchMessageId {
            request_id: request.request_id,
            sender_user_id: scope.tenant_scope().user_id().as_ref().to_owned(),
            target_session_id: session_id.clone(),
        },
        turn_id: uuid::Uuid::new_v4().to_string(),
        state: if draft { MessageState::PendingSubmission } else { MessageState::Accepted },
        manual_submission: draft,
        revision: 1,
        approval_request_id: None,
        approval_history: Vec::new(),
        assistant_message_id: None,
        output: String::new(),
        transcript: None,
        output_truncated: false,
        error: None,
    };
    let (updates, receiver) = watch::channel(message.clone());
    if draft {
        if pending_drafts >= drafts::MAX_PENDING_PER_PROJECT {
            return Err(error(StatusCode::CONFLICT, ErrorCode::Busy, "too many pending drafts"));
        }
        workbench.deliveries.insert(
            key,
            Delivery {
                text_hash,
                updates: receiver,
                draft: Some(drafts::Draft { text: request.text, updates }),
            },
        );
        return Ok(Json(message));
    }
    let CliWorkbenchTarget::Acp { agent } = &session.info.target else { return Err(unavailable()) };
    let directory = session.info.directory.clone();
    let agent = agent.clone();
    let acp = session.acp.as_ref().ok_or_else(unavailable)?.options.clone();
    #[cfg(target_os = "macos")]
    if let Some(tracked) = workbench.acp_recovery.get_mut(&session_id) {
        tracked.begin_turn(&scope, &session_id, &message.id.request_id)?;
    }
    let session = workbench.session_mut(&scope, &session_id)?;
    let recent = &mut session.info.recent_request_ids;
    if recent.len() == RECENT_REQUESTS_PER_SESSION {
        recent.remove(0);
    }
    recent.push(message.id.request_id.clone());
    let cancel = CancellationToken::new();
    session.info.state = ProcessState::Running;
    session.turn = Some(Turn {
        id: message.turn_id.clone(),
        updates,
        cancel: cancel.clone(),
        #[cfg(not(target_arch = "wasm32"))]
        chatgpt_local: chatgpt::local(),
        assistant_message_id: None,
        pending_approvals: Vec::new(),
    });
    workbench.deliveries.insert(key, Delivery { text_hash, updates: receiver, draft: None });
    let turn = run_turn(
        scope,
        session_id,
        directory,
        agent,
        acp,
        authorization,
        message.turn_id.clone(),
        request.text,
        cancel,
    );
    #[cfg(not(target_arch = "wasm32"))]
    chatgpt::spawn_with_local(turn);
    #[cfg(target_arch = "wasm32")]
    tokio::spawn(turn);
    Ok(Json(message))
}

async fn receive(
    Extension(tenant): Extension<TenantScope>,
    Path((project, session, request)): Path<(String, String, String)>,
    employee: EmployeeRequest,
) -> Result<Json<CliWorkbenchMessage>, WorkbenchError> {
    let scope = project_scope(tenant, project)?;
    let account = employee.active_scope(scope.tenant_scope());
    let workbench = WORKBENCH.lock();
    let result =
        workbench.delivery(scope, &session, request, account.as_deref())?.updates.borrow().clone();
    Ok(Json(result))
}

#[derive(Deserialize)]
struct SubscriptionQuery {
    #[serde(default)]
    after_revision: u64,
}

async fn subscribe(
    Extension(tenant): Extension<TenantScope>,
    Path((project, session, request)): Path<(String, String, String)>,
    employee: EmployeeRequest,
    Query(query): Query<SubscriptionQuery>,
) -> Result<Json<CliWorkbenchMessage>, WorkbenchError> {
    let scope = project_scope(tenant, project)?;
    let account = employee.active_scope(scope.tenant_scope());
    let mut updates = WORKBENCH
        .lock()
        .delivery(scope.clone(), &session, request, account.as_deref())?
        .updates
        .clone();
    let _ = tokio::time::timeout(
        SUBSCRIPTION_WAIT,
        updates.wait_for(|message| message.revision > query.after_revision || message.is_settled()),
    )
    .await;
    if account.is_some() && employee.active_scope(scope.tenant_scope()) != account {
        return Err(employee::unauthorized());
    }
    let result = updates.borrow().clone();
    Ok(Json(result))
}

fn with_turn(session_id: &str, turn_id: &str, update: impl FnOnce(&Turn)) {
    if let Some(turn) =
        WORKBENCH.lock().sessions.get(session_id).and_then(|session| session.turn.as_ref())
        && turn.id == turn_id
    {
        update(turn);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn acp_child_context(
    tenant: &TenantScope,
    session_id: &str,
    assistant_id: &str,
    directory: &FsPath,
) -> Option<String> {
    let workbench = WORKBENCH.lock();
    let session = workbench.sessions.get(session_id)?;
    if session.scope.tenant_scope() != tenant
        || FsPath::new(&session.info.directory) != directory
        || session.turn.as_ref()?.assistant_message_id.as_deref() != Some(assistant_id)
    {
        return None;
    }

    session.child_access.as_ref().map(|access| access.context().to_owned())
}

pub(crate) fn bind_assistant_message(
    tenant: &TenantScope,
    session_id: &str,
    turn_id: &str,
    assistant_id: &str,
) {
    let mut workbench = WORKBENCH.lock();
    if let Some(session) = workbench.sessions.get_mut(session_id)
        && session.scope.tenant_scope() == tenant
        && let Some(turn) = &mut session.turn
        && turn.id == turn_id
        && turn.assistant_message_id.is_none()
    {
        turn.assistant_message_id = Some(assistant_id.into());
        turn.update(|message| {
            message.assistant_message_id = Some(assistant_id.into());
            true
        });
    }
}

pub(crate) fn approval_changed(
    tenant: &TenantScope,
    session_id: &str,
    assistant_id: Option<&str>,
    request_id: &str,
    pending: bool,
) {
    let mut workbench = WORKBENCH.lock();
    let Some(session) = workbench.sessions.get_mut(session_id) else { return };
    if session.scope.tenant_scope() != tenant || session.info.state == ProcessState::Stopping {
        return;
    }
    let Some(turn) = session.turn.as_mut() else { return };
    if assistant_id.is_none() || turn.assistant_message_id.as_deref() != assistant_id {
        return;
    }
    if pending {
        turn.pending_approvals.push(request_id.into());
    } else {
        turn.pending_approvals.retain(|id| id != request_id);
    }
    let current = turn.pending_approvals.first();
    let (process, message_state) = if current.is_some() {
        (ProcessState::WaitingForApproval, MessageState::WaitingForApproval)
    } else {
        (ProcessState::Running, MessageState::Submitted)
    };
    session.info.state = process;
    turn.update(|message| {
        message.state = message_state;
        message.approval_request_id = current.cloned();
        if pending && message.approval_history.len() < 64 {
            message.approval_history.push(request_id.into());
        }
        true
    });
}

fn turn_options(acp: &CliWorkbenchAcpOptions, directory: &str, turn_id: &str) -> Value {
    let mut options = json!({ (TURN_OPTION): turn_id, "cwd": directory });
    if let Some(selection) = &acp.acp_native_selection {
        options["acp_native_selection"] = json!(selection);
    }
    options
}

#[allow(clippy::too_many_arguments)]
async fn run_turn(
    scope: ProjectScope,
    session_id: String,
    directory: String,
    agent: String,
    acp: CliWorkbenchAcpOptions,
    authorization: Option<EmployeeAuthorization>,
    turn_id: String,
    text: String,
    cancel: CancellationToken,
) {
    let tenant = scope.tenant_scope().clone();
    let options = turn_options(&acp, &directory, &turn_id);
    let body = GatewayChatStreamRequest {
        session_id: Some(session_id.clone().into()),
        agent: Some(agent),
        acp_model_source: acp.model_source,
        model: acp.model,
        reasoning_effort: acp.reasoning_effort,
        messages: vec![json!({ "role": "user", "content": text })],
        options: Some(options),
        ..Default::default()
    };
    let root = directory.clone();
    let employee_stop = authorization.as_ref().map(|auth| auth.stop.clone());
    let producer_cancel =
        authorization.as_ref().map_or_else(|| cancel.clone(), |auth| auth.revoked.child_token());
    let abort = producer_cancel.clone();
    let deadline = tokio::time::Instant::now() + TURN_TIMEOUT;
    #[cfg(test)]
    let replay = acp_activity_tests::take_stream(&session_id);
    let start = Host::with_tenant_instance(tenant.clone(), root.clone(), move || {
        Box::pin(async move {
            if agent_project::instance::project()
                .is_none_or(|actual| actual.id != scope.project_id().as_ref())
                || !tokio::fs::canonicalize(&root)
                    .await
                    .is_ok_and(|actual| actual.as_path() == FsPath::new(&root))
            {
                return Err(gateway_types::ApiError::not_found("project context changed"));
            }
            #[cfg(test)]
            if let Some(events) = replay {
                return Ok(events);
            }
            if let Some(auth) = authorization {
                return gateway_session::stream::start_employee_chat_stream::<Host>(
                    tenant,
                    root,
                    body,
                    auth,
                    producer_cancel,
                )
                .await;
            }
            gateway_session::stream::start_gateway_chat_stream::<Host>(
                tenant,
                root,
                body,
                None,
                Some(producer_cancel),
            )
            .await
        })
    });
    let started = tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(ErrorCode::Cancelled),
        result = tokio::time::timeout_at(deadline, start) => match result {
            Ok(result) => result.map_err(|_| ErrorCode::Unavailable),
            Err(_) => Err(ErrorCode::TimedOut),
        },
    };
    let result = match started {
        Ok(mut events) => {
            with_turn(&session_id, &turn_id, |turn| {
                turn.update(|message| {
                    if message.state != MessageState::Accepted {
                        return false;
                    }
                    message.state = MessageState::Submitted;
                    true
                })
            });
            let result = tokio::select! {
                biased;
                _ = cancel.cancelled() => Err(ErrorCode::Cancelled),
                result = tokio::time::timeout_at(deadline, collect_turn(&session_id, &turn_id, &mut events)) => {
                    result.unwrap_or(Err(ErrorCode::TimedOut))
                }
            };
            if matches!(result, Err(ErrorCode::Cancelled | ErrorCode::TimedOut)) {
                if let Some(stop) = &employee_stop {
                    stop.cancel();
                } else {
                    cancel.cancel();
                }
                if tokio::time::timeout(SHUTDOWN_TIMEOUT, async {
                    while events.recv().await.is_some() {}
                })
                .await
                .is_err()
                {
                    abort.cancel();
                }
            }
            result
        }
        Err(code) => {
            abort.cancel();
            cancel.cancel();
            Err(code)
        }
    };
    #[cfg(target_os = "macos")]
    let close = {
        let id = session_id.clone();
        tokio::task::spawn_blocking(move || finish_turn(&id, &turn_id, result)).await.ok().flatten()
    };
    #[cfg(not(target_os = "macos"))]
    let close = finish_turn(&session_id, &turn_id, result);
    if let Some(tenant) = close {
        close_session(tenant, session_id, directory).await;
    }
}

async fn collect_turn(
    session_id: &str,
    turn_id: &str,
    events: &mut tokio::sync::mpsc::UnboundedReceiver<Value>,
) -> Result<String, ErrorCode> {
    let mut reason = None;
    let mut result = None;
    while let Some(payload) = events.recv().await {
        let kind = payload["type"].as_str();
        if payload["session_id"].as_str().is_some_and(|id| id != session_id) {
            continue;
        }
        if result.is_some()
            && !(kind == Some("chat.error")
                && payload["error"]
                    .as_str()
                    .is_some_and(|error| error.contains("execution shutdown unconfirmed")))
        {
            continue;
        }
        match kind {
            Some("chat.step_start") => reason = None,
            Some("chat.step_finish") => {
                reason = payload["finish_reason"].as_str().map(str::to_owned)
            }
            Some("chat.delta") => {
                if let Some(delta) = payload["delta"].as_str() {
                    with_turn(session_id, turn_id, |turn| {
                        turn.update(|message| append_output(message, delta))
                    });
                }
            }
            Some("chat.tool") => {
                if let Some(tool) = normalize_chat_tool_event(&payload) {
                    with_turn(session_id, turn_id, |turn| {
                        turn.update(|message| append_tool_update(message, tool))
                    });
                }
            }
            Some("chat.done") => {
                if let Some(assistant_id) = payload["message_id"].as_str()
                    && !owns_assistant_message(session_id, turn_id, assistant_id)
                {
                    continue;
                }
                result = Some(match (reason.as_deref(), payload["message_id"].as_str()) {
                    (Some("cancelled"), _) => Err(ErrorCode::Cancelled),
                    (Some(reason), Some(message))
                        if crate::session::runtime::is_successful_finish_reason(Some(reason)) =>
                    {
                        Ok(message.into())
                    }
                    _ => Err(ErrorCode::TurnFailed),
                });
            }
            Some("chat.error") => {
                let error = payload["error"].as_str().unwrap_or_default();
                result = Some(Err(
                    if error.contains("execution shutdown unconfirmed")
                        || error.contains("stream 异常结束")
                        || error.contains("connection closed")
                        || error.contains("ACP client actor is unavailable")
                    {
                        ErrorCode::Disconnected
                    } else {
                        ErrorCode::TurnFailed
                    },
                ));
            }
            _ => {}
        }
    }
    result.unwrap_or(Err(ErrorCode::Disconnected))
}

fn owns_assistant_message(session_id: &str, turn_id: &str, assistant_id: &str) -> bool {
    let mut current = false;
    with_turn(session_id, turn_id, |turn| {
        current = turn.assistant_message_id.as_deref() == Some(assistant_id);
    });
    current
}

fn append_output(message: &mut CliWorkbenchMessage, delta: &str) -> bool {
    if message.output_truncated || delta.is_empty() {
        return false;
    }
    let available = MAX_OUTPUT - message.output.len();
    let end = delta.floor_char_boundary(available);
    message.output.push_str(&delta[..end]);
    if let Some(transcript) = &mut message.transcript {
        transcript.push_str(&delta[..end]);
    }
    message.output_truncated = end < delta.len();
    true
}

fn append_tool_update(message: &mut CliWorkbenchMessage, mut tool: GatewayChatToolEvent) -> bool {
    let text = message.transcript.as_deref().unwrap_or(&message.output);
    let separator = !text.is_empty() && !text.ends_with('\n');
    let tool_bytes = text.len() - message.output.len() + usize::from(separator);
    let available = MAX_OUTPUT.saturating_sub(tool_bytes);
    let mut block = tool.legacy_delta();
    if block.len() > available {
        tool.payload = json!({
            "toolCallId": tool.call_id,
            "status": tool.payload["status"],
            "title": tool.payload["title"].as_str().unwrap_or(&tool.name),
            "input": "",
        });
        block = tool.legacy_delta();
        if block.len() > available {
            return false;
        }
    }
    let transcript = message.transcript.get_or_insert_with(|| message.output.clone());
    if separator {
        transcript.push('\n');
    }
    transcript.push_str(&block);
    true
}

fn finish_turn(
    session_id: &str,
    turn_id: &str,
    result: Result<String, ErrorCode>,
) -> Option<TenantScope> {
    let mut workbench = WORKBENCH.lock();
    let session = workbench.sessions.get_mut(session_id)?;
    let turn = session.turn.as_ref()?;
    if turn.id != turn_id {
        return None;
    }
    let stopping = session.info.state == ProcessState::Stopping;
    let result = if stopping { Err(ErrorCode::Cancelled) } else { result };
    turn.update(|message| {
        message.approval_request_id = None;
        match result {
            Ok(assistant) if turn.assistant_message_id.as_ref() == Some(&assistant) => {
                message.state = MessageState::Completed;
                message.assistant_message_id = Some(assistant);
            }
            result => {
                message.state = MessageState::Failed;
                message.error = Some(result.err().unwrap_or(ErrorCode::Disconnected));
            }
        }
        true
    });
    let disconnected = matches!(
        turn.updates.borrow().error,
        Some(ErrorCode::Disconnected | ErrorCode::TimedOut | ErrorCode::Unavailable)
    );
    session.turn = None;
    if stopping {
        return Some(session.scope.tenant_scope().clone());
    }
    if disconnected {
        session.info.state = ProcessState::Disconnected;
        session.revoke_child_access();
    } else {
        session.info.state = ProcessState::Ready;
    }
    #[cfg(target_os = "macos")]
    {
        let scope = session.scope.clone();
        if let Some(tracked) = workbench.acp_recovery.get(session_id) {
            tracked.settle(&scope, session_id, disconnected);
        }
    }
    None
}

#[cfg(test)]
#[path = "cli_workbench/native_tests.rs"]
mod native_tests;

#[cfg(test)]
mod acp_activity_tests;
