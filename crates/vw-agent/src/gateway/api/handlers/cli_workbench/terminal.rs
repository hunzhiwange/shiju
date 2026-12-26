use std::net::SocketAddr;

use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{HeaderMap, header, request::Parts},
};
use vw_api_types::cli_workbench::{CliWorkbenchTerminalCapability, SshSessionSurface};

use super::*;

#[derive(Clone)]
pub(crate) struct LocalWorkbenchGateway {
    gateway_id: uuid::Uuid,
    shutdown: CancellationToken,
    #[cfg(unix)]
    pty_host: Option<vw_agent_apps::apps::launch::workbench_pty::pty_host::PtyHostClient>,
    #[cfg(target_os = "macos")]
    recovery: std::sync::Arc<recovery::Supervisor>,
}

impl Default for LocalWorkbenchGateway {
    fn default() -> Self {
        Self {
            gateway_id: uuid::Uuid::new_v4(),
            shutdown: CancellationToken::new(),
            #[cfg(unix)]
            pty_host: None,
            #[cfg(target_os = "macos")]
            recovery: Default::default(),
        }
    }
}

impl LocalWorkbenchGateway {
    pub(crate) async fn from_local_state() -> Self {
        let gateway = Self {
            gateway_id: uuid::Uuid::new_v4(),
            shutdown: CancellationToken::new(),
            #[cfg(unix)]
            pty_host: local_pty_host_client(),
            #[cfg(target_os = "macos")]
            recovery: Default::default(),
        };
        #[cfg(unix)]
        native::adopt_hosted_sessions(&gateway).await;
        gateway
    }

    #[cfg(all(test, unix))]
    pub(super) async fn with_pty_host_for_test(
        pty_host: vw_agent_apps::apps::launch::workbench_pty::pty_host::PtyHostClient,
        #[cfg(target_os = "macos")] recovery: std::sync::Arc<recovery::Supervisor>,
    ) -> Self {
        let gateway = Self {
            gateway_id: uuid::Uuid::new_v4(),
            shutdown: CancellationToken::new(),
            pty_host: Some(pty_host),
            #[cfg(target_os = "macos")]
            recovery,
        };
        native::adopt_hosted_sessions(&gateway).await;
        gateway
    }

    pub(super) fn gateway_id(&self) -> uuid::Uuid {
        self.gateway_id
    }

    #[cfg(unix)]
    pub(super) fn pty_host(
        &self,
    ) -> Option<vw_agent_apps::apps::launch::workbench_pty::pty_host::PtyHostClient> {
        self.pty_host.clone()
    }

    #[cfg(target_os = "macos")]
    pub(super) fn recovery_supervisor(&self) -> &std::sync::Arc<recovery::Supervisor> {
        &self.recovery
    }

    pub(crate) async fn shutdown(&self) {
        self.shutdown.cancel();
        #[cfg(target_os = "macos")]
        let _gate = self.recovery.gate.lock().await;
        #[cfg(unix)]
        native::shutdown(Some(self.gateway_id)).await;
    }
}

#[cfg(unix)]
fn local_pty_host_client()
-> Option<vw_agent_apps::apps::launch::workbench_pty::pty_host::PtyHostClient> {
    use std::os::unix::fs::PermissionsExt;

    let current = std::env::current_exe().ok()?;
    let is_host_bin = |path: &std::path::Path| {
        path.is_absolute()
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| matches!(name, "shiju" | "vibe-agent"))
            && path
                .metadata()
                .is_ok_and(|meta| meta.is_file() && (meta.permissions().mode() & 0o111) != 0)
    };
    let exe = if is_host_bin(&current) {
        current
    } else {
        let dir = current.parent()?;
        [dir.join("shiju"), dir.join("vibe-agent")]
            .into_iter()
            .find(|candidate| is_host_bin(candidate))?
    };
    Some(vw_agent_apps::apps::launch::workbench_pty::pty_host::PtyHostClient::daemon(
        agent_paths::paths().state.clone(),
        exe,
    ))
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
        Self(Some(LocalWorkbenchGateway {
            gateway_id: uuid::Uuid::new_v4(),
            shutdown: CancellationToken::new(),
            #[cfg(unix)]
            pty_host: None,
            recovery,
        }))
    }

    pub(super) fn gateway_id(&self) -> Option<uuid::Uuid> {
        self.0.as_ref().filter(|_| self.local()).map(LocalWorkbenchGateway::gateway_id)
    }

    pub(super) fn cancelled(&self) -> Option<CancellationToken> {
        self.0.as_ref().map(|local| local.shutdown.clone())
    }

    #[cfg(unix)]
    pub(super) fn pty_host(
        &self,
    ) -> Option<vw_agent_apps::apps::launch::workbench_pty::pty_host::PtyHostClient> {
        self.0.as_ref().filter(|_| self.local()).and_then(LocalWorkbenchGateway::pty_host)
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
            CliWorkbenchTarget::ManagedCodex { .. }
                if !cfg!(all(target_os = "macos", target_arch = "aarch64")) =>
            {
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
        CliWorkbenchTarget::NativeCli { app_id }
            if matches!(app_id.as_str(), "codex" | "agy")
                || gateway_agent_apps::launch::RECOVERABLE_EXTRA_NATIVE_CLIS
                    .contains(&app_id.as_str()) =>
        {
            authority.require()
        }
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
        })
        .post(|| async { unavailable() }),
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
        tokio::task::spawn_blocking(move || {
            gateway_agent_apps::launch::workbench_native_apps(&tenant)
        })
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
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(super) use native::managed_recovery_targets;
#[cfg(target_os = "macos")]
pub(super) use native::{
    CodexConfirmation, process_identity, start_agy_recovery, start_codex_recovery,
    start_extra_native_recovery, stop_recovery_pty,
};
#[cfg(unix)]
pub(super) use native::{Pty, RefreshStatusOutcome, start, stop};

#[cfg(all(test, unix))]
pub(super) use native::fixture_pty;
#[cfg(all(test, target_os = "macos"))]
pub(super) use native::recovery_fixture_pty;

#[cfg(all(test, target_os = "macos"))]
#[path = "pty_host_recovery_tests.rs"]
mod pty_host_recovery_tests;

#[cfg(not(unix))]
pub(super) async fn start(
    _: ProjectScope,
    _: String,
    _: String,
    _: CliWorkbenchTarget,
    _: Option<SshSessionSurface>,
    _: Option<String>,
    _: bool,
    _: Authority,
) -> Result<(StatusCode, Json<CliWorkbenchSession>), WorkbenchError> {
    Err(unavailable())
}
