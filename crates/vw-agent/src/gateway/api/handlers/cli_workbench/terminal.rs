//! Native terminal I/O is available only through the direct local gateway.
use std::net::SocketAddr;

use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{HeaderMap, header, request::Parts},
};
use vw_api_types::cli_workbench::{CliWorkbenchTerminalCapability, SshSessionSurface};

use super::*;

#[derive(Clone, Default)]
pub(crate) struct LocalWorkbenchGateway {
    shutdown: CancellationToken,
    #[cfg(target_os = "macos")]
    recovery: std::sync::Arc<recovery::Supervisor>,
}

impl LocalWorkbenchGateway {
    pub(crate) async fn shutdown(&self) {
        self.shutdown.cancel();
        #[cfg(target_os = "macos")]
        let _gate = self.recovery.gate.lock().await;
        #[cfg(unix)]
        native::shutdown().await;
    }
}

#[derive(Clone)]
pub(super) struct Authority(Option<LocalWorkbenchGateway>);

impl<S: Send + Sync> FromRequestParts<S> for Authority {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|info| info.0);
        let local = parts.extensions.get::<LocalWorkbenchGateway>();
        Ok(Self(local.filter(|_| direct_local(peer, &parts.headers)).cloned()))
    }
}

fn direct_local(peer: Option<SocketAddr>, headers: &HeaderMap) -> bool {
    peer.is_some_and(|peer| peer.ip().is_loopback())
        && !headers.keys().any(|name| {
            name == header::ORIGIN
                || name == header::FORWARDED
                || name.as_str().starts_with("x-forwarded-")
        })
}

impl Authority {
    fn local(&self) -> bool {
        self.0.as_ref().is_some_and(|local| !local.shutdown.is_cancelled())
    }

    #[cfg(target_os = "macos")]
    pub(super) fn recovery(&self) -> Option<std::sync::Arc<recovery::Supervisor>> {
        self.0.as_ref().filter(|_| self.local()).map(|local| local.recovery.clone())
    }

    #[cfg(all(test, target_os = "macos"))]
    pub(super) fn recovery_fixture(recovery: std::sync::Arc<recovery::Supervisor>) -> Self {
        Self(Some(LocalWorkbenchGateway { shutdown: CancellationToken::new(), recovery }))
    }

    pub(super) fn available(&self) -> bool {
        cfg!(target_os = "macos") && self.local()
    }

    pub(super) fn require_local_pty(&self) -> Result<(), WorkbenchError> {
        if cfg!(unix) && self.local() { Ok(()) } else { Err(unavailable()) }
    }

    pub(super) fn require_target(&self, target: &CliWorkbenchTarget) -> Result<(), WorkbenchError> {
        match target {
            CliWorkbenchTarget::Acp { .. } => Ok(()),
            CliWorkbenchTarget::ManagedCodex { .. } if !cfg!(all(target_os = "macos", target_arch = "aarch64")) => {
                Err(unavailable())
            }
            CliWorkbenchTarget::Ssh { .. } => self.require_local_pty(),
            _ => self.require(),
        }
    }

    pub(super) fn require(&self) -> Result<(), WorkbenchError> {
        if self.available() { Ok(()) } else { Err(unavailable()) }
    }
}

pub(super) fn routes<S: Clone + Send + Sync + 'static>() -> Router<S> {
    let router = Router::new().route("/cli-workbench/terminal-capability", get(capability));
    #[cfg(unix)]
    let router = router.merge(ssh::routes()).route(
        &format!("{SESSIONS}/{{session}}/terminal"),
        get(native::output).post(native::input).layer(axum::extract::DefaultBodyLimit::max(
            4 * vw_api_types::cli_workbench::CLI_WORKBENCH_MAX_TERMINAL_INPUT + 512,
        )),
    );
    router
}

pub(super) fn require_recovery_target(
    authority: &Authority,
    target: &CliWorkbenchTarget,
) -> Result<(), WorkbenchError> {
    match target {
        CliWorkbenchTarget::NativeCli { app_id } if app_id == "codex" => authority.require(),
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        CliWorkbenchTarget::ManagedCodex { .. } => authority.require_target(target),
        _ => Err(unavailable()),
    }
}

#[cfg(target_os = "macos")]
pub(super) use recovery::routes as recovery_routes;

#[cfg(not(target_os = "macos"))]
pub(super) fn recovery_routes<S: Clone + Send + Sync + 'static>() -> Router<S> {
    use vw_api_types::cli_workbench::CliWorkbenchRecovery;

    Router::new().route(
        "/cli-workbench/recovery",
        get(|| async {
            Json(CliWorkbenchRecovery { supported_targets: Vec::new(), sessions: Vec::new() })
        }).post(|| async { unavailable() }),
    )
}

#[derive(Deserialize)]
struct CapabilityQuery {
    #[serde(default)]
    include_apps: bool,
}

async fn capability(
    authority: Authority,
    Extension(tenant): Extension<TenantScope>,
    Query(query): Query<CapabilityQuery>,
) -> Result<Json<CliWorkbenchTerminalCapability>, WorkbenchError> {
    let available = authority.available();
    #[cfg(target_os = "macos")]
    let native_apps = if available && query.include_apps {
        tokio::task::spawn_blocking(move || gateway_agent_apps::launch::workbench_native_apps(&tenant))
            .await
            .map_err(|_| unavailable())?
    } else {
        Vec::new()
    };
    #[cfg(not(target_os = "macos"))]
    let native_apps = {
        let _ = (tenant, query.include_apps);
        Vec::new()
    };
    Ok(Json(CliWorkbenchTerminalCapability { available, native_apps }))
}

#[cfg(unix)]
mod native;
#[cfg(unix)]
pub(super) use native::{Pty, start, stop};
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(super) use native::managed_recovery_targets;
#[cfg(target_os = "macos")]
pub(super) use native::{CodexConfirmation, process_identity, start_codex_recovery, stop_recovery_pty};

#[cfg(all(test, target_os = "macos"))]
pub(super) use native::recovery_fixture_pty;

#[cfg(not(unix))]
pub(super) async fn start(
    _: ProjectScope,
    _: String,
    _: String,
    _: CliWorkbenchTarget,
    _: Option<SshSessionSurface>,
    _: Option<String>,
    _: Authority,
) -> Result<(StatusCode, Json<CliWorkbenchSession>), WorkbenchError> {
    Err(unavailable())
}
