//! Authenticated desktop management of the gateway's single local control host.
use axum::{Extension, Json, Router, extract::DefaultBodyLimit, http::{HeaderMap, StatusCode}, middleware, response::{Response}, routing::{get, post}};
use std::path::Path;
use {
    vw_api_computer_control::*,
    vw_api_transport::id::TenantScope,
};
use config_computer_control::GrantDecision;
use computer_control::policy::{ControlFeature, GrantScope};
use tool_computer::{NativeControlRuntime, PolicyEditError};

type Failure = StatusCode;
fn user() -> String {
    // SAFETY: geteuid has no preconditions.
    format!("uid:{}", unsafe { libc::geteuid() })
}
pub fn router() -> Router {
    Router::new()
        .route("/computer-control/status", get(status))
        .route("/computer-control/native-permission", post(request_native_permission))
        .route("/computer-control/native-service", get(native_service))
        .route("/computer-control/settings", axum::routing::put(save))
        .route("/computer-control/approvals", get(approvals).delete(revoke))
        .route("/computer-control/stop", post(stop))
        .layer(DefaultBodyLimit::max(128 * 1024))
        .layer(middleware::map_response(async |mut response: Response| {
            response.headers_mut().insert("cache-control", axum::http::HeaderValue::from_static("no-store"));
            response
        }))
}
async fn runtime(headers: &HeaderMap) -> Result<std::sync::Arc<NativeControlRuntime>, Failure> {
    let config = agent_config::runtime::get_global_for_tenant(&TenantScope::default()).await.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let guard = gateway_pairing::pairing::PairingGuard::from_skeys(config.gateway.auth_enabled, &config.gateway.skeys);
    authorized_runtime(&guard, headers)
}
// Host authority uses the same local configuration as gateway bootstrap, regardless
// of the account tenant carried by a desktop request.
fn authorized_runtime(guard: &gateway_pairing::pairing::PairingGuard, headers: &HeaderMap) -> Result<std::sync::Arc<NativeControlRuntime>, Failure> {
    authorize(guard, headers)?;
    NativeControlRuntime::shared().ok_or(StatusCode::SERVICE_UNAVAILABLE)
}
// Match the gateway REST policy: credentials are required only when enabled.
fn authorize(guard: &gateway_pairing::pairing::PairingGuard, headers: &HeaderMap) -> Result<(), Failure> {
    if !guard.auth_enabled() { return Ok(()); }
    if headers.get_all("authorization").iter().count() != 1 { return Err(StatusCode::UNAUTHORIZED); }
    let token = gateway_types::auth::extract_auth_skey(headers).ok_or(StatusCode::UNAUTHORIZED)?;
    if !guard.is_authenticated(token) { return Err(StatusCode::UNAUTHORIZED); }
    Ok(())
}
fn feature(enabled: bool, readiness: ControlReadiness, authorization: SystemAuthorization, backend: ControlBackend, capabilities: Vec<ControlCapability>) -> ControlFeatureStatus {
    ControlFeatureStatus { enabled, readiness: if enabled { readiness } else { ControlReadiness::Disabled }, system_authorization: authorization, connection: ControlConnection::Disconnected, backend, capabilities }
}
async fn status(Extension(_t): Extension<TenantScope>, h: HeaderMap) -> Result<Json<ComputerControlStatus>, Failure> {
    let runtime = runtime(&h).await?;
    let (native, locked_probe) = probe_native_service().await;
    let policy = runtime.control_policy().read();
    let config = policy.config().users.get(&user()).cloned().unwrap_or_default();
    Ok(Json(ComputerControlStatus {
        permission_version: policy.version(),
        native_apps: native_apps_status(config.native_apps, &native),
        locked_use: locked_use_status(config.locked_use, &native, locked_probe),
    }))
}

fn native_apps_status(enabled: bool, native: &NativeServiceReport) -> ControlFeatureStatus {
    if let Some(permissions) = &native.permissions {
        let (readiness, authorization) = if permissions.accessibility && permissions.screen_recording {
            (ControlReadiness::Ready, SystemAuthorization::Granted)
        } else {
            (ControlReadiness::Unauthorized, SystemAuthorization::Denied)
        };
        return ControlFeatureStatus {
            connection: ControlConnection::Connected,
            ..feature(
                enabled,
                readiness,
                authorization,
                ControlBackend::Available,
                vec![
                    ControlCapability::Observe,
                    ControlCapability::Screenshot,
                    ControlCapability::Input,
                ],
            )
        };
    }

    let (readiness, backend) = match native.state {
        NativeServiceState::NotInstalled => {
            (ControlReadiness::NotInstalled, ControlBackend::NotInstalled)
        }
        NativeServiceState::Unsupported => {
            (ControlReadiness::Unsupported, ControlBackend::Unsupported)
        }
        NativeServiceState::Disconnected | NativeServiceState::Available => {
            (ControlReadiness::Disconnected, ControlBackend::Available)
        }
    };
    feature(
        enabled,
        readiness,
        SystemAuthorization::NotChecked,
        backend,
        vec![],
    )
}

fn locked_use_status(
    enabled: bool,
    native: &NativeServiceReport,
    probe: LockedUseProbe,
) -> LockedUseStatus {
    let status = match (probe, &native.permissions) {
        (LockedUseProbe::Supported, Some(permissions)) => {
            let (readiness, authorization) = if permissions.accessibility {
                (ControlReadiness::Ready, SystemAuthorization::Granted)
            } else {
                (ControlReadiness::Unauthorized, SystemAuthorization::Denied)
            };
            let mut status = feature(
                enabled, readiness, authorization, ControlBackend::Available,
                vec![ControlCapability::LockedExecution],
            );
            status.connection = ControlConnection::Connected;
            status
        }
        (LockedUseProbe::Unsupported, _) => feature(enabled, ControlReadiness::Unsupported, SystemAuthorization::NotChecked, ControlBackend::Unsupported, vec![]),
        _ if native.state == NativeServiceState::NotInstalled => feature(enabled, ControlReadiness::NotInstalled, SystemAuthorization::NotChecked, ControlBackend::NotInstalled, vec![]),
        _ => feature(enabled, ControlReadiness::Disconnected, SystemAuthorization::NotChecked, ControlBackend::Available, vec![]),
    };
    LockedUseStatus { status, probe }
}
async fn approvals(Extension(_t): Extension<TenantScope>, h: HeaderMap) -> Result<Json<ControlApprovals>, Failure> {
    let runtime = runtime(&h).await?;
    let policy = runtime.control_policy().read();
    let mut approvals = Vec::new();
    if let Some(c) = policy.config().users.get(&user()) {
        approvals.extend(c.applications.iter().filter(|(_, d)| **d == GrantDecision::Allow)
            .map(|(id, _)| ControlGrantScope::Application(id.clone())));
    }
    Ok(Json(ControlApprovals { permission_version: policy.version(), approvals }))
}
fn setting(f: ControlSetting) -> ControlFeature {
    match f { ControlSetting::NativeApps => ControlFeature::NativeApps, ControlSetting::LockedUse => ControlFeature::LockedUse }
}
fn scope(s: ControlGrantScope) -> GrantScope {
    match s { ControlGrantScope::Application(id) => GrantScope::Application(id) }
}
fn policy_edit_failure(error: PolicyEditError) -> Failure {
    match error {
        PolicyEditError::Stale => StatusCode::CONFLICT,
        PolicyEditError::Invalid => StatusCode::BAD_REQUEST,
        PolicyEditError::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
    }
}
async fn save(Extension(_t): Extension<TenantScope>, h: HeaderMap, Json(q): Json<ControlSettingsUpdate>) -> Result<Json<ControlVersionResponse>, Failure> {
    let runtime = runtime(&h).await?;
    let locked_probe = if q.feature == ControlSetting::LockedUse && q.enabled {
        Some(probe_native_service().await.1)
    } else {
        None
    };
    if runtime.control_policy().read().version() != q.permission_version { return Err(StatusCode::CONFLICT); }
    match locked_probe {
        Some(LockedUseProbe::Unsupported) => return Err(StatusCode::UNPROCESSABLE_ENTITY),
        Some(LockedUseProbe::NotProbed) => return Err(StatusCode::SERVICE_UNAVAILABLE),
        Some(LockedUseProbe::Supported) | None => {}
    }
    let permission_version = runtime.update_policy(q.permission_version, |next| {
        next.set_enabled(&user(), setting(q.feature), q.enabled)
    }).await.map_err(policy_edit_failure)?;
    runtime.stop_all().await;
    Ok(Json(ControlVersionResponse { permission_version }))
}
async fn revoke(Extension(_t): Extension<TenantScope>, h: HeaderMap, Json(q): Json<ControlGrantRevocation>) -> Result<Json<ControlVersionResponse>, Failure> {
    let runtime = runtime(&h).await?;
    // Denial also overrides the broad native-app switch; the allow list drops this entry.
    let permission_version = runtime.update_policy(q.permission_version, |next| {
        next.set_grant(&user(), scope(q.scope), Some(GrantDecision::Deny))
    }).await.map_err(policy_edit_failure)?;
    runtime.stop_all().await;
    Ok(Json(ControlVersionResponse { permission_version }))
}
async fn stop(Extension(_t): Extension<TenantScope>, h: HeaderMap) -> Result<StatusCode, Failure> {
    let runtime = runtime(&h).await?;
    runtime.stop_all().await;
    Ok(StatusCode::NO_CONTENT)
}
#[cfg(test)]
#[path = "computer_control_tests.rs"]
mod tests;

async fn request_native_permission(Extension(_t): Extension<TenantScope>, h: HeaderMap, Json(q): Json<NativePermissionRequest>) -> Result<Json<NativePermissionReport>, Failure> {
    let _runtime = runtime(&h).await?;
    let mode = if q.screen_recording { "--request-screen-recording" } else { "--request-accessibility" };
    let executable = computer_control::service::executable().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(Json(service_permissions(&executable, mode).await?))
}

async fn native_service(Extension(_t): Extension<TenantScope>, h: HeaderMap) -> Result<Json<NativeServiceReport>, Failure> {
    let _runtime = runtime(&h).await?;
    Ok(Json(probe_native_service().await.0))
}

async fn probe_native_service() -> (NativeServiceReport, LockedUseProbe) {
    use NativeServiceState::*;
    let (state, permissions, probe) = if !cfg!(target_os = "macos") {
        (Unsupported, None, LockedUseProbe::Unsupported)
    } else {
        match computer_control::service::executable() {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                (NotInstalled, None, LockedUseProbe::NotProbed)
            }
            Err(_) => (Disconnected, None, LockedUseProbe::NotProbed),
            Ok(executable) => match service_permissions(&executable, "--locked-use-probe").await {
                Ok(permissions) => (Available, Some(permissions), LockedUseProbe::Supported),
                // An older helper closes the channel for an unrecognized mode.
                Err(StatusCode::BAD_GATEWAY) => match service_permissions(&executable, "--permissions").await {
                    Ok(permissions) => (Available, Some(permissions), LockedUseProbe::Unsupported),
                    Err(_) => (Disconnected, None, LockedUseProbe::NotProbed),
                },
                Err(_) => (Disconnected, None, LockedUseProbe::NotProbed),
            },
        }
    };
    (NativeServiceReport { state, permissions }, probe)
}

fn validate_service_identity(expected: &std::path::Path, report: &NativePermissionReport) -> Result<(), Failure> {
    let actual = std::fs::canonicalize(&report.executable).map_err(|_| StatusCode::BAD_GATEWAY)?;
    let expected = std::fs::canonicalize(expected).map_err(|_| StatusCode::BAD_GATEWAY)?;
    if actual != expected { return Err(StatusCode::BAD_GATEWAY); }
    Ok(())
}

async fn service_permissions(executable: &Path, mode: &'static str) -> Result<NativePermissionReport, Failure> {
    #[cfg(not(target_os = "macos"))]
    { let _ = (executable, mode); Err(StatusCode::SERVICE_UNAVAILABLE) }
    #[cfg(target_os = "macos")]
    tokio::time::timeout(std::time::Duration::from_secs(30), async move {
        use computer_control::host::{read_frame, write_frame};
        let mut channel = computer_control::service::macos::launch(executable, mode).await.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        write_frame(&mut channel, &()).await.map_err(|_| StatusCode::BAD_GATEWAY)?;
        let report = read_frame(&mut channel).await.map_err(|_| StatusCode::BAD_GATEWAY)?;
        validate_service_identity(executable, &report)?;
        Ok(report)
    }).await.map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
}
