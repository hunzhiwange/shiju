use super::{
    AppState, MAX_BODY_SIZE,
    agent, api, handlers, health, middleware, openai_compat, request_timeout_middleware, skey_auth_middleware, sse,
    webhook, ws,
};
use crate::app::agent::config::{self, Config};
use crate::app::agent::memory::{self, Memory};
use crate::app::agent::runtime as agent_runtime;
use crate::app::agent::security::SecurityPolicy;
use crate::app::agent::tools::traits::ToolSpec;
use crate::app::agent::tools::{self, Tool};
use anyhow::{Context, Result};
use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware::{from_fn, from_fn_with_state};
use axum::routing::{delete, get, post, put};
use parking_lot::Mutex;
use std::net::SocketAddr;
use std::sync::Arc;
use tower_http::limit::RequestBodyLimitLayer;
use vw_api_transport::id::TenantScope;

use agent_gateway::bootstrap::gateway_provider;

#[derive(Debug, thiserror::Error)]
#[error("Failed to bind gateway on {address}")]
pub struct GatewayBindError {
    address: SocketAddr,
    #[source]
    source: std::io::Error,
}

impl GatewayBindError {
    pub fn is_address_in_use(&self) -> bool {
        self.source.kind() == std::io::ErrorKind::AddrInUse
    }
}

/// Run the HTTP gateway using axum with proper HTTP/1.1 compliance.
pub async fn run_gateway(host: &str, port: u16, config: Config) -> Result<()> {
    run_gateway_until(host, port, config, gateway_shutdown()).await
}

async fn gateway_shutdown() -> Result<()> {
    if let Some(path) = std::env::var_os("SHIJU_RELAX_GATEWAY_SHUTDOWN") {
        // The Relax launcher signals shutdown without invoking JIT signal handlers.
        while !tokio::fs::try_exists(&path).await.context("checking Relax gateway shutdown")? {
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        return Ok(());
    }
    crate::daemon::wait_for_shutdown_signal().await.map(|_| ())
}

pub(crate) async fn run_gateway_until(
    host: &str,
    port: u16,
    config: Config,
    shutdown: impl std::future::Future<Output = Result<()>>,
) -> Result<()> {
    let workbench = api::handlers::cli_workbench::LocalWorkbenchGateway::default();
    // The gateway startup future contains large config and router state.
    let result = tokio::select! {
        biased;
        result = shutdown => result,
        result = Box::pin(serve_gateway(host, port, config, workbench.clone())) => result,
    };
    workbench.shutdown().await;
    result
}

async fn initialize_gateway_memory(config: &Config) -> Arc<dyn Memory> {
    let memory_config = config.memory.clone();
    let storage_config = config.storage.provider.config.clone();
    let workspace_dir = config.workspace_dir.clone();
    let api_key = config.api_key.clone();
    let initialize_memory = tokio::task::spawn_blocking(move || {
        memory::create_memory_with_storage(
            &memory_config,
            Some(&storage_config),
            &workspace_dir,
            api_key.as_deref(),
        )
    });
    // Leave time for the rest of gateway startup before clients give up waiting for health.
    match tokio::time::timeout(memory::MEMORY_INITIALIZATION_TIMEOUT, initialize_memory).await {
        Ok(Ok(Ok(memory))) => {
            agent_health::mark_component_ok("memory");
            Arc::from(memory)
        }
        result => {
            let message = if result.is_err() {
                "Memory initialization timed out. Check the memory storage settings."
            } else {
                "Memory initialization failed. Check the memory storage settings."
            };
            tracing::warn!("{message}");
            agent_health::mark_component_error("memory", message);
            Arc::new(memory::NoneMemory::new())
        }
    }
}

#[cfg(target_os = "macos")]
fn raise_gateway_open_file_limit() {
    // The launchd soft limit can be exhausted by MCP pipes and workbench sessions
    // before SQLite or the HTTP listener can open another descriptor.
    const TARGET_OPEN_FILES: libc::rlim_t = 8192;
    let mut limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: `limit` is a writable rlimit for the duration of the call.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) } != 0 {
        tracing::warn!(error = %std::io::Error::last_os_error(), "could not read gateway open-file limit");
        return;
    }

    let target = TARGET_OPEN_FILES.min(limit.rlim_max);
    if target <= limit.rlim_cur {
        return;
    }

    let previous = limit.rlim_cur;
    limit.rlim_cur = target;
    // SAFETY: `limit` is initialized and retains the process's existing hard limit.
    if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) } != 0 {
        tracing::warn!(error = %std::io::Error::last_os_error(), previous, target, "could not raise gateway open-file limit");
    } else {
        tracing::info!(previous, target, "raised gateway open-file soft limit");
    }
}

#[allow(clippy::too_many_lines)]
async fn serve_gateway(
    host: &str,
    port: u16,
    mut config: Config,
    workbench: api::handlers::cli_workbench::LocalWorkbenchGateway,
) -> Result<()> {
    agent_gateway::bootstrap::validate_bind(host, &config)?;
    #[cfg(target_os = "macos")]
    raise_gateway_open_file_limit();
    config.gateway.skeys = config::load_gateway_skeys_for_tenant(&TenantScope::default())
        .await
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    #[cfg(target_os = "macos")]
    tokio::task::spawn_blocking(api::handlers::agent_apps::recover_providers_on_startup)
        .await
        .context("provider startup recovery task failed")?
        .map_err(anyhow::Error::msg)?;
    let database = tokio::task::spawn_blocking(|| {
        crate::global_database::GlobalDatabase::for_home(&crate::global::paths().home)
    })
    .await
    .context("gateway settings database initialization task failed")?
    .context("gateway settings database unavailable")?;
    let config_state = Arc::new(Mutex::new(config.clone()));

    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    {
        let plugins_dir = agent_plugins::cli::install_dir_from_config(&config);
        let result = tokio::task::spawn_blocking(move || {
            agent_plugins::seed_bundled_plugins(&plugins_dir)
        })
        .await
        .context("built-in plugin provisioning task failed")
        .and_then(|result| result);
        if let Err(error) = result {
            tracing::warn!(%error, "failed to provision built-in plugins");
        }
    }

    let hook_runtime = crate::app::agent::hooks::build_hook_runtime(&config)
        .context("failed to build gateway hook runtime")?;

    let addr: SocketAddr = format!("{host}:{port}").parse()?;
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|source| GatewayBindError { address: addr, source })?;
    let actual_port = listener.local_addr()?.port();
    let display_addr = format!("{host}:{actual_port}");
    let cors = agent_gateway::bootstrap::gateway_cors();

    let provider = gateway_provider(&config);
    let model = config.default_model.clone().unwrap_or_else(|| "anthropic/claude-sonnet-4".into());
    let temperature = config.default_temperature;
    let mem = initialize_gateway_memory(&config).await;
    let runtime: Arc<dyn runtime_types::RuntimeAdapter> =
        Arc::from(agent_runtime::create_runtime(&config.runtime)?);
    let security = Arc::new(SecurityPolicy::from_configs(
        &config.autonomy,
        &config.security,
        &config.workspace_dir,
    ));

    #[cfg(unix)]
    let _computer_control =
        tools::computer_control::NativeControlRuntime::start(config.computer_control.clone())?;

    let tools_registry_exec: Arc<Vec<Box<dyn Tool>>> = Arc::new(tools::all_tools_with_runtime(
        Arc::new(config.clone()),
        &security,
        runtime,
        Arc::clone(&mem),
        &config.browser,
        &config.http_request,
        &config.web_fetch,
        &config.workspace_dir,
        &config.agents,
        config.api_key.as_deref(),
        &config,
        None,
    ));
    let tools_registry: Arc<Vec<ToolSpec>> =
        Arc::new(tools_registry_exec.iter().map(|t| t.spec()).collect());
    let max_iterations =
        config_agent::effective_main_agent_config(&config.agents).max_iterations;
    let multimodal_config = config.multimodal.clone();

    let (event_tx, _event_rx) = tokio::sync::broadcast::channel::<serde_json::Value>(256);
    let channels = super::channel_reload::build_gateway_channels(&config.channels_config);

    let agent_gateway::bootstrap::GatewayAdmission { pairing, rate_limiter, idempotency_store } =
        agent_gateway::bootstrap::gateway_admission(&config);

    let tunnel = crate::app::agent::tunnel::create_tunnel(&config.tunnel)?;
    let mut tunnel_url: Option<String> = None;

    if let Some(ref tun) = tunnel {
        println!("🔗 Starting {} tunnel...", tun.name());
        match tun.start(host, actual_port).await {
            Ok(url) => {
                println!("🌐 Tunnel active: {url}");
                tunnel_url = Some(url);
            }
            Err(e) => {
                println!("⚠️  Tunnel failed to start: {e}");
                println!("   Falling back to local-only mode.");
            }
        }
    }

    agent_gateway::bootstrap::print_gateway_startup(
        &display_addr, tunnel_url.as_deref(), &pairing,
        GatewayRouteSummaryOptions {
            qq_webhook_enabled: channels.qq_webhook_enabled,
        },
    );

    crate::app::agent::health::mark_component_ok("gateway");

    if let Some(hooks) = hook_runtime.runner_snapshot() {
        hooks.fire_gateway_start(host, actual_port).await;
    }

    let broadcast_observer: Arc<dyn crate::app::agent::observability::Observer> =
        Arc::new(sse::BroadcastObserver::new(
            crate::app::agent::observability::create_observer(&config.observability),
            event_tx.clone(),
        ));

    let state = AppState {
        config: config_state,
        provider,
        model,
        temperature,
        mem,
        auto_save: config.memory.auto_save,
        pairing,
        trust_forwarded_headers: config.gateway.trust_forwarded_headers,
        rate_limiter,
        idempotency_store,
        channels: Arc::new(Mutex::new(channels)),
        observer: broadcast_observer,
        tools_registry,
        tools_registry_exec,
        multimodal: multimodal_config,
        max_iterations,
        event_tx,
        session_query_engines: Default::default(),
        hook_runtime: Some(hook_runtime),
    };

    let openai_compat_route = Router::<AppState>::new()
        .route("/chat/completions", post(openai_compat::handle_v1_chat_completions));

    let dashboard_config_route = Router::<AppState>::new()
        .route("/config", get(api::handle_api_config_get).put(api::handle_api_config_put))
        .layer(RequestBodyLimitLayer::new(1_048_576));

    let app = Router::<AppState>::new()
        .merge(external_router().layer(RequestBodyLimitLayer::new(MAX_BODY_SIZE)))
        .merge(client_router(state.clone(), openai_compat_route, dashboard_config_route))
        .with_state(state.clone())
        // Model providers validate client payload and context sizes.
        .layer(DefaultBodyLimit::disable())
        .layer(from_fn(request_timeout_middleware))
        .merge(super::router::management_auth_router()
            .layer(from_fn_with_state(state.clone(), skey_auth_middleware)))
        .layer(cors)
        .layer(axum::Extension(database));

    let local_only = addr.ip().is_loopback() && tunnel.is_none();
    let app = if local_only {
        app.layer(axum::Extension(api::handlers::session::employee_account::LocalEmployeeGateway))
            .layer(axum::Extension(workbench))
    } else {
        app
    };
    #[cfg(not(target_arch = "wasm32"))]
    let app = if local_only {
        app.layer(axum::Extension(api::handlers::media::LocalMediaCatalog))
            .layer(axum::Extension(gateway_provider::LocalProviderCatalog))
            .layer(from_fn(crate::provider::connections::chatgpt::local_gateway))
    } else {
        app
    };

    #[cfg(any(unix, windows))]
    let app = if local_only {
        match api::handlers::media::LocalMediaAccess::issue(listener.local_addr()?) {
            Ok(access) => app.layer(axum::Extension(access)),
            Err(_) => {
                tracing::warn!("local media credential storage unavailable");
                app
            }
        }
    } else {
        app
    };

    // The loopback test fixture is captured before axum starts polling request tasks.
    #[cfg(all(not(target_arch = "wasm32"), any(test, feature = "model-connection-test-support")))]
    let app = app.layer(axum::Extension(crate::provider::connections::chatgpt::local()));

    #[cfg(all(unix, any(test, feature = "model-connection-test-support")))]
    let app = crate::provider::connections::end_to_end_tests::with_copilot_gateway_fixture(app);

    #[cfg(target_os = "macos")]
    let app = {
        use super::agent_apps_diagnostic_jobs::DiagnosticJobs;
        let state_dir = crate::global::paths().state.clone();
        match tokio::task::spawn_blocking(move || {
            DiagnosticJobs::open_on_execution_host(&state_dir)
        })
        .await
        {
            Ok(Some(jobs)) => app.layer(axum::Extension(jobs)),
            _ => app,
        }
    };

    #[cfg(target_os = "macos")]
    let refresh_service = api::handlers::agent_apps::init_usage_refresh().await;
    #[cfg(target_os = "macos")]
    let app = if let Some(refresh) = &refresh_service {
        app.layer(axum::Extension(Arc::clone(refresh)))
    } else {
        app
    };

    let usage_refresh = async {
        #[cfg(target_os = "macos")]
        if let (Some(refresh), Some(policy)) =
            (refresh_service, std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE"))
        {
            api::handlers::agent_apps::run_usage_refresh(refresh, policy.into()).await;
        }
        std::future::pending::<()>().await;
    };
    #[cfg(not(target_arch = "wasm32"))]
    crate::worktree::initialize_host();
    #[cfg(not(target_arch = "wasm32"))]
    let _worktree_cleanup = crate::worktree::cleanup_host::HostCleanup::start()
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let usage_scans = gateway_external_sessions::usage_scan::run();
    tokio::select! {
        () = usage_scans => {}
        () = api::handlers::agent_scheduler::run_automatic_dispatch() => {}
        result = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()) => result?,
        result = super::channel_reload::watch_gateway_channels(state, config) => result?,
        () = usage_refresh => {}
    }

    Ok(())
}

pub use agent_gateway::route_catalog::{GatewayRouteEntry, documented_gateway_routes};
use agent_gateway::route_catalog::GatewayRouteSummaryOptions;

pub(super) fn external_router() -> Router<AppState> {
    Router::<AppState>::new()
        // 健康探针不属于受管客户端 API，不能要求租户 header。
        .route("/v1/health", get(health::handle_health))
        // 第三方 webhook 协议无法控制请求头，因此保持在租户 middleware 之外。
        .route("/v1/webhook", post(webhook::handle_webhook))
        .route("/v1/qq", post(handlers::handle_qq_webhook))
}

pub(super) fn client_router(
    state: AppState,
    openai_compat_route: Router<AppState>,
    dashboard_config_route: Router<AppState>,
) -> Router<AppState> {
    let handler_router = stateful_handler_router();
    let handler_router = handler_router
        // 认证（外层）-> 租户解析 -> 受保护的业务 handler。
        .layer(from_fn(middleware::tenant_scope_middleware))
        .layer(from_fn_with_state(state.clone(), skey_auth_middleware));

    let standalone_client_router = Router::<AppState>::new()
        .route("/v1/metrics", get(health::handle_metrics))
        .route("/v1/agent", post(agent::handle_agent))
        .route("/v1/models", get(openai_compat::handle_v1_models))
        .nest("/v1", openai_compat_route)
        .route("/v1/ws/chat", get(ws::handle_ws_chat).layer(from_fn(super::user_scope::session_user)))
        .route("/v1/events", get(sse::handle_sse_events))
        .route("/v1/status", get(api::handle_api_status))
        .route("/v1/tools", get(api::handle_api_tools))
        .route("/v1/mcp/inspect", get(api::handle_api_mcp_inspect))
        .route("/v1/mcp/apps/call", post(api::handle_api_mcp_app_call))
        .route("/v1/cron/history", get(api::handle_api_cron_history))
        .route("/v1/cron", get(api::handle_api_cron_list))
        .route("/v1/cron", post(api::handle_api_cron_add))
        .route("/v1/cron/preview", post(api::handle_api_cron_preview))
        .route(
            "/v1/cron/wecom-binding",
            get(api::handle_api_cron_wecom_binding)
                .post(api::handle_api_cron_wecom_binding)
                .delete(api::handle_api_cron_wecom_binding),
        )
        .route("/api/cron/preview", post(api::handle_api_cron_preview))
        .route("/v1/cron/{id}/run", post(api::handle_api_cron_run))
        .route("/v1/cron/{id}/runs", get(api::handle_api_cron_runs))
        .route("/v1/cron/runs/{id}", get(api::handle_api_cron_runs))
        .route(
            "/v1/cron/{id}",
            delete(api::handle_api_cron_delete)
                .patch(api::handle_api_cron_update)
                .post(api::handle_api_cron_update)
                .put(api::handle_api_cron_update),
        )
        .route("/v1/integrations", get(api::handle_api_integrations))
        .route("/v1/integrations/settings", get(api::handle_api_integrations_settings))
        .route(
            "/v1/integrations/{id}/credentials",
            put(api::handle_api_integration_credentials_put),
        )
        .route("/v1/doctor", get(api::handle_api_doctor).post(api::handle_api_doctor))
        .route("/v1/memory", get(api::handle_api_memory_list))
        .route("/v1/memory", post(api::handle_api_memory_store))
        .route("/v1/memory/{key}", delete(api::handle_api_memory_delete))
        .route("/v1/api-health", get(api::handle_api_health))
        .nest("/v1/dashboard", dashboard_config_route)
        // 未使用 skey 的客户端入口也必须解析租户。
        .layer(from_fn(middleware::tenant_scope_middleware));

    standalone_client_router
        .nest("/api", api::voice_router().merge(api::media_router()))
        .nest("/v1", handler_router)
}

pub(super) fn stateful_handler_router() -> Router<AppState> {
    let router = Router::<AppState>::new();
    #[cfg(target_os = "macos")]
    let router = router.merge(api::handlers::agent_apps_diagnostics::router().with_state(()));
    let router = router
        .merge(api::handlers::agent_apps::router().with_state(()))
        .merge(api::handlers::usage::router().with_state(()));
    #[cfg(unix)]
    let router = router.merge(api::handlers::computer_control::router().with_state(()));
    router
        .merge(api::handlers::app_providers::router().with_state(()))
        .merge(api::handlers::model_catalog::router().with_state(()))
        .merge(api::handlers::auth::router())
        .merge(api::handlers::channel_qr::router())
        .merge(api::handlers::file::router())
        .merge(api::handlers::git::router())
        .merge(api::handlers::global::stateful_router())
        .merge(api::handlers::instance::router())
        .merge(api::handlers::knowledge::router())
        .merge(api::handlers::misc::router())
        .merge(api::handlers::permission::router())
        .merge(api::handlers::project::router::<AppState>())
        .merge(api::handlers::cli_workbench::router())
        .merge(api::handlers::provider::router())
        .merge(api::handlers::pty::router())
        .merge(api::handlers::question::router())
        .merge(api::handlers::task_pool::router())
        .merge(api::handlers::agent_scheduler::router())
        .merge(api::handlers::task_lifecycle::router())
        .merge(api::handlers::task_plan_run::router())
        .merge(api::handlers::workflow::router())
        .merge(api::handlers::session::router())
        .merge(api::handlers::dynamic_tools::router())
        .merge(api::handlers::config::stateful_router())
        .merge(api::handlers::shiju_account::router())
        .merge(api::handlers::shiju_apps::router())
        .merge(api::handlers::shiju_skills::router())
        .merge(api::handlers::skill_market::router())
        .merge(api::handlers::desktop_skills::router())
        .merge(api::handlers::plugins::router())
        .merge(api::handlers::plugins::stateful_router())
        .merge(api::handlers::hooks::router())
        .merge(api::handlers::desktop::router())
}

#[cfg(test)]
#[path = "../../../libs/agent-gateway/src/bootstrap_tests.rs"]
mod bootstrap_tests;

#[cfg(test)]
pub(crate) use bootstrap_tests::dynamic_tools_acceptance_router;
