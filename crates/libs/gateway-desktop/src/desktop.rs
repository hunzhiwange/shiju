use axum::Json;
use axum::Router;
use axum::extract::{Extension, Path, Query};
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path as FsPath, PathBuf};
use std::process::{Command, Stdio};

use agent_config::runtime::Config;
use agent_config::runtime_schema::ConfigExt;
use gateway_types::ApiError;
use app_settings_store::settings_store::GatewaySettingsStore;
use agent_database::GlobalDatabase;
use agent_storage as storage;
use vw_api_file::file::FileNodeKind;
use vw_api_transport::id::TenantScope;

const TOOL_CONTENT_TYPES: &[&str] = &["json", "sql", "html"];
const DESKTOP_PREFERENCES_NAMESPACE: &str = "desktop.preferences";
const COMPOSER_MODES_BY_USER: &str = "task_board_composer_modes_by_user";
const USER_PREFERENCE_KEYS: &[&str] = &[
    gateway_desktop_settings::OPEN_PROJECT_TABS_PREF_KEY,
    gateway_desktop_settings::OPEN_TAB_LAYOUT_PREF_KEY,
    gateway_desktop_settings::PROJECT_RESOURCE_TABS_PREF_KEY,
    gateway_desktop_settings::SIDEBAR_CUSTOM_SECTIONS_PREF_KEY,
    "task_board_create_composer_mode",
    "task_board_reply_composer_mode",
    gateway_desktop_settings::TASK_DETAIL_COMMENT_ONLY_PREF_KEY,
    gateway_desktop_settings::TASK_DETAIL_REPLY_AGENT_PREF_KEY,
    gateway_desktop_settings::TASK_DETAIL_REPLY_MODEL_PREF_KEY,
    gateway_desktop_settings::TASK_STATUS_COLLAPSED_GROUPS_PREF_KEY,
    gateway_desktop_settings::WORK_EXPANDED_SPACES_PREF_KEY,
    gateway_desktop_settings::WORKBENCH_AGENT_LAUNCH_PREF_KEY,
];
const DESKTOP_PROJECT_PREFERENCES_NAMESPACE: &str = "desktop.project_preferences";
const DEFAULT_CONFIG_KEY: &str = "default";
const SERVICE_COMMAND_DELAY_ENV: &str = "VIBEWINDOW_INTERNAL_SERVICE_COMMAND_DELAY_MS";
const RESTART_COMMAND_DELAY_MS: &str = "900";

pub fn router<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            "/desktop/browser-install/{backend}",
            post(super::desktop_browser_install::install_post),
        )
        .route("/desktop/acp-install/{agent}/progress", get(super::desktop_acp_install::install_progress))
        .route("/desktop/acp-install/{agent}", get(super::desktop_acp_install::install_get).post(super::desktop_acp_install::install_post).delete(super::desktop_acp_install::install_delete))
        .route(
            "/desktop/acp-python",
            get(super::desktop_acp_install::python_status).post(super::desktop_acp_install::python_install),
        )
        .route(
            "/desktop/mcp-install/{extension}",
            get(super::desktop_mcp_install::instructions).post(super::desktop_mcp_install::start),
        )
        .route(
            "/desktop/mcp-install/{extension}/progress",
            get(super::desktop_mcp_install::progress),
        )
        .route("/desktop/mcp-install/{extension}/status", get(super::desktop_mcp_install::status))
        .route(
            "/desktop/acp-diagnostic/{id}",
            post(acp_diagnostic_request).delete(acp_diagnostic_cancel),
        )
        .route("/desktop/tool-content/{tool_type}", get(tool_content_get).put(tool_content_put))
        .route("/desktop/skills", get(super::desktop_skills::catalog_get))
        .route("/desktop/skills/detail", get(super::desktop_skills::detail_get))
        .route("/desktop/skills/create", post(super::desktop_skills::create_post))
        .route(
            "/desktop/skills/install-built-in",
            post(super::desktop_skills::install_builtin_post),
        )
        .route("/desktop/skills/set-enabled", post(super::desktop_skills::set_enabled_post))
        .route("/desktop/skills/delete", post(super::desktop_skills::delete_post))
        .route("/desktop/external-apps", get(external_apps_get))
        .route("/desktop/external-apps/open", post(external_apps_open_post))
        .route("/desktop/external-path/kind", post(external_path_kind_post))
        .route("/desktop/file-manager", post(super::file_manager::open_post))
        .route("/desktop/external-path/reveal", post(external_path_reveal_post))
        .route("/desktop/service/{command}", post(service_command_post))
        .route(
            "/desktop/project-preferences",
            get(project_preferences_get).put(project_preferences_put),
        )
}

#[derive(Debug, Clone, Deserialize)]
struct ServiceCommandPath {
    command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct ServiceCommandResponse {
    command: String,
    output: String,
}

async fn service_command_post(
    Path(params): Path<ServiceCommandPath>,
) -> Result<Json<ServiceCommandResponse>, ApiError> {
    let command = normalize_service_command(&params.command)
        .ok_or_else(|| ApiError::bad_request("unsupported service command"))?;
    let config = Config::load_or_init().await.map_err(|err| ApiError::internal(err.to_string()))?;
    let config_dir = config
        .config_path
        .parent()
        .map(FsPath::to_path_buf)
        .ok_or_else(|| ApiError::internal("config path has no parent"))?;

    let output = if command == "restart" {
        schedule_cli_service_command(command, config_dir).map_err(ApiError::bad_request)?
    } else {
        tokio::task::spawn_blocking(move || run_cli_service_command(command, config_dir))
            .await
            .map_err(|err| ApiError::internal(err.to_string()))?
            .map_err(ApiError::bad_request)?
    };

    Ok(Json(ServiceCommandResponse { command: command.to_string(), output }))
}

fn normalize_service_command(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "install" => Some("install"),
        "start" => Some("start"),
        "stop" => Some("stop"),
        "restart" => Some("restart"),
        "status" => Some("status"),
        "uninstall" => Some("uninstall"),
        _ => None,
    }
}

fn run_cli_service_command(command: &'static str, config_dir: PathBuf) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|err| format!("定位当前 CLI 失败: {err}"))?;
    let output = Command::new(&exe)
        .arg("--config-dir")
        .arg(&config_dir)
        .arg("service")
        .arg(command)
        .output()
        .map_err(|err| format!("执行 {} service {command} 失败: {err}", exe.display()))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if output.status.success() {
        return Ok(if stdout.is_empty() { stderr } else { stdout });
    }

    let detail = if stderr.is_empty() { stdout } else { stderr };
    if detail.is_empty() {
        Err(format!("service {command} 退出状态异常: {}", output.status))
    } else {
        Err(detail)
    }
}

fn schedule_cli_service_command(
    command: &'static str,
    config_dir: PathBuf,
) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|err| format!("定位当前 CLI 失败: {err}"))?;
    let mut process = Command::new(&exe);
    process
        .arg("--config-dir")
        .arg(&config_dir)
        .arg("service")
        .arg(command)
        .env(SERVICE_COMMAND_DELAY_ENV, RESTART_COMMAND_DELAY_MS)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    detach_command(&mut process);
    process
        .spawn()
        .map_err(|err| format!("提交 {} service {command} 后台任务失败: {err}", exe.display()))?;

    Ok(format!("service {command} 已提交，后台将重启服务并自动恢复本机 gateway。"))
}

#[cfg(unix)]
fn detach_command(command: &mut Command) {
    use std::os::unix::process::CommandExt;

    command.process_group(0);
}

#[cfg(not(unix))]
fn detach_command(_command: &mut Command) {}

#[path = "note_files.rs"]
mod note_files;
#[path = "note_store.rs"]
mod note_store;
#[path = "memos.rs"]
mod memos;
#[path = "browser_data.rs"]
mod browser_data;
#[path = "stickies.rs"]
mod stickies;

pub fn preferences_router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/desktop/preferences", get(preferences_get).patch(preferences_patch))
        .route("/desktop/note-files", post(note_files::upload)
            .layer(axum::extract::DefaultBodyLimit::max(gateway_desktop_settings::note_files::MAX_BYTES))
            .get(note_files::download))
        .route("/desktop/browser-data", get(browser_data::load).put(browser_data::save))
        .route("/desktop/memos", get(memos::load).post(memos::create).put(memos::save))
        .route("/desktop/memos/evaluate", post(memos::evaluate))
        .route("/desktop/stickies", get(stickies::load).post(stickies::create).put(stickies::save))
}

async fn preferences_get(
    Extension(tenant): Extension<TenantScope>,
) -> Result<Json<Value>, ApiError> {
    run_desktop_settings_task(move |store| preferences_get_from_store(store, &tenant)).await
}

async fn preferences_patch(
    Extension(tenant): Extension<TenantScope>,
    Json(patch): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    run_desktop_settings_task(move |store| preferences_patch_in_store(store, &tenant, Json(patch)))
        .await
}

fn preferences_get_from_store(
    store: &GatewaySettingsStore,
    tenant: &TenantScope,
) -> Result<Json<Value>, ApiError> {
    let raw = store
        .get(tenant, DESKTOP_PREFERENCES_NAMESPACE, DEFAULT_CONFIG_KEY)
        .map_err(|error| ApiError::internal(error.to_string()))?;
    let value = decode_preferences(raw.as_deref())
        .map_err(|error| ApiError::internal(format!("invalid desktop preferences: {error}")))?;
    Ok(Json(preferences_for_user(value, tenant)))
}

fn preferences_patch_in_store(
    store: &GatewaySettingsStore,
    tenant: &TenantScope,
    Json(patch): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    store
        .update(
            tenant,
            DESKTOP_PREFERENCES_NAMESPACE,
            DEFAULT_CONFIG_KEY,
            |raw| {
                let mut current = decode_preferences(raw)?;
                if let Some(fields) = patch.as_object() {
                    let (personal, mut shared): (Map<String, Value>, Map<String, Value>) = fields
                        .iter()
                        .filter(|(key, _)| key.as_str() != COMPOSER_MODES_BY_USER)
                        .map(|(key, value)| (key.clone(), value.clone()))
                        .partition(|(key, _)| USER_PREFERENCE_KEYS.contains(&key.as_str()));
                    if !personal.is_empty() {
                        let mut users = current
                            .get(COMPOSER_MODES_BY_USER)
                            .and_then(Value::as_object)
                            .cloned()
                            .unwrap_or_default();
                        let user = tenant.user_id().as_ref();
                        let mut modes = users.remove(user).unwrap_or(Value::Null);
                        merge_preferences_patch(&mut modes, &Value::Object(personal));
                        if modes.as_object().is_some_and(|modes| !modes.is_empty()) {
                            users.insert(user.to_owned(), modes);
                        }
                        shared.insert(COMPOSER_MODES_BY_USER.into(), Value::Object(users));
                    }
                    merge_preferences_patch(&mut current, &Value::Object(shared));
                } else {
                    merge_preferences_patch(&mut current, &patch);
                }
                let payload = serde_json::to_string(&current)?;
                Ok((Json(preferences_for_user(current, tenant)), Some(payload)))
            },
        )
        .map_err(|error| ApiError::internal(error.to_string()))
}

fn decode_preferences(payload: Option<&str>) -> serde_json::Result<Value> {
    payload.map(serde_json::from_str).transpose().map(|value| value.unwrap_or(Value::Null))
}

fn preferences_for_user(mut value: Value, tenant: &TenantScope) -> Value {
    if let Some(fields) = value.as_object_mut() {
        let users = fields.remove(COMPOSER_MODES_BY_USER);
        let personal = users.as_ref().and_then(|users| users.get(tenant.user_id().as_ref()));
        for &key in USER_PREFERENCE_KEYS {
            fields.remove(key);
            if let Some(mode) = personal.and_then(|modes| modes.get(key)) {
                fields.insert(key.into(), mode.clone());
            }
        }
    }
    value
}

fn desktop_settings_store() -> Result<GatewaySettingsStore, ApiError> {
    let database = GlobalDatabase::for_home(&agent_paths::paths().home)
        .map_err(|error| ApiError::internal(error.to_string()))?;
    GatewaySettingsStore::new(database).map_err(|error| ApiError::internal(error.to_string()))
}

async fn run_desktop_settings_task<T: Send + 'static>(
    task: impl FnOnce(&GatewaySettingsStore) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(move || {
        let store = desktop_settings_store()?;
        task(&store)
    })
    .await
    .map_err(|error| ApiError::internal(format!("desktop settings task failed: {error}")))?
}

fn merge_preferences_patch(current: &mut Value, patch: &Value) {
    use gateway_desktop_settings::{OPEN_PROJECT_TABS_PREF_KEY as TABS, OPEN_TAB_LAYOUT_PREF_KEY as LAYOUT};
    if !current.is_object() {
        *current = serde_json::json!({});
    }

    let Some(obj) = current.as_object_mut() else {
        return;
    };
    let Some(patch_obj) = patch.as_object() else {
        return;
    };

    for (k, v) in patch_obj {
        if k == LAYOUT {
            // Layout slots index the sanitized list from this same patch.
            continue;
        } else if v.is_null() {
            obj.remove(k);
            if k == TABS {
                obj.remove(LAYOUT);
            }
        } else if k == TABS {
            let Some(entries) = v.as_array() else { continue };
            let tabs: Vec<_> = entries.iter()
                .filter_map(gateway_desktop_settings::SavedTab::from_preference)
                .collect();
            if entries.is_empty() || !tabs.is_empty() {
                obj.insert(k.clone(), serde_json::json!(tabs));
                obj.remove(LAYOUT);
                if tabs.len() == entries.len()
                    && let Some(layout) = patch_obj.get(LAYOUT).filter(|value| value.is_object())
                {
                    obj.insert(LAYOUT.into(), layout.clone());
                }
            }
        } else if k == gateway_desktop_settings::PROJECT_RESOURCE_TABS_PREF_KEY {
            merge_project_resource_tabs(obj, v);
        } else {
            obj.insert(k.clone(), v.clone());
        }
    }
}

fn merge_project_resource_tabs(preferences: &mut Map<String, Value>, patch: &Value) {
    use gateway_desktop_settings::{PROJECT_RESOURCE_TABS_PREF_KEY as KEY, ProjectResourceTab};

    let Some(changes) = patch.as_object() else { return };
    let mut projects = match preferences.remove(KEY) {
        Some(Value::Object(projects)) => projects,
        _ => Map::new(),
    };
    for (project, tabs) in changes {
        let Some(tabs) = tabs.as_array() else { continue };
        if project.trim().is_empty() || project.contains('\0') {
            continue;
        }
        if tabs.is_empty() {
            projects.remove(project);
            continue;
        }
        let targets: Vec<_> = tabs.iter().filter_map(ProjectResourceTab::from_preference).collect();
        if !targets.is_empty() {
            projects.insert(project.clone(), serde_json::json!(targets));
        }
    }
    if !projects.is_empty() {
        preferences.insert(KEY.into(), Value::Object(projects));
    }
}

#[derive(Debug, Clone, Deserialize)]
struct ToolContentPath {
    tool_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ToolContentBody {
    content: String,
}

async fn tool_content_get(Path(params): Path<ToolContentPath>) -> Result<Json<Value>, ApiError> {
    let tool_type = params.tool_type;
    if !TOOL_CONTENT_TYPES.contains(&tool_type.as_str()) {
        return Err(ApiError::bad_request("unsupported tool content type"));
    }
    let key = ["desktop".to_string(), "tool_content".to_string(), tool_type.clone()];
    let key_refs: Vec<&str> = key.iter().map(String::as_str).collect();
    let content: ToolContentBody =
        storage::read(&key_refs).await.unwrap_or(ToolContentBody { content: String::new() });
    Ok(Json(serde_json::json!({ "content": content.content })))
}

async fn tool_content_put(
    Path(params): Path<ToolContentPath>,
    Json(body): Json<ToolContentBody>,
) -> Result<Json<Value>, ApiError> {
    let tool_type = params.tool_type;
    if !TOOL_CONTENT_TYPES.contains(&tool_type.as_str()) {
        return Err(ApiError::bad_request("unsupported tool content type"));
    }
    let key = ["desktop".to_string(), "tool_content".to_string(), tool_type.clone()];
    let key_refs: Vec<&str> = key.iter().map(String::as_str).collect();
    storage::write(&key_refs, &body).await.map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(serde_json::json!({ "content": body.content })))
}

#[derive(Debug, Deserialize)]
struct ProjectPreferencesQuery {
    project_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProjectPreferencesBody {
    model: String,
    #[serde(default)]
    acp_agent: Option<String>,
}

#[derive(Debug, Serialize)]
struct ProjectPreferencesResponse {
    model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    acp_agent: Option<String>,
}

async fn project_preferences_get(
    Extension(tenant): Extension<TenantScope>,
    Query(query): Query<ProjectPreferencesQuery>,
) -> Result<Json<ProjectPreferencesResponse>, ApiError> {
    run_desktop_settings_task(move |store| {
        project_preferences_get_from_store(store, &tenant, Query(query))
    })
    .await
}

fn project_preferences_get_from_store(
    store: &GatewaySettingsStore,
    tenant: &TenantScope,
    Query(query): Query<ProjectPreferencesQuery>,
) -> Result<Json<ProjectPreferencesResponse>, ApiError> {
    validate_project_path(&query.project_path)?;
    let payload = store
        .get(tenant, DESKTOP_PROJECT_PREFERENCES_NAMESPACE, &query.project_path)
        .map_err(|error| ApiError::internal(error.to_string()))?
        .ok_or_else(|| ApiError::not_found("project preferences not found"))?;
    let prefs: ProjectPreferencesBody = serde_json::from_str(&payload).map_err(|error| {
        ApiError::internal(format!("invalid desktop project preferences: {error}"))
    })?;
    Ok(Json(ProjectPreferencesResponse {
        model: prefs.model,
        acp_agent: prefs.acp_agent,
    }))
}

async fn project_preferences_put(
    Extension(tenant): Extension<TenantScope>,
    Query(query): Query<ProjectPreferencesQuery>,
    Json(body): Json<ProjectPreferencesBody>,
) -> Result<Json<ProjectPreferencesResponse>, ApiError> {
    run_desktop_settings_task(move |store| {
        project_preferences_put_in_store(store, &tenant, Query(query), Json(body))
    })
    .await
}

fn project_preferences_put_in_store(
    store: &GatewaySettingsStore,
    tenant: &TenantScope,
    Query(query): Query<ProjectPreferencesQuery>,
    Json(body): Json<ProjectPreferencesBody>,
) -> Result<Json<ProjectPreferencesResponse>, ApiError> {
    validate_project_path(&query.project_path)?;
    let payload =
        serde_json::to_string(&body).map_err(|error| ApiError::internal(error.to_string()))?;
    store
        .upsert(tenant, DESKTOP_PROJECT_PREFERENCES_NAMESPACE, &query.project_path, &payload)
        .map_err(|error| ApiError::internal(error.to_string()))?;
    Ok(Json(ProjectPreferencesResponse {
        model: body.model,
        acp_agent: body.acp_agent,
    }))
}

fn validate_project_path(project_path: &str) -> Result<(), ApiError> {
    if project_path.trim().is_empty() {
        return Err(ApiError::bad_request("project path must not be empty"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "desktop_tests.rs"]
mod desktop_tests;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct ExternalAppState {
    id: String,
    available: bool,
}

#[derive(Debug, Serialize)]
struct ExternalAppsResponse {
    platform: &'static str,
    apps: Vec<ExternalAppState>,
}

#[derive(Debug, Default, Deserialize)]
struct ExternalAppsQuery {
    #[serde(default)]
    refresh: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct ExternalOpenRequest {
    path: String,
    target: String,
}

#[derive(Debug, Deserialize)]
struct ExternalPathRequest {
    path: String,
}

const EXTERNAL_APPS_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(60);

#[derive(Clone)]
struct CachedExternalApps {
    apps: Vec<ExternalAppState>,
    fetched_at: std::time::Instant,
}

static EXTERNAL_APPS_CACHE: std::sync::LazyLock<std::sync::Mutex<Option<CachedExternalApps>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(None));

async fn cached_external_apps_with<F>(
    cache: &std::sync::Mutex<Option<CachedExternalApps>>,
    ttl: std::time::Duration,
    force_refresh: bool,
    detect: F,
) -> Result<Vec<ExternalAppState>, ApiError>
where
    F: FnOnce() -> Vec<ExternalAppState> + Send + 'static,
{
    if !force_refresh
        && let Ok(guard) = cache.lock()
        && let Some(entry) = guard.as_ref()
        && entry.fetched_at.elapsed() < ttl
    {
        return Ok(entry.apps.clone());
    }

    let apps = tokio::task::spawn_blocking(detect).await.map_err(|error| {
        ApiError::internal(format!("detect external apps task failed: {error}"))
    })?;

    if let Ok(mut guard) = cache.lock() {
        *guard = Some(CachedExternalApps {
            apps: apps.clone(),
            fetched_at: std::time::Instant::now(),
        });
    }
    Ok(apps)
}

async fn external_apps_get(
    Query(query): Query<ExternalAppsQuery>,
) -> Result<Json<ExternalAppsResponse>, ApiError> {
    let force_refresh = query.refresh.unwrap_or(false);
    let apps = cached_external_apps_with(
        &EXTERNAL_APPS_CACHE,
        EXTERNAL_APPS_CACHE_TTL,
        force_refresh,
        detect_external_apps,
    )
    .await?;
    Ok(Json(ExternalAppsResponse { platform: host_platform(), apps }))
}

async fn external_apps_open_post(
    Json(body): Json<ExternalOpenRequest>,
) -> Result<Json<Value>, ApiError> {
    open_project_path_in_external(&body.path, &body.target).map_err(ApiError::bad_request)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn external_path_reveal_post(
    Json(body): Json<ExternalPathRequest>,
) -> Result<Json<Value>, ApiError> {
    reveal_path_in_file_manager(&body.path).map_err(ApiError::bad_request)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn external_path_kind_post(
    Json(body): Json<ExternalPathRequest>,
) -> Result<Json<FileNodeKind>, ApiError> {
    let path = FsPath::new(&body.path);
    if !is_absolute_local_path(&body.path) {
        return Err(ApiError::bad_request("expected an absolute local path"));
    }
    let metadata = tokio::fs::metadata(path)
        .await
        .map_err(|error| ApiError::bad_request(error.to_string()))?;
    if metadata.is_file() {
        Ok(Json(FileNodeKind::File))
    } else if metadata.is_dir() {
        Ok(Json(FileNodeKind::Directory))
    } else {
        Err(ApiError::bad_request("path is neither a regular file nor a directory"))
    }
}

pub(super) fn is_absolute_local_path(path: &str) -> bool {
    FsPath::new(path).is_absolute()
        && !path.starts_with("//")
        && !path.starts_with("\\\\")
        && !path.chars().any(char::is_control)
}

fn detect_external_apps() -> Vec<ExternalAppState> {
    let mut apps: Vec<ExternalAppState> = Vec::new();
    apps.push(ExternalAppState { id: "finder".to_string(), available: true });

    #[cfg(target_os = "macos")]
    {
        let app_exists = |bundle_path: &str| std::path::Path::new(bundle_path).exists();
        apps.push(ExternalAppState {
            id: "vscode".to_string(),
            available: app_exists("/Applications/Visual Studio Code.app"),
        });
        apps.push(ExternalAppState {
            id: "cursor".to_string(),
            available: app_exists("/Applications/Cursor.app"),
        });
        apps.push(ExternalAppState {
            id: "trae".to_string(),
            available: app_exists("/Applications/Trae.app")
                || app_exists("/Applications/Trae IDE.app"),
        });
        apps.push(ExternalAppState {
            id: "windsurf".to_string(),
            available: app_exists("/Applications/Windsurf.app"),
        });
        apps.push(ExternalAppState {
            id: "kiro".to_string(),
            available: app_exists("/Applications/Kiro.app"),
        });
        apps.push(ExternalAppState {
            id: "zed".to_string(),
            available: app_exists("/Applications/Zed.app"),
        });
        apps.push(ExternalAppState {
            id: "textmate".to_string(),
            available: app_exists("/Applications/TextMate.app"),
        });
        apps.push(ExternalAppState {
            id: "antigravity".to_string(),
            available: app_exists("/Applications/Antigravity.app"),
        });
        apps.push(ExternalAppState {
            id: "terminal".to_string(),
            available: app_exists("/System/Applications/Utilities/Terminal.app")
                || app_exists("/Applications/Utilities/Terminal.app"),
        });
        apps.push(ExternalAppState {
            id: "iterm2".to_string(),
            available: app_exists("/Applications/iTerm.app"),
        });
        apps.push(ExternalAppState {
            id: "ghostty".to_string(),
            available: app_exists("/Applications/Ghostty.app"),
        });
        apps.push(ExternalAppState {
            id: "xcode".to_string(),
            available: app_exists("/Applications/Xcode.app"),
        });
        apps.push(ExternalAppState {
            id: "android-studio".to_string(),
            available: app_exists("/Applications/Android Studio.app"),
        });
        apps.push(ExternalAppState {
            id: "sublime-text".to_string(),
            available: app_exists("/Applications/Sublime Text.app"),
        });
    }

    #[cfg(windows)]
    {
        let path_env = std::env::var_os("PATH");
        let pathext_env = std::env::var_os("PATHEXT");
        let cmd_exists = |cmd: &str| {
            command_exists_in_windows_path(cmd, path_env.as_deref(), pathext_env.as_deref())
        };
        apps.push(ExternalAppState { id: "trae".to_string(), available: cmd_exists("trae") });
        apps.push(ExternalAppState {
            id: "windsurf".to_string(),
            available: cmd_exists("windsurf"),
        });
        apps.push(ExternalAppState { id: "kiro".to_string(), available: cmd_exists("kiro") });
        apps.push(ExternalAppState { id: "cursor".to_string(), available: cmd_exists("cursor") });
        apps.push(ExternalAppState { id: "vscode".to_string(), available: cmd_exists("code") });
        apps.push(ExternalAppState { id: "zed".to_string(), available: cmd_exists("zed") });
        apps.push(ExternalAppState {
            id: "sublime-text".to_string(),
            available: cmd_exists("subl"),
        });
        apps.push(ExternalAppState { id: "powershell".to_string(), available: true });
    }

    #[cfg(target_os = "linux")]
    {
        let path_env = std::env::var_os("PATH");
        let cmd_exists = |cmd: &str| command_exists_in_unix_path(cmd, path_env.as_deref());
        apps.push(ExternalAppState { id: "trae".to_string(), available: cmd_exists("trae") });
        apps.push(ExternalAppState {
            id: "windsurf".to_string(),
            available: cmd_exists("windsurf"),
        });
        apps.push(ExternalAppState { id: "kiro".to_string(), available: cmd_exists("kiro") });
        apps.push(ExternalAppState { id: "cursor".to_string(), available: cmd_exists("cursor") });
        apps.push(ExternalAppState { id: "vscode".to_string(), available: cmd_exists("code") });
        apps.push(ExternalAppState { id: "zed".to_string(), available: cmd_exists("zed") });
        apps.push(ExternalAppState {
            id: "sublime-text".to_string(),
            available: cmd_exists("subl"),
        });
    }

    apps
}

#[cfg(all(unix, any(not(target_os = "macos"), test)))]
fn is_executable_unix_file(path: &FsPath) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && (metadata.permissions().mode() & 0o111) != 0)
}

#[cfg(all(unix, any(not(target_os = "macos"), test)))]
fn command_exists_in_unix_path(command: &str, path_env: Option<&std::ffi::OsStr>) -> bool {
    let command = command.trim();
    if command.is_empty() {
        return false;
    }
    if command.contains('/') {
        return is_executable_unix_file(FsPath::new(command));
    }
    let Some(path_env) = path_env else {
        return false;
    };
    for dir in std::env::split_paths(path_env) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        if is_executable_unix_file(&dir.join(command)) {
            return true;
        }
    }
    false
}

#[cfg(any(windows, test))]
fn command_exists_in_windows_path(
    command: &str,
    path_env: Option<&std::ffi::OsStr>,
    pathext_env: Option<&std::ffi::OsStr>,
) -> bool {
    let command = command.trim();
    if command.is_empty() {
        return false;
    }
    let default_pathext = ".COM;.EXE;.BAT;.CMD";
    let pathext_owned = pathext_env.and_then(|value| value.to_str()).unwrap_or(default_pathext);
    let extensions: Vec<String> = pathext_owned
        .split(';')
        .map(str::trim)
        .filter(|ext| !ext.is_empty())
        .map(|ext| if ext.starts_with('.') { ext.to_string() } else { format!(".{ext}") })
        .collect();
    let check_in_dir = |dir: &FsPath| {
        let direct = dir.join(command);
        if FsPath::new(command).extension().is_some() && direct.is_file() {
            return true;
        }
        for ext in &extensions {
            if dir.join(format!("{command}{ext}")).is_file() {
                return true;
            }
            let lower = ext.to_ascii_lowercase();
            if lower != *ext && dir.join(format!("{command}{lower}")).is_file() {
                return true;
            }
        }
        false
    };
    if command.contains('\\') || command.contains('/') {
        let path = FsPath::new(command);
        if path.is_file() {
            return true;
        }
        return path.parent().is_some_and(|parent| {
            let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
                return false;
            };
            extensions.iter().any(|ext| parent.join(format!("{name}{ext}")).is_file())
        });
    }
    let Some(path_env) = path_env else {
        return false;
    };
    for dir in std::env::split_paths(path_env) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        if check_in_dir(&dir) {
            return true;
        }
    }
    false
}

fn host_platform() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "macos"
    }

    #[cfg(windows)]
    {
        "windows"
    }

    #[cfg(all(not(target_os = "macos"), not(windows)))]
    {
        "linux"
    }
}

fn reveal_path_in_file_manager(path: &str) -> Result<(), String> {
    let path = decode_file_url_path(path);
    let p = std::path::Path::new(&path);
    #[cfg(target_os = "macos")]
    {
        if std::process::Command::new("open").args(["-R", &path]).spawn().is_err() {
            if let Some(dir) = p.parent() {
                os_default_open(&dir.to_string_lossy())?;
            } else {
                os_default_open(&path)?;
            }
        }
    }
    #[cfg(windows)]
    {
        if std::process::Command::new("explorer").args(["/select,", &path]).spawn().is_err() {
            if let Some(dir) = p.parent() {
                os_default_open(&dir.to_string_lossy())?;
            } else {
                os_default_open(&path)?;
            }
        }
    }
    #[cfg(all(not(target_os = "macos"), not(windows)))]
    {
        if let Some(dir) = p.parent() {
            os_default_open(&dir.to_string_lossy())?;
        } else {
            os_default_open(&path)?;
        }
    }
    Ok(())
}

fn decode_file_url_path(path_or_url: &str) -> String {
    let raw = path_or_url
        .strip_prefix("file:///")
        .or_else(|| path_or_url.strip_prefix("file://"))
        .unwrap_or(path_or_url);
    let decoded = urlencoding::decode(raw)
        .map(|value| value.into_owned())
        .unwrap_or_else(|_| raw.to_string());
    #[cfg(not(windows))]
    {
        let has_file_scheme = path_or_url.starts_with("file://");
        let has_triple_slash = path_or_url.starts_with("file:///");
        if has_file_scheme && has_triple_slash && !decoded.starts_with('/') {
            return format!("/{}", decoded);
        }
    }
    #[cfg(windows)]
    {
        if decoded.starts_with('/') {
            let bytes = decoded.as_bytes();
            if bytes.len() > 2 && bytes[2] == b':' {
                return decoded[1..].to_string();
            }
        }
    }
    decoded
}

pub(super) fn os_default_open(path: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|err| err.to_string())
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|err| err.to_string())
    }
    #[cfg(all(not(target_os = "macos"), not(windows)))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|err| err.to_string())
    }
}

fn open_project_path_in_external(path: &str, target: &str) -> Result<(), String> {
    let path = if matches!(target, "terminal" | "iterm2" | "ghostty" | "powershell")
        && FsPath::new(path).is_file()
    {
        FsPath::new(path).parent().and_then(FsPath::to_str).ok_or("missing file directory")?
    } else {
        path
    };
    match target {
        "default" if FsPath::new(path).is_absolute() && FsPath::new(path).is_file() => {
            os_default_open(path)
        }
        "finder" => os_default_open(path),
        "vscode" => {
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .args(["-a", "Visual Studio Code", path])
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
            #[cfg(not(target_os = "macos"))]
            {
                if std::process::Command::new("code").arg(path).spawn().is_err() {
                    os_default_open(path)
                } else {
                    Ok(())
                }
            }
        }
        "cursor" => {
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .args(["-a", "Cursor", path])
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
            #[cfg(not(target_os = "macos"))]
            {
                if std::process::Command::new("cursor").arg(path).spawn().is_err() {
                    os_default_open(path)
                } else {
                    Ok(())
                }
            }
        }
        "trae" => {
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .args(["-a", "Trae", path])
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
            #[cfg(not(target_os = "macos"))]
            {
                if std::process::Command::new("trae").arg(path).spawn().is_err() {
                    os_default_open(path)
                } else {
                    Ok(())
                }
            }
        }
        "windsurf" => {
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .args(["-a", "Windsurf", path])
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
            #[cfg(not(target_os = "macos"))]
            {
                if std::process::Command::new("windsurf").arg(path).spawn().is_err() {
                    os_default_open(path)
                } else {
                    Ok(())
                }
            }
        }
        "kiro" => {
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .args(["-a", "Kiro", path])
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
            #[cfg(not(target_os = "macos"))]
            {
                if std::process::Command::new("kiro").arg(path).spawn().is_err() {
                    os_default_open(path)
                } else {
                    Ok(())
                }
            }
        }
        "zed" => {
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .args(["-a", "Zed", path])
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
            #[cfg(not(target_os = "macos"))]
            {
                if std::process::Command::new("zed").arg(path).spawn().is_err() {
                    os_default_open(path)
                } else {
                    Ok(())
                }
            }
        }
        "iterm2" => {
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .args(["-a", "iTerm", path])
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
            #[cfg(not(target_os = "macos"))]
            {
                os_default_open(path)
            }
        }
        "terminal" => {
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .args(["-a", "Terminal", path])
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
            #[cfg(not(target_os = "macos"))]
            {
                os_default_open(path)
            }
        }
        "textmate" => {
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .args(["-a", "TextMate", path])
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
            #[cfg(not(target_os = "macos"))]
            {
                os_default_open(path)
            }
        }
        "antigravity" => {
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .args(["-a", "Antigravity", path])
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
            #[cfg(not(target_os = "macos"))]
            {
                os_default_open(path)
            }
        }
        "ghostty" => {
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .args(["-a", "Ghostty", path])
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
            #[cfg(not(target_os = "macos"))]
            {
                os_default_open(path)
            }
        }
        "xcode" => {
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .args(["-a", "Xcode", path])
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
            #[cfg(not(target_os = "macos"))]
            {
                os_default_open(path)
            }
        }
        "android-studio" => {
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .args(["-a", "Android Studio", path])
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
            #[cfg(not(target_os = "macos"))]
            {
                os_default_open(path)
            }
        }
        "powershell" => {
            #[cfg(windows)]
            {
                std::process::Command::new("powershell")
                    .arg("-NoExit")
                    .current_dir(path)
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
            #[cfg(not(windows))]
            {
                os_default_open(path)
            }
        }
        "sublime-text" => {
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .args(["-a", "Sublime Text", path])
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            }
            #[cfg(not(target_os = "macos"))]
            {
                if std::process::Command::new("subl").arg(path).spawn().is_err() {
                    os_default_open(path)
                } else {
                    Ok(())
                }
            }
        }
        _ => Err("unsupported external app target".to_string()),
    }
}

fn acp_probes()
-> &'static std::sync::Mutex<std::collections::HashMap<String, tokio_util::sync::CancellationToken>>
{
    static PROBES: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, tokio_util::sync::CancellationToken>>,
    > = std::sync::OnceLock::new();
    PROBES.get_or_init(Default::default)
}

struct AcpProbeGuard(String);
impl Drop for AcpProbeGuard {
    fn drop(&mut self) {
        if let Some(token) = acp_probes().lock().unwrap_or_else(|e| e.into_inner()).remove(&self.0)
        {
            token.cancel();
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum AcpDiagnosticRequest {
    Builtin { builtin: String },
    Command(acp_types::AcpAgentConfig),
}

async fn acp_diagnostic_request(
    id: Path<String>,
    Json(request): Json<AcpDiagnosticRequest>,
) -> Result<Json<String>, ApiError> {
    let config = match request {
        #[cfg(windows)]
        AcpDiagnosticRequest::Builtin { builtin } if builtin == "corust-agent" => {
            return run_acp_diagnostic(id.0, AcpDiagnosticLaunch::IsolatedCorust).await;
        }
        AcpDiagnosticRequest::Builtin { builtin }
            if builtin == acp_agent_registry::EMPLOYEE_ACP_BACKEND =>
        {
            let command = acp_agent_registry::employee_acp_executable()
                .map_err(|error| ApiError::internal(error.to_string()))?
                .into_os_string()
                .into_string()
                .map_err(|_| ApiError::internal("bundled ACP executable path is not valid UTF-8"))?;
            acp_types::AcpAgentConfig {
                command,
                args: vec!["employee-acp-probe".into()],
                env: Default::default(),
            }
        }
        AcpDiagnosticRequest::Builtin { .. } => {
            return Err(ApiError::bad_request("unknown built-in ACP diagnostic"));
        }
        AcpDiagnosticRequest::Command(config) => config,
    };
    acp_diagnostic_post(id, Json(config)).await
}

async fn acp_diagnostic_post(
    Path(id): Path<String>,
    Json(config): Json<acp_types::AcpAgentConfig>,
) -> Result<Json<String>, ApiError> {
    if config.command.trim().is_empty() {
        return Err(ApiError::bad_request("invalid ACP diagnostic request"));
    }
    run_acp_diagnostic(id, AcpDiagnosticLaunch::Command(config)).await
}

enum AcpDiagnosticLaunch {
    Command(acp_types::AcpAgentConfig),
    #[cfg(windows)]
    IsolatedCorust,
}

async fn run_acp_diagnostic(
    id: String,
    launch: AcpDiagnosticLaunch,
) -> Result<Json<String>, ApiError> {
    if id.len() > 128 {
        return Err(ApiError::bad_request("invalid ACP diagnostic request"));
    }
    let cancellation = tokio_util::sync::CancellationToken::new();
    {
        let mut probes = acp_probes().lock().unwrap_or_else(|e| e.into_inner());
        if probes.len() >= 4 || probes.contains_key(&id) {
            return Err(ApiError::bad_request("ACP diagnostic busy"));
        }
        probes.insert(id.clone(), cancellation.clone());
    }
    let _guard = AcpProbeGuard(id.clone());
    let result = match launch {
        AcpDiagnosticLaunch::Command(config) =>
            acp_client::AcpClient::new("diagnostic", config).diagnose_connection(cancellation).await,
        #[cfg(windows)]
        AcpDiagnosticLaunch::IsolatedCorust =>
            acp_client::AcpClient::diagnose_isolated_windows_corust(cancellation).await,
    };
    let status = match result {
        acp_client::ConnectionDiagnostic::StartupFailed => "startup_failed",
        acp_client::ConnectionDiagnostic::HandshakeFailed => "handshake_failed",
        acp_client::ConnectionDiagnostic::AuthenticationRequired => "authentication_required",
        acp_client::ConnectionDiagnostic::Connected => "connected",
        acp_client::ConnectionDiagnostic::TimedOut => "timed_out",
        acp_client::ConnectionDiagnostic::Cancelled => "cancelled",
    };
    Ok(Json(status.into()))
}

async fn acp_diagnostic_cancel(Path(id): Path<String>) -> Json<bool> {
    let probes = acp_probes().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(token) = probes.get(&id) {
        token.cancel();
        Json(true)
    } else {
        Json(false)
    }
}
