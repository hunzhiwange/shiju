#![cfg(not(target_arch = "wasm32"))]

use std::collections::HashMap;
use std::convert::Infallible;
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::extract::{Extension, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::{get, post};
use serde_json::Value;
use tokio::sync::mpsc;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::ReceiverStream;
use vw_api_transport::id::TenantScope;

use agent_bus as bus;
use agent_config::runtime as config;
use agent_health as health;
use agent_installation as installation;
use agent_project as project;
use gateway_types::{ApiError, AppState};

async fn merged_global_acp_config() -> HashMap<String, config::AcpAgentConfig> {
    let global_cfg = config::get_global().await;
    merge_acp_config(&global_cfg)
}

fn merge_acp_config(global_cfg: &config::Config) -> HashMap<String, config::AcpAgentConfig> {
    acp_agent_registry::merge_agent_specs(Some(&acp_overrides(global_cfg)))
        .into_iter()
        .map(|(name, spec)| (name, launch_config(spec)))
        .collect()
}

fn acp_overrides(
    global_cfg: &config::Config,
) -> HashMap<String, acp_agent_registry::AgentCommandSpec> {
    global_cfg
        .acp_saved
        .iter()
        .chain(global_cfg.acp.iter())
        .map(|(name, spec)| {
            (
                name.clone(),
                acp_agent_registry::AgentCommandSpec {
                    display_name: name.trim().to_string(),
                    command: spec.command.trim().to_string(),
                    args: spec.args.clone(),
                    env: spec.env.clone(),
                },
            )
        })
        .collect()
}

fn launch_config(spec: acp_agent_registry::AgentCommandSpec) -> config::AcpAgentConfig {
    config::AcpAgentConfig { command: spec.command, args: spec.args, env: spec.env }
}

fn settings_acp_catalog(global_cfg: &config::Config) -> HashMap<String, config::AcpAgentConfig> {
    let mut catalog = merge_acp_config(global_cfg);
    catalog.extend(global_cfg.acp_saved.clone());
    catalog
}

pub fn router<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route("/global/health", get(global_health))
        .route("/global/event", get(global_event_sse))
        .route("/global/config", get(global_config_get).patch(global_config_patch))
        .route("/global/config/audit-log-path", get(audit_log_path))
        .route("/global/config/acp", get(global_config_acp_get))
        .route("/global/config/acp/defaults", get(global_config_acp_defaults_get))
        .route("/global/config/acp/catalog", get(global_acp_catalog_get))
        .route("/global/config/acp/installed", get(global_acp_installed_get))
        .route("/global/dispose", post(global_dispose))
}

pub fn stateful_router<E, C, H, F>(
    prepare_hooks: fn(&H, &config::Config) -> Result<F, config::Error>,
) -> Router<AppState<E, C, H>>
where
    E: Clone + Send + Sync + 'static,
    C: Clone + Send + Sync + 'static,
    H: Clone + Send + Sync + 'static,
    F: FnOnce() + Send + 'static,
{
    Router::new()
        .route("/global/health", get(global_health))
        .route("/global/event", get(global_event_sse))
        .route(
            "/global/config",
            get(global_config_get).patch(move |tenant, state, patch| {
                global_config_patch_stateful(tenant, state, patch, prepare_hooks)
            }),
        )
        .route("/global/config/audit-log-path", get(audit_log_path))
        .route("/global/config/acp", get(global_config_acp_get))
        .route("/global/config/acp/defaults", get(global_config_acp_defaults_get))
        .route("/global/config/acp/catalog", get(global_acp_catalog_get))
        .route("/global/config/acp/installed", get(global_acp_installed_get))
        .route("/global/dispose", post(global_dispose))
}

pub async fn global_health() -> Json<Value> {
    Json(serde_json::json!({
        "status": "ok",
        "healthy": true,
        "version": installation::version(),
        "health": health::snapshot_json()
    }))
}

const SERVER_CONNECTED_EVENT: &str =
    r#"{"directory":"global","payload":{"type":"server.connected","properties":{}}}"#;
const SERVER_HEARTBEAT_EVENT: &str =
    r#"{"directory":"global","payload":{"type":"server.heartbeat","properties":{}}}"#;

pub async fn global_event_sse() -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>>
{
    let (tx, rx) = mpsc::channel::<Event>(256);
    let tx_sub = tx.clone();
    let unsub = bus::global_subscribe_serialized(move |data| {
        let _ = tx_sub.try_send(Event::default().data(data.as_ref()));
    });

    let tx_task = tx.clone();
    tokio::spawn(async move {
        let _ = tx_task.try_send(Event::default().data(SERVER_CONNECTED_EVENT));

        let mut interval = tokio::time::interval(Duration::from_secs(30));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                biased;
                () = tx_task.closed() => break,
                _ = interval.tick() => {
                    if tx_task.send(Event::default().data(SERVER_HEARTBEAT_EVENT)).await.is_err() {
                        break;
                    }
                }
            }
        }
        unsub();
    });

    Sse::new(ReceiverStream::new(rx).map(Ok)).keep_alive(KeepAlive::new())
}

pub fn config_response(mut value: config::Config) -> Result<Json<Value>, ApiError> {
    config::encrypt_config_secrets(&mut value)
        .map_err(|error| ApiError::internal(error.to_string()))?;
    let value =
        serde_json::to_value(value).map_err(|error| ApiError::internal(error.to_string()))?;
    Ok(Json(value))
}

async fn audit_log_path(
    Extension(tenant): Extension<TenantScope>,
    axum::extract::ConnectInfo(peer): axum::extract::ConnectInfo<std::net::SocketAddr>,
    headers: axum::http::HeaderMap,
) -> Result<Json<String>, ApiError> {
    if !peer.ip().is_loopback()
        || headers.contains_key(axum::http::header::ORIGIN)
        || headers
            .keys()
            .any(|key| key.as_str() == "forwarded" || key.as_str().starts_with("x-forwarded-"))
    {
        return Err(ApiError {
            status: axum::http::StatusCode::FORBIDDEN,
            message: "audit log path requires a direct local connection".into(),
        });
    }
    let config = config::get_global_for_tenant(&tenant)
        .await
        .map_err(|error| ApiError::bad_request(error.to_string()))?;
    let directory = config
        .config_path
        .parent()
        .ok_or_else(|| ApiError::internal("missing configuration directory"))?;
    let path = config.security.audit.log_path.trim();
    let path = directory.join(if path.is_empty() { "audit.log" } else { path });
    std::path::absolute(path)
        .map_err(|error| ApiError::internal(error.to_string()))?
        .into_os_string()
        .into_string()
        .map(Json)
        .map_err(|_| ApiError::internal("invalid UTF-8 audit log path"))
}

pub async fn global_config_get(
    Extension(tenant): Extension<TenantScope>,
) -> Result<Json<Value>, ApiError> {
    let config = config::get_global_for_tenant(&tenant)
        .await
        .map_err(|error| ApiError::bad_request(error.to_string()))?;
    config_response(config)
}

async fn global_config_acp_defaults_get() -> Json<Value> {
    Json(
        serde_json::to_value(acp_agent_registry::built_in_agent_specs())
            .expect("serializable ACP defaults"),
    )
}

pub async fn global_config_acp_get() -> Json<Value> {
    Json(serde_json::to_value(merged_global_acp_config().await).unwrap_or(Value::Null))
}

async fn global_acp_catalog_get(
    Extension(tenant): Extension<TenantScope>,
) -> Result<Json<Value>, ApiError> {
    let global_cfg = config::get_global_for_tenant(&tenant)
        .await
        .map_err(|error| ApiError::bad_request(error.to_string()))?;
    let employee_enabled = global_cfg
        .agents
        .get(acp_agent_registry::EMPLOYEE_ACP_PROFILE)
        .is_none_or(|profile| profile.enabled);
    Ok(Json(serde_json::json!({
        "defaults": acp_agent_registry::built_in_agent_specs(),
        "catalog": settings_acp_catalog(&global_cfg),
        "configured": global_cfg.acp,
        "icons": global_cfg.acp_icons,
        "employee_enabled": employee_enabled,
    })))
}

pub async fn global_config_patch(
    Extension(tenant): Extension<TenantScope>,
    Json(patch): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    config::update_global_for_tenant(&tenant, patch)
        .await
        .map_err(|error| ApiError::bad_request(error.to_string()))?;
    Ok(Json(Value::Null))
}

static REFRESH_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn global_config_patch_stateful<E, C, H, F: FnOnce()>(
    Extension(tenant): Extension<TenantScope>,
    State(state): State<AppState<E, C, H>>,
    Json(patch): Json<Value>,
    prepare_hooks: fn(&H, &config::Config) -> Result<F, config::Error>,
) -> Result<Json<Value>, ApiError> {
    let changes_hooks = patch.get("hooks").is_some();
    // Serialize hook publication in the same order as hook writes. Other
    // config updates can continue to use the store's concurrent patch retries.
    let hook_guard = if changes_hooks { Some(REFRESH_LOCK.lock().await) } else { None };
    let publish = config::update_global_for_tenant_with_candidate(&tenant, patch, |next| {
        state
            .hook_runtime
            .as_ref()
            .filter(|_| changes_hooks)
            .map(|runtime| prepare_hooks(runtime, next))
            .transpose()
    })
    .await
    .map_err(|error| ApiError::bad_request(error.to_string()))?;
    let _refresh = match hook_guard {
        Some(guard) => guard,
        None => REFRESH_LOCK.lock().await,
    };
    if let Some(publish) = publish {
        publish();
    }
    let next = config::get_global_for_tenant(&tenant)
        .await
        .map_err(|error| ApiError::bad_request(error.to_string()))?;
    state.pairing.update_from_skeys(next.gateway.auth_enabled, &next.gateway.skeys);
    *state.config.lock() = next;
    Ok(Json(Value::Null))
}

pub async fn global_dispose() -> Result<Json<bool>, ApiError> {
    project::instance::dispose_all().await;
    let _ = bus::publish(
        bus::define("global.disposed"),
        serde_json::json!({}),
        Some("global".to_string()),
    );
    Ok(Json(true))
}

async fn global_acp_installed_get(
    Extension(tenant): Extension<TenantScope>,
) -> Result<Json<std::collections::BTreeMap<String, bool>>, ApiError> {
    let global_cfg = config::get_global_for_tenant(&tenant)
        .await
        .map_err(|error| ApiError::bad_request(error.to_string()))?;
    let installed = tokio::task::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        let mut catalog: HashMap<_, _> =
            acp_agent_registry::agent_registry::merge_linux_installation_status_specs(
                &acp_overrides(&global_cfg),
            )
            .into_iter()
            .map(|(name, (spec, discover))| (name, (launch_config(spec), discover)))
            .collect();
        #[cfg(not(target_os = "linux"))]
        let mut catalog: HashMap<_, _> = if cfg!(windows) {
            merge_acp_config(&global_cfg)
        } else {
            settings_acp_catalog(&global_cfg)
        }
        .into_iter()
        .map(|(name, config)| (name, (config, false)))
        .collect();
        if cfg!(any(target_os = "linux", windows)) {
            for (name, config) in &global_cfg.acp_saved {
                catalog.entry(name.clone()).or_insert_with(|| (config.clone(), false));
            }
        }
        catalog.into_iter().map(|(key, (config, _discover_source_default))| {
            #[cfg(target_os = "linux")]
            if _discover_source_default {
                let installed = acp_agent_registry::agent_registry::discover_linux_source_default_for_status(&key)
                    .ok()
                    .flatten()
                    .is_some_and(|command| acp_command_installed(&command));
                return (key, installed);
            }
            #[cfg(windows)]
            let reviewed = acp_agent_registry::agent_registry::desktop_permission_agent(&key)
                .is_none_or(|backend| acp_agent_registry::verify_windows_acp_installation(
                    backend, &config.command, &config.args,
                ).is_ok());
            #[cfg(not(windows))]
            let reviewed = acp_agent_registry::verify_linux_acp_installation(
                &key, &config.command, &config.args,
            ).is_ok();
            let installed = key == acp_agent_registry::EMPLOYEE_ACP_BACKEND
                || (reviewed && acp_command_installed(&config.command))
                || (cfg!(target_os = "linux")
                    && key == "droid"
                    && config.command == "droid"
                    && acp_agent_registry::reviewed_agent_command(&key)
                        .is_ok_and(|reviewed| reviewed.is_some_and(|(_, args)| args == config.args)));
            (key, installed)
        }).collect()
    })
    .await
    .map_err(|error| ApiError::internal(error.to_string()))?;
    Ok(Json(installed))
}

pub fn acp_command_installed(command: &str) -> bool {
    let name = command.trim().rsplit(['/', '\\']).next().unwrap_or_default().to_ascii_lowercase();
    if matches!(name.as_str(), "npx" | "npx.cmd" | "npx.exe" | "npx.bat" | "uvx" | "uvx.exe") {
        return false;
    }
    shell_command::resolve_executable(command).is_some()
}
