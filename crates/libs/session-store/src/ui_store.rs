#[cfg(not(target_arch = "wasm32"))]
use crate::store::{FirstResponseCommit, SessionMessageDeltaResult, SessionStore};
use crate::ui_config::{
    load_app_config, load_app_config_result, runtime_settings_store, set_config_field,
};
use agent_project as project;
#[cfg(not(target_arch = "wasm32"))]
use anyhow::{Context, Result};
use serde::Serialize;
use session_info as agent_session;
pub use session_ui_types::{
    ChatMessage, ChatRole, ChatSession, ChatSessionMeta, ChatSessionStep, SessionMessageDelta,
    SessionMessagePage, SessionMessageRecord, SessionTodoItem, ThinkTiming, TokenUsage, ToolTiming,
};
use std::collections::HashSet;
#[cfg(not(target_arch = "wasm32"))]
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::Mutex;
use vw_api_transport::id::TenantScope;
#[cfg(not(target_arch = "wasm32"))]
use {vw_api_transport::id::ProjectId, vw_api_transport::id::ProjectScope};

use session_artifact_store as ui_store;
use session_paths as path;

#[cfg(not(target_arch = "wasm32"))]
use agent_database::GlobalDatabase;

static SESSION_SCOPE: LazyLock<Mutex<Option<String>>> = LazyLock::new(|| Mutex::new(None));
static USER_SESSION_SCOPES: LazyLock<Mutex<std::collections::HashMap<TenantScope, String>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));
static TASK_STATE_WRITE: Mutex<()> = Mutex::new(());
static PINNED_THREADS_WRITE: Mutex<()> = Mutex::new(());
static WRITTEN_SCOPE_PROJECT_METADATA: LazyLock<Mutex<HashSet<(PathBuf, String)>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));
static ENSURED_SCOPE_PROJECT_METADATA: LazyLock<Mutex<HashSet<(PathBuf, String)>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

fn visible_task_state_namespace(tenant: &TenantScope, project_id: &str) -> String {
    let project_scope_key = path::session_scope_key(project_id);
    let user_id = tenant.user_id().as_ref();
    if user_id == vw_api_transport::DEFAULT_USER_ID {
        format!("desktop.visible_task_state.{project_scope_key}")
    } else {
        format!(
            "desktop.visible_task_state.{}.{project_scope_key}",
            path::session_scope_key(user_id)
        )
    }
}

fn pinned_threads_scope(tenant: &TenantScope, project_id: &str) -> String {
    let scope = ui_store::pinned_threads_scope(
        tenant.platform_id().as_ref(),
        tenant.company_id().as_ref(),
        project_id,
    );
    if tenant.user_id().as_ref() == vw_api_transport::DEFAULT_USER_ID {
        return scope;
    }
    serde_json::json!([tenant.user_id(), scope]).to_string()
}

pub fn load_pinned_threads(
    tenant: &TenantScope,
    project_id: &str,
) -> anyhow::Result<HashSet<String>> {
    anyhow::ensure!(!project_id.trim().is_empty(), "project_id must be non-empty");
    ui_store::load_pinned_threads(data_dir(), &pinned_threads_scope(tenant, project_id))
        .map_err(Into::into)
}

pub fn set_thread_pinned(
    tenant: &TenantScope,
    project_id: &str,
    thread_id: &str,
    pinned: bool,
) -> anyhow::Result<bool> {
    anyhow::ensure!(!project_id.trim().is_empty(), "project_id must be non-empty");
    anyhow::ensure!(!thread_id.trim().is_empty(), "thread_id must be non-empty");
    let _guard = PINNED_THREADS_WRITE.lock().unwrap_or_else(|error| error.into_inner());
    ui_store::set_thread_pinned(
        data_dir(),
        &pinned_threads_scope(tenant, project_id),
        thread_id,
        pinned,
    )?;
    Ok(load_pinned_threads(tenant, project_id)?.contains(thread_id))
}

pub fn save_visible_task_state(
    tenant: &TenantScope,
    project_id: &str,
    snapshot: &session_port::task_session::TaskSessionSnapshot,
) -> anyhow::Result<()> {
    let _guard = TASK_STATE_WRITE.lock().unwrap_or_else(|error| error.into_inner());
    let store = runtime_settings_store()?;
    let namespace = visible_task_state_namespace(tenant, project_id);
    let payload = serde_json::to_string(snapshot)?;
    store.upsert(tenant, &namespace, &snapshot.task_session_id, &payload)?;
    Ok(())
}

pub fn load_visible_task_states(
    tenant: &TenantScope,
    project_id: &str,
) -> anyhow::Result<
    std::collections::HashMap<String, session_port::task_session::TaskSessionSnapshot>,
> {
    let mut states: std::collections::HashMap<
        String,
        session_port::task_session::TaskSessionSnapshot,
    > = {
        let legacy_key = format!("visible_task_states:{project_id}");
        load_app_config_result(tenant)?
            .get(&legacy_key)
            .and_then(serde_json::Value::as_object)
            .map(|legacy_states| {
                legacy_states
                    .iter()
                    .filter_map(|(id, value)| {
                        serde_json::from_value(value.clone()).ok().map(|state| (id.clone(), state))
                    })
                    .collect()
            })
            .unwrap_or_default()
    };

    let store = runtime_settings_store()?;
    let namespace = visible_task_state_namespace(tenant, project_id);
    for setting in store.list(tenant, &namespace)? {
        if let Ok(state) = serde_json::from_str::<session_port::task_session::TaskSessionSnapshot>(
            &setting.payload_json,
        ) {
            states.insert(setting.config_key, state);
        }
    }
    Ok(states)
}
static SESSION_DATA_DIR: LazyLock<PathBuf> = LazyLock::new(resolve_session_data_dir);
#[cfg(not(target_arch = "wasm32"))]
static RUNTIME_SESSION_STORE: LazyLock<Mutex<Option<SessionStore>>> =
    LazyLock::new(|| Mutex::new(None));

tokio::task_local! {
    static SESSION_TENANT_SCOPE: TenantScope;
}

pub async fn with_tenant_scope<T>(
    tenant: TenantScope,
    future: impl std::future::Future<Output = T>,
) -> T {
    SESSION_TENANT_SCOPE.scope(tenant, future).await
}

pub fn with_tenant_scope_sync<T>(tenant: TenantScope, operation: impl FnOnce() -> T) -> T {
    SESSION_TENANT_SCOPE.sync_scope(tenant, operation)
}

pub fn explicit_tenant_scope() -> Option<TenantScope> {
    SESSION_TENANT_SCOPE.try_with(Clone::clone).ok()
}

pub fn current_tenant_scope() -> TenantScope {
    SESSION_TENANT_SCOPE.try_with(Clone::clone).unwrap_or_default()
}

#[cfg(all(not(target_arch = "wasm32"), test))]
thread_local! {
    static TEST_SESSION_STORE: std::cell::RefCell<Option<SessionStore>> = const {
        std::cell::RefCell::new(None)
    };
}

#[cfg(all(not(target_arch = "wasm32"), test))]
struct TestSessionStoreOverride {
    previous: Option<SessionStore>,
}

#[cfg(all(not(target_arch = "wasm32"), test))]
impl Drop for TestSessionStoreOverride {
    fn drop(&mut self) {
        TEST_SESSION_STORE.with(|slot| {
            *slot.borrow_mut() = self.previous.take();
        });
    }
}

#[cfg(all(not(target_arch = "wasm32"), test))]
fn override_session_store_for_test(store: SessionStore) -> TestSessionStoreOverride {
    let previous = TEST_SESSION_STORE.with(|slot| slot.borrow_mut().replace(store));
    TestSessionStoreOverride { previous }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScopeProjectMetadata {
    scope: String,
    scope_key: String,
    project_id: String,
    directory: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    vcs: Option<project::Vcs>,
    sandboxes: Vec<String>,
    time: project::TimeInfo,
}

impl ScopeProjectMetadata {
    fn from_project(scope: &str, info: &project::Info) -> Self {
        Self {
            scope: scope.to_string(),
            scope_key: path::session_scope_key(scope),
            project_id: info.id.clone(),
            directory: info.worktree.clone(),
            name: info.name.clone(),
            vcs: info.vcs.clone(),
            sandboxes: info.sandboxes.clone(),
            time: info.time.clone(),
        }
    }
}

fn session_scope() -> Option<String> {
    let tenant = current_tenant_scope();
    if tenant.user_id().as_ref() != vw_api_transport::DEFAULT_USER_ID {
        return USER_SESSION_SCOPES
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&tenant)
            .cloned();
    }
    SESSION_SCOPE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn current_session_scope() -> Option<String> {
    session_scope()
}

pub fn set_session_scope(path: Option<&str>) {
    let tenant = current_tenant_scope();
    if tenant.user_id().as_ref() != vw_api_transport::DEFAULT_USER_ID {
        let mut scopes = USER_SESSION_SCOPES.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(path) = path {
            scopes.insert(tenant, path.to_owned());
        } else {
            scopes.remove(&tenant);
        }
        return;
    }
    let mut lock = SESSION_SCOPE.lock().unwrap_or_else(|e| e.into_inner());
    *lock = path.map(|s| s.to_string());
}

fn data_dir() -> &'static Path {
    SESSION_DATA_DIR.as_path()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn runtime_session_store() -> Result<SessionStore> {
    #[cfg(test)]
    if let Some(store) = TEST_SESSION_STORE.with(|slot| slot.borrow().clone()) {
        return Ok(store);
    }

    let mut cached = RUNTIME_SESSION_STORE.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(store) = cached.as_ref() {
        return Ok(store.clone());
    }

    #[cfg(any(test, feature = "test-support"))]
    let database = GlobalDatabase::new(
        std::env::var_os("VW_ACP_MOUNT_RECOVERY_DB_ROOT")
            .map(|root| PathBuf::from(root).join("global.sqlite3"))
            .unwrap_or_else(|| {
                std::env::temp_dir()
                    .join(format!("vw-agent-test-global-store-{}.sqlite3", std::process::id()))
            }),
    )
    .context("open isolated test session database")?;

    #[cfg(not(any(test, feature = "test-support")))]
    let database = {
        project::runtime_store().context("initialize project store before session store")?;
        GlobalDatabase::for_home(&agent_paths::paths().home)
            .context("open shared global database for session store")?
    };
    let store = SessionStore::new(database).context("initialize global session store")?;
    *cached = Some(store.clone());
    Ok(store)
}

#[cfg(not(target_arch = "wasm32"))]
fn project_scope(tenant: &TenantScope, scope: Option<&str>) -> Result<ProjectScope> {
    let project_id = scope.map(str::trim).filter(|value| !value.is_empty()).ok_or_else(|| {
        anyhow::anyhow!("native session operation requires a non-empty project scope")
    })?;
    ProjectScope::new(tenant.clone(), ProjectId::from(project_id.to_owned()))
        .context("build project session scope")
}

#[cfg(not(target_arch = "wasm32"))]
fn log_session_store_error(
    operation: &str,
    tenant: &TenantScope,
    scope: Option<&str>,
    error: &anyhow::Error,
) {
    if error.to_string().contains("stale session message delta")
        || error.to_string().contains("stale session UI content")
    {
        tracing::debug!(
            target: "vw_agent",
            operation,
            platform_id = tenant.platform_id().as_ref(),
            company_id = tenant.company_id().as_ref(),
            project_id = scope.map(str::trim).filter(|value| !value.is_empty()).unwrap_or("<missing>"),
            error = %error,
            "native session store optimistic conflict"
        );
        return;
    }
    tracing::error!(
        target: "vw_agent",
        operation,
        platform_id = tenant.platform_id().as_ref(),
        company_id = tenant.company_id().as_ref(),
        project_id = scope.map(str::trim).filter(|value| !value.is_empty()).unwrap_or("<missing>"),
        error = %error,
        "native session store operation failed"
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn run_project_operation<T>(
    operation: &str,
    tenant: &TenantScope,
    scope: Option<&str>,
    callback: impl FnOnce(&SessionStore, &ProjectScope) -> Result<T>,
) -> Option<T> {
    let scope = scope.map(str::trim).filter(|value| !value.is_empty())?;
    let result = (|| {
        let project_scope = project_scope(tenant, Some(scope))?;
        let store = runtime_session_store()?;
        callback(&store, &project_scope)
    })();
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            log_session_store_error(operation, tenant, Some(scope), &error);
            None
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn run_project_operation_fallible<T>(
    operation: &str,
    tenant: &TenantScope,
    scope: Option<&str>,
    callback: impl FnOnce(&SessionStore, &ProjectScope) -> Result<T>,
) -> Result<T> {
    let scope = scope.map(str::trim).filter(|value| !value.is_empty()).ok_or_else(|| {
        anyhow::anyhow!("native session operation requires a non-empty project scope")
    })?;
    let result = (|| {
        let project_scope = project_scope(tenant, Some(scope))?;
        let store = runtime_session_store()?;
        callback(&store, &project_scope)
    })();
    match result {
        Ok(value) => Ok(value),
        Err(error) => {
            log_session_store_error(operation, tenant, Some(scope), &error);
            Err(error)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn run_tenant_operation<T>(
    operation: &str,
    tenant: &TenantScope,
    callback: impl FnOnce(&SessionStore, &TenantScope) -> Result<T>,
) -> Option<T> {
    let result = (|| {
        let store = runtime_session_store()?;
        callback(&store, tenant)
    })();
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            log_session_store_error(operation, tenant, Some("*"), &error);
            None
        }
    }
}

fn resolve_session_data_dir() -> PathBuf {
    let paths = agent_paths::paths();
    let session_data_dir = config_runtime_paths::home_config_dir(&paths.home);
    let _ = std::fs::create_dir_all(session_data_dir.join("storage").join("session"));
    backfill_scope_project_metadata(&session_data_dir, &paths.data.join("storage").join("project"));
    tracing::debug!(
        target: "vw_agent",
        session_data_dir = %session_data_dir.display(),
        "session ui data directory ready"
    );
    session_data_dir
}

fn project_storage_file_path(project_id: &str) -> PathBuf {
    agent_paths::paths().data.join("storage").join("project").join(format!("{project_id}.json"))
}

fn load_project_info(project_id: &str) -> Option<project::Info> {
    let path = project_storage_file_path(project_id);
    let content = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<project::Info>(&content).ok()
}

fn scope_project_metadata_path(data_dir: &Path, scope: &str) -> Option<PathBuf> {
    Some(path::sessions_dir_for_scope(data_dir, Some(scope))?.join("project.json"))
}

fn write_scope_project_metadata(
    data_dir: &Path,
    scope: &str,
    info: &project::Info,
) -> Option<PathBuf> {
    let metadata_path = scope_project_metadata_path(data_dir, scope)?;
    let metadata = ScopeProjectMetadata::from_project(scope, info);
    let content = serde_json::to_string_pretty(&metadata).ok()?;
    let cache_key = (metadata_path.clone(), content);
    {
        let cache =
            WRITTEN_SCOPE_PROJECT_METADATA.lock().unwrap_or_else(|error| error.into_inner());
        if cache.contains(&cache_key) && metadata_path.is_file() {
            return Some(metadata_path);
        }
    }
    if let Some(parent) = metadata_path.parent() {
        std::fs::create_dir_all(parent).ok()?;
    }
    std::fs::write(&metadata_path, &cache_key.1).ok()?;
    {
        let mut cache =
            WRITTEN_SCOPE_PROJECT_METADATA.lock().unwrap_or_else(|error| error.into_inner());
        cache.retain(|(path, _)| path != &metadata_path);
        cache.insert(cache_key);
    }
    Some(metadata_path)
}

fn project_source_signature(scope: &str, meta: &std::fs::Metadata) -> String {
    let modified_nanos = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("{scope}:{}:{modified_nanos}", meta.len())
}

fn ensure_scope_project_metadata(scope: Option<&str>) {
    let Some(scope) = scope.map(str::trim).filter(|scope| !scope.is_empty()) else {
        return;
    };
    let source_path = project_storage_file_path(scope);
    let Ok(source_meta) = std::fs::metadata(&source_path) else {
        return;
    };
    let Some(metadata_path) = scope_project_metadata_path(data_dir(), scope) else {
        return;
    };
    let cache_key = (metadata_path.clone(), project_source_signature(scope, &source_meta));
    {
        let cache =
            ENSURED_SCOPE_PROJECT_METADATA.lock().unwrap_or_else(|error| error.into_inner());
        if cache.contains(&cache_key) && metadata_path.is_file() {
            return;
        }
    }
    let Some(info) = load_project_info(scope) else {
        return;
    };
    if write_scope_project_metadata(data_dir(), scope, &info).is_some() {
        let mut cache =
            ENSURED_SCOPE_PROJECT_METADATA.lock().unwrap_or_else(|error| error.into_inner());
        cache.retain(|(path, _)| path != &metadata_path);
        cache.insert(cache_key);
    }
}

fn backfill_scope_project_metadata(session_data_dir: &Path, project_storage_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(project_storage_dir) else {
        return;
    };
    let mut written = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(info) = serde_json::from_str::<project::Info>(&content) else {
            continue;
        };
        if write_scope_project_metadata(session_data_dir, &info.id, &info).is_some() {
            written += 1;
        }
    }
    if written > 0 {
        tracing::debug!(
            target: "vw_agent",
            written,
            project_storage_dir = %project_storage_dir.display(),
            "backfilled scoped project metadata files"
        );
    }
}

pub fn session_file_path(id: &str) -> Option<PathBuf> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = id;
        let scope = session_scope();
        let store = match runtime_session_store() {
            Ok(store) => store,
            Err(error) => {
                log_session_store_error(
                    "resolve session database path",
                    &current_tenant_scope(),
                    scope.as_deref(),
                    &error,
                );
                return None;
            }
        };
        store.storage_path().map(Path::to_path_buf)
    }

    #[cfg(target_arch = "wasm32")]
    {
        path::session_file_path(data_dir(), id, session_scope().as_deref())
    }
}

pub fn session_step_snapshot_file_path(
    session_id: &str,
    step_index: u32,
    kind: &str,
) -> Option<PathBuf> {
    path::session_step_snapshot_file_path(
        data_dir(),
        session_id,
        step_index,
        kind,
        session_scope().as_deref(),
    )
}

pub fn session_step_llm_raw_file_path(session_id: &str, step_index: u32) -> Option<PathBuf> {
    path::session_step_llm_raw_file_path(
        data_dir(),
        session_id,
        step_index,
        session_scope().as_deref(),
    )
}

pub fn session_step_llm_raw_file_path_scoped(
    session_id: &str,
    step_index: u32,
    scope: Option<&str>,
) -> Option<PathBuf> {
    path::session_step_llm_raw_file_path_scoped(data_dir(), session_id, step_index, scope)
}

pub fn load_llm_raw_step_scoped(
    session_id: &str,
    step_index: u32,
    scope: Option<&str>,
) -> std::io::Result<Option<serde_json::Value>> {
    #[cfg(not(target_arch = "wasm32"))]
    return {
        let default_scope = session_scope();
        let Some(scope) = scope.or(default_scope.as_deref()) else {
            return Ok(None);
        };
        let tenant = current_tenant_scope();
        let project_scope = project_scope(&tenant, Some(scope))
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.to_string()))?;
        let store = runtime_session_store().map_err(|error| io::Error::other(error.to_string()))?;
        store
            .load_session_step_llm_raw(&project_scope, session_id, step_index)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))
    };

    #[cfg(target_arch = "wasm32")]
    ui_store::load_llm_raw_step(data_dir(), session_id, step_index, scope)
}

pub fn load_llm_raw_step_scoped_for_tenant(
    tenant: &TenantScope,
    session_id: &str,
    step_index: u32,
    scope: Option<&str>,
) -> std::io::Result<Option<serde_json::Value>> {
    #[cfg(not(target_arch = "wasm32"))]
    return {
        let project_scope = project_scope(tenant, scope)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.to_string()))?;
        let store = runtime_session_store().map_err(|error| io::Error::other(error.to_string()))?;
        store
            .load_session_step_llm_raw(&project_scope, session_id, step_index)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))
    };

    #[cfg(target_arch = "wasm32")]
    {
        let _ = tenant;
        ui_store::load_llm_raw_step(data_dir(), session_id, step_index, scope)
    }
}

pub fn load_llm_raw_turn_step_scoped_for_tenant(
    tenant: &TenantScope,
    session_id: &str,
    turn_id: &str,
    step_index: u32,
    scope: Option<&str>,
) -> std::io::Result<Option<serde_json::Value>> {
    #[cfg(not(target_arch = "wasm32"))]
    return {
        let project_scope = project_scope(tenant, scope)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.to_string()))?;
        runtime_session_store()
            .map_err(|error| io::Error::other(error.to_string()))?
            .load_session_turn_step_llm_raw(&project_scope, session_id, turn_id, step_index)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))
    };
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (tenant, turn_id);
        ui_store::load_llm_raw_step(data_dir(), session_id, step_index, scope)
    }
}

pub fn load_llm_raw_all_turn_steps_scoped_for_tenant(
    tenant: &TenantScope,
    session_id: &str,
    scope: Option<&str>,
) -> std::io::Result<std::collections::HashMap<(String, u32), serde_json::Value>> {
    #[cfg(not(target_arch = "wasm32"))]
    return {
        let project_scope = project_scope(tenant, scope)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.to_string()))?;
        runtime_session_store()
            .map_err(|error| io::Error::other(error.to_string()))?
            .load_session_all_turn_step_llm_raw(&project_scope, session_id)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))
    };
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (tenant, session_id, scope);
        Ok(std::collections::HashMap::new())
    }
}

pub fn load_llm_raw_step_indices_scoped_for_tenant(
    tenant: &TenantScope,
    session_id: &str,
    scope: Option<&str>,
) -> std::io::Result<Vec<u32>> {
    #[cfg(not(target_arch = "wasm32"))]
    return {
        let project_scope = project_scope(tenant, scope)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.to_string()))?;
        let store = runtime_session_store().map_err(|error| io::Error::other(error.to_string()))?;
        store
            .load_session_llm_raw_step_indices(&project_scope, session_id)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))
    };

    #[cfg(target_arch = "wasm32")]
    {
        let _ = (tenant, session_id, scope);
        Ok(Vec::new())
    }
}

pub fn save_session_step_snapshot(
    session: &ChatSession,
    step_index: u32,
    kind: &str,
) -> Option<PathBuf> {
    ui_store::save_session_step_snapshot(
        data_dir(),
        session,
        step_index,
        kind,
        session_scope().as_deref(),
    )
}

pub fn try_persist_llm_raw_step(
    session_id: &str,
    step_index: u32,
    payload: &serde_json::Value,
    scope: Option<&str>,
) -> anyhow::Result<PathBuf> {
    #[cfg(not(target_arch = "wasm32"))]
    return {
        let default_scope = session_scope();
        let scope = scope
            .or(default_scope.as_deref())
            .ok_or_else(|| anyhow::anyhow!("persist LLM raw step requires a project scope"))?;
        let tenant = current_tenant_scope();
        let project_scope = project_scope(&tenant, Some(scope))?;
        let store = runtime_session_store()?;
        store.save_session_step_llm_raw(&project_scope, session_id, step_index, payload)?;
        Ok(store.storage_path().map_or_else(|| data_dir().to_path_buf(), Path::to_path_buf))
    };

    #[cfg(target_arch = "wasm32")]
    ui_store::persist_llm_raw_step(data_dir(), session_id, step_index, payload, scope)
        .ok_or_else(|| anyhow::anyhow!("persist LLM raw step failed"))
}

pub fn persist_llm_raw_step(
    session_id: &str,
    step_index: u32,
    payload: &serde_json::Value,
    scope: Option<&str>,
) -> Option<PathBuf> {
    try_persist_llm_raw_step(session_id, step_index, payload, scope).ok()
}

pub fn resolve_session_scope_id(path: Option<&str>, project_id: Option<&str>) -> Option<String> {
    resolve_session_scope_id_for_tenant(&current_tenant_scope(), path, project_id)
}

pub fn resolve_session_scope_id_for_tenant(
    tenant: &TenantScope,
    path: Option<&str>,
    project_id: Option<&str>,
) -> Option<String> {
    if let Some(id) = project_id.map(str::trim).filter(|s| !s.is_empty()) {
        ensure_scope_project_metadata(Some(id));
        return Some(id.to_string());
    }
    let path = path.map(str::trim).filter(|s| !s.is_empty())?;
    let path_buf = PathBuf::from(path);

    #[cfg(target_arch = "wasm32")]
    {
        let _ = path_buf;
        None
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let fut = async move { project::from_directory(tenant, path_buf).await.ok() };

        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            return tokio::task::block_in_place(|| handle.block_on(fut)).map(|(info, _)| {
                let scope = info.id.clone();
                let _ = write_scope_project_metadata(data_dir(), &scope, &info);
                scope
            });
        }

        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .ok()
            .and_then(|rt| rt.block_on(fut))
            .map(|(info, _)| {
                let scope = info.id.clone();
                let _ = write_scope_project_metadata(data_dir(), &scope, &info);
                scope
            })
    }
}

pub fn load_session_todos(session_id: &str) -> Vec<SessionTodoItem> {
    load_session_todos_scoped(session_id, session_scope().as_deref())
}

pub fn load_session_todos_scoped(session_id: &str, scope: Option<&str>) -> Vec<SessionTodoItem> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation(
            "load session todos",
            &current_tenant_scope(),
            scope,
            |store, project_scope| store.load_session_todos(project_scope, session_id),
        )
        .unwrap_or_default()
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::load_session_todos_scoped(data_dir(), session_id, scope)
    }
}

pub fn save_session_todos(session_id: &str, todos: &[SessionTodoItem]) -> Option<PathBuf> {
    save_session_todos_scoped(session_id, todos, session_scope().as_deref())
}

pub fn save_session_todos_scoped(
    session_id: &str,
    todos: &[SessionTodoItem],
    scope: Option<&str>,
) -> Option<PathBuf> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation(
            "save session todos",
            &current_tenant_scope(),
            scope,
            |store, project_scope| {
                store.save_session_todos(project_scope, session_id, todos)?;
                Ok(store.storage_path().map_or_else(|| data_dir().to_path_buf(), Path::to_path_buf))
            },
        )
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::save_session_todos_scoped(data_dir(), session_id, todos, scope)
    }
}

pub fn load_sessions_scoped(scope: Option<&str>) -> Vec<ChatSessionMeta> {
    load_sessions_scoped_for_tenant(&current_tenant_scope(), scope)
}

pub fn load_sessions_scoped_for_tenant(
    tenant: &TenantScope,
    scope: Option<&str>,
) -> Vec<ChatSessionMeta> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation("list sessions", tenant, scope, SessionStore::list_sessions)
            .unwrap_or_default()
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::load_sessions_scoped(data_dir(), scope)
    }
}

pub fn load_sessions() -> Vec<ChatSessionMeta> {
    load_sessions_scoped(session_scope().as_deref())
}

pub fn load_archived_session_ids_scoped(scope: Option<&str>) -> HashSet<String> {
    load_archived_session_ids_scoped_for_tenant(&current_tenant_scope(), scope)
}

pub fn load_archived_session_ids_scoped_for_tenant(
    tenant: &TenantScope,
    scope: Option<&str>,
) -> HashSet<String> {
    let cfg = load_app_config(tenant);
    let key = if let Some(scope) = scope {
        format!("archived_session_ids:{}", path::session_scope_key(scope))
    } else {
        "archived_session_ids".to_string()
    };
    cfg.get(&key)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter().filter_map(|v| v.as_str().map(String::from)).collect::<HashSet<String>>()
        })
        .unwrap_or_default()
}

pub fn load_archived_session_ids() -> HashSet<String> {
    load_archived_session_ids_scoped(session_scope().as_deref())
}

pub fn save_archived_session_ids(ids: &HashSet<String>) {
    save_archived_session_ids_scoped(ids, session_scope().as_deref());
}

pub fn save_archived_session_ids_scoped(ids: &HashSet<String>, scope: Option<&str>) {
    save_archived_session_ids_scoped_for_tenant(&current_tenant_scope(), ids, scope);
}

pub fn save_archived_session_ids_scoped_for_tenant(
    tenant: &TenantScope,
    ids: &HashSet<String>,
    scope: Option<&str>,
) {
    let arr = serde_json::Value::Array(
        ids.iter().map(|v| serde_json::Value::String(v.clone())).collect(),
    );
    let key = if let Some(scope) = scope {
        format!("archived_session_ids:{}", path::session_scope_key(scope))
    } else {
        "archived_session_ids".to_string()
    };
    set_config_field(tenant, &key, arr);
}

pub fn save_sessions_scoped(sessions: &[ChatSessionMeta], scope: Option<&str>) {
    ensure_scope_project_metadata(scope);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = run_project_operation(
            "replace session index",
            &current_tenant_scope(),
            scope,
            |store, project_scope| store.replace_session_index(project_scope, sessions),
        );
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::save_sessions_scoped(data_dir(), sessions, scope);
    }
}

pub fn save_sessions(sessions: &[ChatSessionMeta]) {
    save_sessions_scoped(sessions, session_scope().as_deref())
}

pub fn load_session_scoped(id: &str, scope: Option<&str>) -> Option<ChatSession> {
    load_session_scoped_for_tenant(&current_tenant_scope(), id, scope)
}

pub fn load_session_scoped_for_tenant(
    tenant: &TenantScope,
    id: &str,
    scope: Option<&str>,
) -> Option<ChatSession> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation("load session", tenant, scope, |store, project_scope| {
            store.load_session(project_scope, id)
        })
        .flatten()
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::load_session_scoped(data_dir(), id, scope)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_session_scoped_for_tenant_fallible(
    tenant: &TenantScope,
    id: &str,
    scope: Option<&str>,
) -> anyhow::Result<Option<ChatSession>> {
    run_project_operation_fallible("load session", tenant, scope, |store, project_scope| {
        store.load_session(project_scope, id)
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_session_meta_scoped_for_tenant(
    tenant: &TenantScope,
    id: &str,
    scope: Option<&str>,
) -> anyhow::Result<Option<ChatSessionMeta>> {
    run_project_operation_fallible(
        "load session metadata",
        tenant,
        scope,
        |store, project_scope| store.load_session_meta(project_scope, id),
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_session_ui_meta_scoped_for_tenant(
    tenant: &TenantScope,
    id: &str,
    scope: &str,
) -> anyhow::Result<Option<ChatSessionMeta>> {
    run_project_operation_fallible(
        "load session UI metadata",
        tenant,
        Some(scope),
        |store, project_scope| store.load_session_ui_meta(project_scope, id),
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_session_message_page_scoped_for_tenant(
    tenant: &TenantScope,
    session_id: &str,
    scope: Option<&str>,
    before_seq_no: Option<u64>,
    limit: usize,
) -> anyhow::Result<SessionMessagePage> {
    run_project_operation_fallible(
        "load session message page",
        tenant,
        scope,
        |store, project_scope| {
            store.load_session_message_page(project_scope, session_id, before_seq_no, limit)
        },
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn apply_session_message_delta_scoped_for_tenant(
    tenant: &TenantScope,
    delta: &SessionMessageDelta,
    scope: Option<&str>,
) -> anyhow::Result<SessionMessageDeltaResult> {
    run_project_operation_fallible(
        "apply session message delta",
        tenant,
        scope,
        |store, project_scope| store.apply_session_message_delta(project_scope, delta),
    )
}

pub fn load_session(id: &str) -> Option<ChatSession> {
    load_session_scoped(id, session_scope().as_deref())
}

pub fn load_session_any(id: &str) -> Option<ChatSession> {
    load_session_any_for_tenant(&current_tenant_scope(), id)
}

pub fn load_session_any_for_tenant(tenant: &TenantScope, id: &str) -> Option<ChatSession> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_tenant_operation("load session across projects", tenant, |store, tenant| {
            store.load_session_any(tenant, id)
        })
        .flatten()
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::load_session_any(data_dir(), id, session_scope().as_deref())
    }
}

pub fn load_agent_session_scoped(
    session_id: &str,
    scope: Option<&str>,
) -> Option<agent_session::Info> {
    load_agent_session_scoped_for_tenant(&current_tenant_scope(), session_id, scope)
}

pub fn load_agent_session_scoped_for_tenant(
    tenant: &TenantScope,
    session_id: &str,
    scope: Option<&str>,
) -> Option<agent_session::Info> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation("load agent session", tenant, scope, |store, project_scope| {
            store.load_agent_session(project_scope, session_id)
        })
        .flatten()
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::load_agent_session_scoped(data_dir(), session_id, scope)
    }
}

pub fn load_agent_sessions_scoped(scope: Option<&str>) -> Vec<agent_session::Info> {
    load_agent_sessions_scoped_for_tenant(&current_tenant_scope(), scope)
}

pub fn load_agent_sessions_scoped_for_tenant(
    tenant: &TenantScope,
    scope: Option<&str>,
) -> Vec<agent_session::Info> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation(
            "list agent sessions",
            tenant,
            scope,
            SessionStore::load_agent_sessions,
        )
        .unwrap_or_default()
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::load_agent_sessions_scoped(data_dir(), scope)
    }
}

pub fn load_agent_sessions_strict(
    tenant: &TenantScope,
    project_id: &str,
) -> Result<Vec<agent_session::Info>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation_fallible(
            "list agent sessions",
            tenant,
            Some(project_id),
            SessionStore::load_agent_sessions,
        )
    }
    #[cfg(target_arch = "wasm32")]
    {
        Ok(load_agent_sessions_scoped_for_tenant(tenant, Some(project_id)))
    }
}

pub fn load_agent_sessions_all_strict(tenant: &TenantScope) -> Result<Vec<agent_session::Info>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        runtime_session_store()?.load_agent_sessions_all(tenant)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = tenant;
        Ok(load_agent_sessions_all())
    }
}

pub fn load_agent_sessions_all() -> Vec<agent_session::Info> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        load_agent_sessions_all_for_tenant(&current_tenant_scope())
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::load_agent_sessions_all(data_dir(), session_scope().as_deref())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_agent_sessions_all_for_tenant(tenant: &TenantScope) -> Vec<agent_session::Info> {
    run_tenant_operation("list agent sessions across projects", tenant, |store, tenant| {
        store.load_agent_sessions_all(tenant)
    })
    .unwrap_or_default()
}

pub fn load_agent_session_strict(
    tenant: &TenantScope,
    project_id: &str,
    session_id: &str,
) -> anyhow::Result<Option<agent_session::Info>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation_fallible(
            "load session lifecycle metadata",
            tenant,
            Some(project_id),
            |store, scope| store.load_agent_session(scope, session_id),
        )
    }
    #[cfg(target_arch = "wasm32")]
    {
        Ok(load_agent_session_scoped_for_tenant(tenant, session_id, Some(project_id)))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_worktree_protection_sessions(
    tenant: &TenantScope,
) -> anyhow::Result<(Vec<agent_session::Info>, Vec<String>)> {
    let store = runtime_session_store()?;
    Ok((store.load_agent_deletion_candidates(tenant)?, store.foreign_worktree_directories(tenant)?))
}

#[cfg(not(target_arch = "wasm32"))]
fn note_worktree_use(scope: &ProjectScope, info: &agent_session::Info) {
    if worktree_core::registry::record_use(scope, Path::new(&info.directory), info.time.updated)
        .is_err()
    {
        tracing::warn!(
            "Could not persist managed worktree use; cleanup must re-read session metadata"
        );
    }
}

pub fn load_agent_deletion_candidates(
    tenant: &TenantScope,
) -> anyhow::Result<Vec<agent_session::Info>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        runtime_session_store()?.load_agent_deletion_candidates(tenant)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = tenant;
        anyhow::bail!("archived tree deletion requires native session storage")
    }
}

pub fn delete_agent_session_strict(
    tenant: &TenantScope,
    project_id: &str,
    session_id: &str,
) -> anyhow::Result<bool> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use agent_multimodal::assets::{ImageAssetScope, ImageAssetStore};
        let asset_scope = ImageAssetScope::new(project_id)?;
        ImageAssetStore::from_global_paths().release_session_refs(&asset_scope, session_id)?;
        run_project_operation_fallible(
            "delete archived session",
            tenant,
            Some(project_id),
            |store, scope| store.delete_agent_session_with_ui(scope, session_id),
        )
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (tenant, project_id, session_id);
        anyhow::bail!("archived tree deletion requires native session storage")
    }
}

pub fn load_agent_session_any(session_id: &str) -> Option<agent_session::Info> {
    load_agent_session_any_for_tenant(&current_tenant_scope(), session_id)
}

pub fn load_agent_session_any_for_tenant(
    tenant: &TenantScope,
    session_id: &str,
) -> Option<agent_session::Info> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_tenant_operation("load agent session across projects", tenant, |store, tenant| {
            store.load_agent_session_any(tenant, session_id)
        })
        .flatten()
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::load_agent_session_any(data_dir(), session_id, session_scope().as_deref())
    }
}

pub fn load_agent_session_any_for_tenant_fallible(
    tenant: &TenantScope,
    session_id: &str,
) -> anyhow::Result<Option<agent_session::Info>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        runtime_session_store()?.load_agent_session_any(tenant, session_id)
    }
    #[cfg(target_arch = "wasm32")]
    {
        Ok(load_agent_session_any_for_tenant(tenant, session_id))
    }
}

pub fn session_preview_meta(id: &str) -> Option<ChatSessionMeta> {
    session_preview_meta_for_tenant(&current_tenant_scope(), id)
}

pub fn session_preview_meta_for_tenant(tenant: &TenantScope, id: &str) -> Option<ChatSessionMeta> {
    let scope = session_scope();
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation(
            "load session preview",
            tenant,
            scope.as_deref(),
            |store, project_scope| store.load_session_meta(project_scope, id),
        )
        .flatten()
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::session_preview_meta(data_dir(), id, scope.as_deref())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn reserve_pending_session(
    tenant: &TenantScope,
    info: &agent_session::Info,
) -> anyhow::Result<agent_session::Info> {
    let scope = Some(info.project_id.as_str());
    ensure_scope_project_metadata(scope);
    run_project_operation_fallible("reserve pending session", tenant, scope, |store, scope| {
        store.reserve_pending_session(scope, info)
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn has_committed_first_response(
    tenant: &TenantScope,
    project_id: &str,
    session_id: &str,
) -> anyhow::Result<bool> {
    run_project_operation_fallible(
        "check first response publication",
        tenant,
        Some(project_id),
        |store, scope| store.has_committed_first_response(scope, session_id),
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn commit_first_response(
    tenant: &TenantScope,
    project_id: &str,
    commit: FirstResponseCommit<'_>,
) -> anyhow::Result<bool> {
    run_project_operation_fallible(
        "commit first response",
        tenant,
        Some(project_id),
        |store, scope| store.commit_first_response(scope, commit),
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn set_first_response_title(
    tenant: &TenantScope,
    project_id: &str,
    session_id: &str,
    title: &str,
) -> anyhow::Result<bool> {
    run_project_operation_fallible(
        "set first response title",
        tenant,
        Some(project_id),
        |store, scope| store.set_first_response_title(scope, session_id, title),
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn discard_pending_session(
    tenant: &TenantScope,
    project_id: &str,
    session_id: &str,
) -> anyhow::Result<bool> {
    run_project_operation_fallible(
        "discard pending session",
        tenant,
        Some(project_id),
        |store, scope| store.discard_pending_session(scope, session_id),
    )
}

pub fn load_agent_children(
    tenant: &TenantScope,
    project_id: &str,
    parent_id: &str,
) -> anyhow::Result<Vec<agent_session::Info>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation_fallible(
            "load agent children",
            tenant,
            Some(project_id),
            |store, scope| store.load_agent_children(scope, parent_id),
        )
    }

    #[cfg(target_arch = "wasm32")]
    {
        Ok(load_agent_sessions_scoped_for_tenant(tenant, Some(project_id))
            .into_iter()
            .filter(|info| info.parent_id.as_deref() == Some(parent_id))
            .collect())
    }
}

pub fn update_agent_session(
    tenant: &TenantScope,
    info: agent_session::Info,
    explicit_title: bool,
) -> anyhow::Result<Option<agent_session::Info>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut info = info;
        let project_id = info.project_id.clone();
        let session_id = info.id.clone();
        run_project_operation_fallible(
            "update agent session",
            tenant,
            Some(&project_id),
            |store, scope| {
                let result = store.update_agent_session(scope, &session_id, move |current| {
                    if !explicit_title {
                        info.title.clone_from(&current.title);
                    }
                    if info.is_first_response_pending() != current.is_first_response_pending() {
                        info.slug.clone_from(&current.slug);
                    }
                    info.time.updated = info.time.updated.max(current.time.updated);
                    *current = info;
                })?;
                if let Some(info) = &result {
                    note_worktree_use(scope, info);
                }
                Ok(result)
            },
        )
    }

    #[cfg(target_arch = "wasm32")]
    {
        let _ = explicit_title;
        Ok(save_agent_session_scoped_for_tenant(tenant, &info, Some(&info.project_id))
            .map(|_| info))
    }
}

pub fn save_session(session: &ChatSession) -> Option<PathBuf> {
    save_session_scoped(session, session_scope().as_deref())
}

pub fn save_agent_session_scoped(
    info: &agent_session::Info,
    scope: Option<&str>,
) -> Option<PathBuf> {
    save_agent_session_scoped_for_tenant(&current_tenant_scope(), info, scope)
}

pub fn save_agent_session_scoped_for_tenant(
    tenant: &TenantScope,
    info: &agent_session::Info,
    scope: Option<&str>,
) -> Option<PathBuf> {
    let scope = scope.or(Some(&info.project_id));
    ensure_scope_project_metadata(scope);
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation("save agent session", tenant, scope, |store, project_scope| {
            store.save_agent_session(project_scope, info)?;
            note_worktree_use(project_scope, info);
            Ok(store.storage_path().map_or_else(|| data_dir().to_path_buf(), Path::to_path_buf))
        })
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::save_agent_session_scoped(data_dir(), info, scope)
    }
}

pub fn save_session_scoped(session: &ChatSession, scope: Option<&str>) -> Option<PathBuf> {
    save_session_scoped_for_tenant(&current_tenant_scope(), session, scope)
}

pub fn save_session_scoped_for_tenant(
    tenant: &TenantScope,
    session: &ChatSession,
    scope: Option<&str>,
) -> Option<PathBuf> {
    ensure_scope_project_metadata(scope);
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation("save session", tenant, scope, |store, project_scope| {
            store.save_session(project_scope, session)?;
            Ok(store.storage_path().map_or_else(|| data_dir().to_path_buf(), Path::to_path_buf))
        })
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::save_session_scoped(data_dir(), session, scope)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn replace_session_ui_history_scoped_for_tenant(
    tenant: &TenantScope,
    expected: &ChatSession,
    session: &ChatSession,
    scope: Option<&str>,
) -> anyhow::Result<()> {
    run_project_operation_fallible(
        "replace session UI history",
        tenant,
        scope,
        |store, project_scope| store.replace_session_ui_history(project_scope, expected, session),
    )
}

pub fn save_session_ui_scoped_for_tenant(
    tenant: &TenantScope,
    session: &ChatSession,
    scope: Option<&str>,
    preserve_calls: bool,
) -> anyhow::Result<PathBuf> {
    ensure_scope_project_metadata(scope);
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation_fallible("save session UI", tenant, scope, |store, project_scope| {
            if preserve_calls {
                store.save_session_ui_snapshot(project_scope, session)?;
            } else {
                store.save_session(project_scope, session)?;
            }
            Ok(store.storage_path().map_or_else(|| data_dir().to_path_buf(), Path::to_path_buf))
        })
    }

    #[cfg(target_arch = "wasm32")]
    {
        let _ = preserve_calls;
        ui_store::save_session_scoped(data_dir(), session, scope)
            .ok_or_else(|| anyhow::anyhow!("save session UI failed"))
    }
}

pub fn save_session_ui_content_scoped_for_tenant(
    tenant: &TenantScope,
    session: &ChatSession,
    scope: Option<&str>,
) -> anyhow::Result<PathBuf> {
    ensure_scope_project_metadata(scope);
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation_fallible(
            "save session UI content",
            tenant,
            scope,
            |store, project_scope| {
                store.save_session_ui_content(project_scope, session)?;
                Ok(store.storage_path().map_or_else(|| data_dir().to_path_buf(), Path::to_path_buf))
            },
        )
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::save_session_scoped(data_dir(), session, scope)
            .ok_or_else(|| anyhow::anyhow!("save session UI content failed"))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn commit_session_ui_snapshot_scoped_for_tenant(
    tenant: &TenantScope,
    session: &ChatSession,
    scope: Option<&str>,
    raw_artifacts: &[session_port::llm_raw::LlmRawArtifact],
    expected_finished_steps: &[crate::store::LlmRawStepKey],
) -> anyhow::Result<PathBuf> {
    ensure_scope_project_metadata(scope);
    run_project_operation_fallible(
        "commit session UI raw snapshot",
        tenant,
        scope,
        |store, project_scope| {
            store.commit_session_ui_snapshot(
                project_scope,
                session,
                raw_artifacts,
                expected_finished_steps,
            )?;
            Ok(store.storage_path().map_or_else(|| data_dir().to_path_buf(), Path::to_path_buf))
        },
    )
}

pub fn save_session_ui_snapshot_scoped_for_tenant(
    tenant: &TenantScope,
    session: &ChatSession,
    scope: Option<&str>,
) -> Option<PathBuf> {
    ensure_scope_project_metadata(scope);
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation("save session UI snapshot", tenant, scope, |store, project_scope| {
            store.save_session_ui_snapshot(project_scope, session)?;
            Ok(store.storage_path().map_or_else(|| data_dir().to_path_buf(), Path::to_path_buf))
        })
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::save_session_scoped(data_dir(), session, scope)
    }
}

pub fn delete_session(id: &str) {
    delete_session_scoped(id, session_scope().as_deref());
}

pub fn delete_agent_session_scoped(id: &str, scope: Option<&str>) {
    delete_agent_session_scoped_for_tenant(&current_tenant_scope(), id, scope);
}

pub fn delete_agent_session_scoped_for_tenant(tenant: &TenantScope, id: &str, scope: Option<&str>) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ =
            run_project_operation("delete agent session", tenant, scope, |store, project_scope| {
                store.delete_agent_session(project_scope, id)
            });
        release_image_assets_for_deleted_session(id, scope);
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::delete_agent_session_scoped(data_dir(), id, scope);
    }
}

pub fn delete_session_scoped(id: &str, scope: Option<&str>) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = run_project_operation(
            "delete session",
            &current_tenant_scope(),
            scope,
            |store, project_scope| store.delete_session(project_scope, id),
        );
        release_image_assets_for_deleted_session(id, scope);
    }

    #[cfg(target_arch = "wasm32")]
    {
        ui_store::delete_session_scoped(data_dir(), id, scope);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn release_image_assets_for_deleted_session(session_id: &str, scope: Option<&str>) {
    use agent_multimodal::assets::{ImageAssetScope, ImageAssetStore};

    let scope_key = scope.map(str::trim).filter(|value| !value.is_empty()).unwrap_or(session_id);
    let Ok(asset_scope) = ImageAssetScope::new(scope_key) else {
        return;
    };
    let store = ImageAssetStore::from_global_paths();
    if let Err(error) = store.release_session_refs(&asset_scope, session_id) {
        tracing::warn!(
            target: "vw_agent",
            session_id = %session_id,
            error = %error,
            "failed to release image asset references after session delete"
        );
    }
}

pub fn append_session_call(session: &str, payload: &serde_json::Value) -> Option<PathBuf> {
    persist_call_diagnostic(session, 0, payload, session_scope().as_deref())
}

pub fn persist_ai_call_payload(
    session: &str,
    stream: u64,
    payload: &serde_json::Value,
    scope: Option<&str>,
) -> Option<PathBuf> {
    let stream_id = payload.get("stream_id").and_then(serde_json::Value::as_u64).unwrap_or(stream);
    persist_call_diagnostic(session, stream_id, payload, scope)
}

fn persist_call_diagnostic(
    session: &str,
    stream: u64,
    payload: &serde_json::Value,
    scope: Option<&str>,
) -> Option<PathBuf> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_project_operation(
            "save session call",
            &current_tenant_scope(),
            scope,
            |store, project_scope| {
                store.persist_session_call(
                    project_scope,
                    session,
                    stream,
                    payload,
                    runtime_time::now_ms(),
                )?;
                Ok(store.storage_path().map_or_else(|| data_dir().to_path_buf(), Path::to_path_buf))
            },
        )
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (session, stream, payload, scope);
        None
    }
}

pub fn save_session_snapshot(session: &ChatSession) -> Option<PathBuf> {
    save_session(session)
}
#[cfg(test)]
#[path = "ui_store_tests.rs"]
mod ui_store_tests;

#[cfg(not(target_arch = "wasm32"))]
pub fn with_dynamic_tool_store<T>(
    project_id: &str,
    operation: impl FnOnce(&SessionStore, &ProjectScope) -> Result<T>,
) -> Result<T> {
    run_project_operation_fallible(
        "dynamic tool lifecycle",
        &current_tenant_scope(),
        Some(project_id),
        operation,
    )
}
