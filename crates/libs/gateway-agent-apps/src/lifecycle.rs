#[cfg(any(unix, windows))]
use super::access;
use axum::{
    Extension, Router,
    extract::{DefaultBodyLimit, Path, Query},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
#[cfg(any(unix, windows))]
use axum::{
    Json,
    routing::{post, put},
};
use serde::Deserialize;
#[cfg(any(unix, windows))]
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Instant,
};
use std::{path::PathBuf, time::Duration};
use vw_agent_apps::apps::lifecycle::operations::{Operation, Phase};
#[cfg(any(unix, windows))]
use vw_agent_apps::apps::{
    discovery::native_cli::LocalReadEnvironment,
    lifecycle::{local, native_cli::executable},
    versions::latest::UnknownReason,
};
#[cfg(any(unix, windows))]
use vw_api_app_identity::AppId;
#[cfg(any(unix, windows))]
use vw_api_app_operations::{
    AppActionExecutionResult, AppActionPreview, AppActionPreviewId, AppActionPreviewRequest,
    AppActionSubmitRequest, AppLifecycleAction, NativeCliRegistrationRequest, NativeCliStatus,
    OpenCodeCliStatus,
};
use vw_api_app_operations::{AppOperationPhase, AppOperationStatus};
#[cfg(any(unix, windows))]
use vw_api_task::TaskStatus;
use vw_api_transport::id::{TaskId, TenantScope};

#[derive(Clone)]
struct State {
    policy: Option<PathBuf>,
    #[cfg(any(unix, windows))]
    store: Arc<Mutex<Store>>,
}
#[cfg(any(unix, windows))]
#[derive(Default)]
struct Store {
    previews: HashMap<String, Preview>,
    operations: HashMap<String, Running>,
}
#[cfg(any(unix, windows))]
struct Preview {
    tenant: TenantScope,
    host: String,
    created: Instant,
    plan: local::Plan,
    write: local::WriteEnvironment,
}
#[cfg(any(unix, windows))]
struct Running {
    tenant: TenantScope,
    host: String,
    action: AppLifecycleAction,
    operation: Operation,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Target {
    target_host_id: String,
}
pub fn status(id: String, op: &Operation) -> AppOperationStatus {
    let p = op.snapshot();
    AppOperationStatus {
        operation_id: TaskId::from(id),
        status: p.status,
        phase: match p.phase {
            Phase::Queued => AppOperationPhase::Queued,
            Phase::Preflight => AppOperationPhase::Preflight,
            Phase::Executing => AppOperationPhase::Executing,
            Phase::Postflight => AppOperationPhase::Postflight,
            Phase::Terminal => AppOperationPhase::Terminal,
        },
    }
}
pub fn router() -> Router {
    router_with_policy(std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(PathBuf::from))
}
pub fn router_with_policy(policy: Option<PathBuf>) -> Router {
    let router = Router::new();
    #[cfg(any(unix, windows))]
    let router = router
        .route("/agent-apps/native-cli/{app_id}", get(native_cli))
        .route("/agent-apps/native-cli/{app_id}/registration", put(register_native_cli))
        .route("/agent-apps/native-cli/{app_id}/releases", get(native_cli_releases))
        .route("/agent-apps/opencode-cli", get(open_code_cli))
        .route("/agent-apps/opencode-cli/releases", get(open_code_cli_releases))
        .route("/agent-apps/actions/preview", post(preview))
        .route("/agent-apps/actions", post(submit));
    router
        .route("/agent-apps/operations/{id}", get(read).delete(cancel))
        .route("/agent-apps/operations/{id}/events", get(events))
        .layer(DefaultBodyLimit::max(8192))
        .layer(Extension(State {
            policy,
            #[cfg(any(unix, windows))]
            store: Arc::new(Mutex::new(Store::default())),
        }))
}

#[cfg(any(unix, windows))]
fn parse_native_cli_app(id: String) -> Result<AppId, StatusCode> {
    let app =
        serde_json::from_value(serde_json::Value::String(id)).map_err(|_| StatusCode::NOT_FOUND)?;
    executable(app).map(|_| app).ok_or(StatusCode::NOT_FOUND)
}

#[cfg(any(unix, windows))]
async fn native_cli(
    Extension(state): Extension<State>,
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
    Query(target): Query<Target>,
    Path(id): Path<String>,
) -> Result<Json<NativeCliStatus>, StatusCode> {
    read_native_cli_status(state, tenant, headers, target, id).await.map(Json)
}

#[cfg(any(unix, windows))]
async fn open_code_cli(
    Extension(state): Extension<State>,
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
    Query(target): Query<Target>,
) -> Result<Json<OpenCodeCliStatus>, StatusCode> {
    let status = read_native_cli_status(state, tenant, headers, target, "opencode".into()).await?;
    Ok(Json(OpenCodeCliStatus {
        installations: status.installations,
        managed_installation: status.managed_installation,
        can_install: status.can_install,
    }))
}

#[cfg(any(unix, windows))]
fn finalize_native_cli_status(
    mut status: NativeCliStatus,
    policy: Option<&std::path::Path>,
    tenant: &TenantScope,
    host_id: &str,
    app: AppId,
    may_install: bool,
    may_update: bool,
) -> NativeCliStatus {
    #[cfg(target_os = "macos")]
    if host_id == local_app_auth::HOST_ID
        && app.is_workbench_catalog_cli()
        && !status.installations.is_empty()
    {
        status.workbench_installation =
            super::launch::workbench_selection_from_status(policy, tenant, app, &status);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (policy, tenant, host_id, app);
    status.can_install &= may_install;
    status.can_update &= may_update;
    status
}

#[cfg(any(unix, windows))]
async fn read_native_cli_status(
    state: State,
    tenant: TenantScope,
    headers: HeaderMap,
    target: Target,
    id: String,
) -> Result<NativeCliStatus, StatusCode> {
    tokio::task::spawn_blocking(move || {
        let access = access::authorize_lifecycle(
            state.policy.as_deref(),
            &headers,
            &tenant,
            &target.target_host_id,
        )?;
        let app = parse_native_cli_app(id)?;
        let may_install = access.allows(AppLifecycleAction::Install);
        let may_update = access.allows(AppLifecycleAction::Update);
        let (env, write) = exec_environment(&access, state.policy.as_deref(), app);
        let status = local::native_cli_status(app, &env, &write)
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        Ok(finalize_native_cli_status(
            status,
            state.policy.as_deref(),
            &tenant,
            &env.host_id,
            app,
            may_install,
            may_update,
        ))
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
}

#[cfg(any(unix, windows))]
async fn register_native_cli(
    Extension(state): Extension<State>,
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
    Query(target): Query<Target>,
    Path(id): Path<String>,
    Json(request): Json<NativeCliRegistrationRequest>,
) -> Result<Json<NativeCliStatus>, StatusCode> {
    tokio::task::spawn_blocking(move || {
        let access = access::authorize_lifecycle(
            state.policy.as_deref(),
            &headers,
            &tenant,
            &target.target_host_id,
        )?;
        let may_install = access.allows(AppLifecycleAction::Install);
        let may_update = access.allows(AppLifecycleAction::Update);
        if !may_install && !may_update {
            return Err(StatusCode::FORBIDDEN);
        }
        let app = parse_native_cli_app(id)?;
        let (env, write) = exec_environment(&access, state.policy.as_deref(), app);
        let status = local::register_native_cli(app, &env, &write, request.path.as_deref())
            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
        Ok(Json(finalize_native_cli_status(
            status,
            state.policy.as_deref(),
            &tenant,
            &env.host_id,
            app,
            may_install,
            may_update,
        )))
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
}

#[cfg(any(unix, windows))]
async fn native_cli_releases(
    Extension(state): Extension<State>,
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
    Query(target): Query<Target>,
    Path(id): Path<String>,
    #[cfg(test)] proxy: Option<Extension<reqwest::Proxy>>,
) -> Result<Json<Vec<String>>, StatusCode> {
    read_native_cli_releases(
        state,
        tenant,
        headers,
        target,
        id,
        #[cfg(test)]
        proxy,
    )
    .await
}

#[cfg(any(unix, windows))]
async fn open_code_cli_releases(
    Extension(state): Extension<State>,
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
    Query(target): Query<Target>,
    #[cfg(test)] proxy: Option<Extension<reqwest::Proxy>>,
) -> Result<Json<Vec<String>>, StatusCode> {
    read_native_cli_releases(
        state,
        tenant,
        headers,
        target,
        "opencode".into(),
        #[cfg(test)]
        proxy,
    )
    .await
}

#[cfg(any(unix, windows))]
async fn read_native_cli_releases(
    state: State,
    tenant: TenantScope,
    headers: HeaderMap,
    target: Target,
    id: String,
    #[cfg(test)] proxy: Option<Extension<reqwest::Proxy>>,
) -> Result<Json<Vec<String>>, StatusCode> {
    let app = tokio::task::spawn_blocking(move || {
        access::authorize_lifecycle(
            state.policy.as_deref(),
            &headers,
            &tenant,
            &target.target_host_id,
        )?;
        parse_native_cli_app(id)
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)??;
    let builder = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none());
    #[cfg(test)]
    let builder = match proxy {
        Some(Extension(proxy)) => builder.proxy(proxy),
        None => builder,
    };
    let client = builder.build().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    local::native_cli_releases(&client, app).await.map(Json).map_err(|reason| match reason {
        UnknownReason::Unsupported => StatusCode::UNPROCESSABLE_ENTITY,
        _ => StatusCode::BAD_GATEWAY,
    })
}

#[cfg(any(unix, windows))]
fn action_access(
    policy: Option<&std::path::Path>,
    headers: &HeaderMap,
    tenant: &TenantScope,
    host: &str,
    action: AppLifecycleAction,
) -> Result<access::LifecycleAccess, StatusCode> {
    let access = access::authorize_lifecycle(policy, headers, tenant, host)?;
    if !access.allows(action) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(access)
}

#[cfg(any(unix, windows))]
async fn authorize(
    state: &State,
    headers: HeaderMap,
    tenant: TenantScope,
    host: String,
    action: AppLifecycleAction,
) -> Result<access::Host, StatusCode> {
    let policy = state.policy.clone();
    tokio::task::spawn_blocking(move || {
        action_access(policy.as_deref(), &headers, &tenant, &host, action).map(|access| access.host)
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
}

#[cfg(any(unix, windows))]
fn exec_environment(
    access: &access::LifecycleAccess,
    policy: Option<&std::path::Path>,
    app: AppId,
) -> (LocalReadEnvironment, local::WriteEnvironment) {
    let may_install = access.allows(AppLifecycleAction::Install);
    let may_update = access.allows(AppLifecycleAction::Update);
    let host = &access.host;
    let write = local::WriteEnvironment::new(
        host.native_cli_shell_paths(),
        host.native_cli_registry_path(policy),
    )
    .with_permissions(may_install, may_update);
    let env = LocalReadEnvironment {
        host_id: host.id.clone(),
        home: host.home.clone(),
        search_paths: host.native_cli_search_paths(app),
        applications: host.applications.clone(),
    };
    (env, write)
}

#[cfg(any(unix, windows))]
async fn write_environment(
    state: &State,
    headers: HeaderMap,
    tenant: TenantScope,
    host: String,
    app: AppId,
    action: AppLifecycleAction,
) -> Result<(LocalReadEnvironment, local::WriteEnvironment), StatusCode> {
    let policy = state.policy.clone();
    tokio::task::spawn_blocking(move || {
        let access = action_access(policy.as_deref(), &headers, &tenant, &host, action)?;
        Ok(exec_environment(&access, policy.as_deref(), app))
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
}
#[cfg(any(unix, windows))]
async fn preview(
    Extension(state): Extension<State>,
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
    Query(target): Query<Target>,
    Json(request): Json<AppActionPreviewRequest>,
) -> Result<Json<AppActionPreview>, StatusCode> {
    let (env, write) = write_environment(
        &state,
        headers,
        tenant.clone(),
        target.target_host_id.clone(),
        request.app_id,
        request.action,
    )
    .await?;
    let write_copy = write.clone();
    let plan = tokio::task::spawn_blocking(move || local::preview(request, &env, &write_copy))
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    let id = uuid::Uuid::new_v4().to_string();
    let response = AppActionPreview {
        preview_id: AppActionPreviewId(id.clone()),
        request: plan.request.clone(),
        source: plan.source,
        confirmation_required: true,
        summary: "Review the selected application action in the administrator-approved prefix"
            .into(),
        display_command: None,
    };
    let mut store = state.store.lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    store.previews.retain(|_, p| p.created.elapsed() < Duration::from_secs(300));
    if store.previews.len() >= 1024 {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    store.previews.insert(
        id,
        Preview { tenant, host: target.target_host_id, created: Instant::now(), plan, write },
    );
    Ok(Json(response))
}
#[cfg(any(unix, windows))]
async fn submit(
    Extension(state): Extension<State>,
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
    Query(target): Query<Target>,
    Json(request): Json<AppActionSubmitRequest>,
) -> Result<(StatusCode, Json<AppActionExecutionResult>), StatusCode> {
    let (app, action) = {
        let store = state.store.lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let p = store
            .previews
            .get(&request.preview_id.0)
            .filter(|p| p.tenant == tenant && p.host == target.target_host_id)
            .ok_or(StatusCode::NOT_FOUND)?;
        (p.plan.request.app_id, p.plan.request.action)
    };
    let (env, write) = write_environment(
        &state,
        headers.clone(),
        tenant.clone(),
        target.target_host_id.clone(),
        app,
        action,
    )
    .await?;
    if !request.confirmed {
        return Err(StatusCode::CONFLICT);
    }
    let mut store = state.store.lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let p = store
        .previews
        .get(&request.preview_id.0)
        .filter(|p| p.tenant == tenant && p.host == target.target_host_id)
        .ok_or(StatusCode::NOT_FOUND)?;
    if p.created.elapsed() >= Duration::from_secs(300) || p.write != write {
        return Err(StatusCode::CONFLICT);
    }
    if store.operations.len() >= 1024 {
        store.operations.retain(|_, r| r.operation.snapshot().phase != Phase::Terminal);
    }
    if store.operations.len() >= 1024 {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    let p = store.previews.remove(&request.preview_id.0).ok_or(StatusCode::NOT_FOUND)?;
    let operation = Operation::new();
    let policy = state.policy.clone();
    let t = tenant.clone();
    let h = target.target_host_id.clone();
    let app = p.plan.request.app_id;
    if action == AppLifecycleAction::Uninstall {
        #[cfg(windows)]
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
        #[cfg(unix)]
        operation
            .start_action(async move {
                let expected = write.clone();
                local::uninstall(p.plan, env, write, move || {
                    let fresh = action_access(policy.as_deref(), &headers, &t, &h, action)
                        .map_err(|_| "authorization revoked")?;
                    let (_, current) = exec_environment(&fresh, policy.as_deref(), app);
                    if current != expected {
                        return Err("write environment changed".into());
                    }
                    Ok(())
                })
                .await
            })
            .map_err(|_| StatusCode::CONFLICT)?;
    } else {
        operation
            .start(vec![app], move || {
                let fresh = action_access(policy.as_deref(), &headers, &t, &h, action)
                    .map_err(|_| "authorization revoked")?;
                let (_, current) = exec_environment(&fresh, policy.as_deref(), app);
                if current != write {
                    return Err("write environment changed".into());
                }
                local::run(p.plan, env, write)
            })
            .map_err(|_| StatusCode::CONFLICT)?;
    }
    let id = uuid::Uuid::new_v4().to_string();
    store
        .operations
        .insert(id.clone(), Running { tenant, host: target.target_host_id, action, operation });
    Ok((
        StatusCode::ACCEPTED,
        Json(AppActionExecutionResult {
            operation_id: TaskId::from(id),
            status: TaskStatus::Queued,
        }),
    ))
}
#[cfg(any(unix, windows))]
async fn owned(
    state: &State,
    tenant: TenantScope,
    headers: HeaderMap,
    host: String,
    id: &str,
) -> Result<Operation, StatusCode> {
    let (action, operation) = {
        let store = state.store.lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let r = store
            .operations
            .get(id)
            .filter(|r| r.tenant == tenant && r.host == host)
            .ok_or(StatusCode::NOT_FOUND)?;
        (r.action, r.operation.clone())
    };
    authorize(state, headers, tenant, host, action).await?;
    Ok(operation)
}
enum OwnedOperation {
    #[cfg(any(unix, windows))]
    Lifecycle(Operation),
    #[cfg(target_os = "macos")]
    Usage(Arc<super::apps_usage_refresh::RefreshOperation>),
}
impl OwnedOperation {
    fn operation(&self) -> &Operation {
        match *self {
            #[cfg(any(unix, windows))]
            Self::Lifecycle(ref op) => op,
            #[cfg(target_os = "macos")]
            Self::Usage(ref entry) => &entry.operation,
        }
    }
    fn response(&self, id: String) -> Response {
        match *self {
            #[cfg(any(unix, windows))]
            Self::Lifecycle(ref op) => Json(status(id, op)).into_response(),
            #[cfg(target_os = "macos")]
            Self::Usage(ref entry) => entry.response(),
        }
    }
}
#[cfg(target_os = "macos")]
type UsageService = Option<Extension<Arc<super::usage_refresh::UsageRefresh>>>;
#[expect(clippy::result_large_err, reason = "Preserve the complete Axum error response")]
async fn resolve_operation(state: &State, tenant: TenantScope, headers: HeaderMap,
    host: &str, id: &str, #[cfg(target_os = "macos")] usage: UsageService, cancel: bool) -> Result<OwnedOperation, Response> {
    #[cfg(target_os = "macos")]
    if let Some(Extension(service)) = usage
        && let Some(entry) = service.operations.get(id)
    {
        entry.authorize(tenant, host, headers, service, cancel).await
            .map_err(super::usage_read::ReadError::operation_response)?;
        return Ok(OwnedOperation::Usage(entry));
    }
    #[cfg(any(unix, windows))]
    {
        owned(state, tenant, headers, host.to_owned(), id).await
            .map(OwnedOperation::Lifecycle).map_err(IntoResponse::into_response)
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(StatusCode::NOT_FOUND.into_response())
    }
}

#[expect(clippy::result_large_err, reason = "Preserve the complete Axum error response")]
async fn read(
    Extension(state): Extension<State>,
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
    Query(target): Query<Target>,
    Path(id): Path<String>,
    #[cfg(target_os = "macos")] usage: UsageService,
) -> Result<Response, Response> {
    let entry = resolve_operation(
        &state,
        tenant,
        headers,
        &target.target_host_id,
        &id,
        #[cfg(target_os = "macos")]
        usage.clone(),
        false,
    )
    .await?;
    Ok(entry.response(id))
}
#[expect(clippy::result_large_err, reason = "Preserve the complete Axum error response")]
async fn events(
    Extension(state): Extension<State>,
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
    Query(target): Query<Target>,
    Path(id): Path<String>,
    #[cfg(target_os = "macos")] usage: UsageService,
) -> Result<Response, Response> {
    let entry = resolve_operation(
        &state,
        tenant.clone(),
        headers.clone(),
        &target.target_host_id,
        &id,
        #[cfg(target_os = "macos")]
        usage.clone(),
        false,
    )
    .await?;
    let op = entry.operation();
    let mut receiver = op.subscribe();
    if op.snapshot().phase != Phase::Terminal {
        let _ = tokio::time::timeout(Duration::from_secs(25), receiver.changed()).await;
    }
    let entry = resolve_operation(
        &state,
        tenant,
        headers,
        &target.target_host_id,
        &id,
        #[cfg(target_os = "macos")]
        usage.clone(),
        false,
    )
    .await?;
    Ok(entry.response(id))
}
#[expect(clippy::result_large_err, reason = "Preserve the complete Axum error response")]
async fn cancel(
    Extension(state): Extension<State>,
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
    Query(target): Query<Target>,
    Path(id): Path<String>,
    #[cfg(target_os = "macos")] usage: UsageService,
) -> Result<Response, Response> {
    let entry = resolve_operation(
        &state,
        tenant.clone(),
        headers.clone(),
        &target.target_host_id,
        &id,
        #[cfg(target_os = "macos")]
        usage.clone(),
        true,
    )
    .await?;
    entry.operation().cancel_and_wait().await;
    #[cfg(target_os = "macos")]
    let entry = match entry {
        OwnedOperation::Lifecycle(_) => entry,
        OwnedOperation::Usage(_) => {
            resolve_operation(
                &state,
                tenant,
                headers,
                &target.target_host_id,
                &id,
                #[cfg(target_os = "macos")]
                usage.clone(),
                true,
            )
            .await?
        }
    };
    Ok(entry.response(id))
}

#[cfg(test)]
#[path = "native_cli_windows_tests.rs"]
mod windows_tests;
