use std::{
    ffi::{OsStr, OsString},
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
};

use axum::{
    Router,
    extract::{Path, Request, State},
    http::StatusCode,
    middleware::{Next, from_fn_with_state},
    response::Response,
};
use gateway_pairing::pairing::{constant_time_eq, hash_skey};
use vw_api_transport::ProjectScope;
use vw_api_types::cli_workbench::{CliWorkbenchChildContext, CliWorkbenchTarget};

use crate::provider::connections::chatgpt;

use super::{ErrorCode, WORKBENCH, WorkbenchError, collaboration_routes, error, not_found};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct ChildAccessRebind {
    pub port: u16,
    pub token_hash: String,
}

pub(super) struct ChildAccess {
    context: String,
    rebind: ChildAccessRebind,
    server: tokio::task::JoinHandle<()>,
}

struct Binding {
    scope: ProjectScope,
    session_id: String,
    token_hash: String,
    terminal_local: chatgpt::Local,
}

impl ChildAccess {
    pub(super) async fn start(scope: &ProjectScope, session_id: &str) -> anyhow::Result<Self> {
        let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let token = uuid::Uuid::new_v4().to_string();
        let token_hash = hash_skey(&token);
        let rebind = ChildAccessRebind { port, token_hash: token_hash.clone() };
        let binding = Arc::new(Binding {
            scope: scope.clone(),
            session_id: session_id.to_owned(),
            token_hash,
            terminal_local: chatgpt::local(),
        });
        let context = serde_json::to_string(&CliWorkbenchChildContext {
            port,
            project_id: scope.project_id().as_ref().to_owned(),
            token,
        })?;
        let routes =
            collaboration_routes::<()>().route_layer(from_fn_with_state(binding, authorize));
        let app = Router::new().nest("/v1", routes);
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
                .await;
        });
        Ok(Self { context, rebind, server })
    }

    #[cfg(unix)]
    pub(super) async fn rebind(
        scope: &ProjectScope,
        session_id: &str,
        rebind: ChildAccessRebind,
    ) -> Option<Self> {
        if rebind.port == 0 || rebind.token_hash.is_empty() {
            return None;
        }
        let listener =
            tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, rebind.port)).await.ok()?;
        let binding = Arc::new(Binding {
            scope: scope.clone(),
            session_id: session_id.to_owned(),
            token_hash: rebind.token_hash.clone(),
            terminal_local: chatgpt::local(),
        });
        let routes =
            collaboration_routes::<()>().route_layer(from_fn_with_state(binding, authorize));
        let app = Router::new().nest("/v1", routes);
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
                .await;
        });
        Some(Self { context: String::new(), rebind, server })
    }

    pub(super) fn context(&self) -> &str {
        &self.context
    }

    #[cfg(unix)]
    pub(super) fn rebind_info(&self) -> ChildAccessRebind {
        self.rebind.clone()
    }
}

impl Drop for ChildAccess {
    fn drop(&mut self) {
        self.server.abort();
    }
}

pub(crate) fn cli_search_path(existing: Option<&OsStr>) -> Option<OsString> {
    let gateway = std::env::current_exe().ok()?;
    let bin = gateway.parent()?;
    let cli = if cfg!(windows) { "shiju.exe" } else { "shiju" };
    if !bin.join(cli).is_file() {
        return None;
    }
    let fallback = existing.is_none().then(shell_command::effective_path_env).flatten();
    let existing = existing.or_else(|| fallback.as_deref().map(OsStr::new));
    let paths = existing.into_iter().flat_map(std::env::split_paths).filter(|dir| dir != bin);
    std::env::join_paths(std::iter::once(bin.to_owned()).chain(paths)).ok()
}

async fn authorize(
    State(binding): State<Arc<Binding>>,
    Path(params): Path<std::collections::HashMap<String, String>>,
    mut request: Request,
    next: Next,
) -> Result<Response, WorkbenchError> {
    let token = gateway_types::auth::extract_auth_skey(request.headers());
    if !token.is_some_and(|token| constant_time_eq(&binding.token_hash, &hash_skey(token))) {
        return Err(error(
            StatusCode::UNAUTHORIZED,
            ErrorCode::Unauthorized,
            "invalid workbench child credential",
        ));
    }
    if params.get("project").map(String::as_str) != Some(binding.scope.project_id().as_ref()) {
        return Err(not_found());
    }

    let local = {
        let mut workbench = WORKBENCH.lock();
        let source = workbench.session_mut(&binding.scope, &binding.session_id)?;
        source.refresh_process_state();
        if source.child_access.is_none() {
            return Err(not_found());
        }
        match &source.info.target {
            CliWorkbenchTarget::Acp { .. } => source
                .turn
                .as_ref()
                .filter(|turn| !turn.cancel.is_cancelled())
                .map(|turn| turn.chatgpt_local.clone())
                .unwrap_or_default(),
            CliWorkbenchTarget::NativeCli { .. } | CliWorkbenchTarget::ManagedCodex { .. } => {
                binding.terminal_local.clone()
            }
            _ => chatgpt::Local::default(),
        }
    };
    request.extensions_mut().insert(binding.scope.tenant_scope().clone());
    Ok(chatgpt::with_delegated_local(local, request, next).await)
}

#[cfg(test)]
#[path = "child_access_tests.rs"]
mod tests;

#[cfg(target_os = "macos")]
pub(super) mod codex_reports {
    use std::{
        fs::Permissions,
        io,
        os::{fd::AsRawFd, unix::fs::PermissionsExt},
    };
    use tokio::net::{UnixListener, UnixStream};

    pub(in super::super) struct Listener {
        listener: UnixListener,
        directory: tempfile::TempDir,
    }

    impl Listener {
        pub(in super::super) fn bind() -> io::Result<Self> {
            let directory = tempfile::Builder::new()
                .prefix("shiju-codex-")
                .permissions(Permissions::from_mode(0o700))
                .tempdir_in("/tmp")?;
            let listener = UnixListener::bind(directory.path().join("report"))?;
            Ok(Self { listener, directory })
        }

        pub(in super::super) fn address(&self) -> std::path::PathBuf {
            self.directory.path().join("report")
        }

        pub(in super::super) async fn accept(&self) -> io::Result<(UnixStream, u32)> {
            loop {
                let (socket, _) = self.listener.accept().await?;
                if let Some(pid) = peer_pid(&socket) {
                    return Ok((socket, pid));
                }
            }
        }
    }

    fn peer_pid(socket: &UnixStream) -> Option<u32> {
        let mut pid: libc::pid_t = 0;
        let mut length = std::mem::size_of_val(&pid) as libc::socklen_t;
        let result = unsafe {
            libc::getsockopt(
                socket.as_raw_fd(),
                libc::SOL_LOCAL,
                libc::LOCAL_PEERPID,
                (&mut pid as *mut libc::pid_t).cast(),
                &mut length,
            )
        };
        (result == 0 && length as usize == std::mem::size_of_val(&pid) && pid > 0)
            .then_some(pid as u32)
    }
}
