//! ACP actor 生命周期状态记录。
//!
//! 本模块只维护 actor 句柄、可复用会话 id 和代理进程生命周期快照，避免这些
//! 状态更新散落在 actor 调度逻辑中。

use super::*;
use acp_lifecycle::AgentLifecycleExit;

impl AcpClient {
    pub(super) fn invalidate_actor(&self) {
        let mut state = self.actor_state.lock();
        state.handle = None;
        state.reusable_session_id = None;
        state.lifecycle.pid = None;
        state.agent_version = None;
        state.qwen_runtime_verified = false;
        state.qwen_confirmed_session = None;
        state.claude_runtime_verified = false;
        state.claude_confirmed_session = None;
        state.codex_runtime_verified = false;
        state.codex_confirmed_session = None;
    }

    /// 判断指定会话是否正被当前 actor 运行时复用。
    pub fn has_reusable_session(&self, session_id: &str) -> bool {
        self.actor_state
            .lock()
            .reusable_session_id
            .as_deref()
            .is_some_and(|active_session_id| active_session_id == session_id)
    }

    /// Return advertised capabilities only while this actor owns the live session.
    pub fn session_capabilities(&self, session_id: &str) -> Option<crate::SessionCapabilities> {
        let state = self.actor_state.lock();
        if state.lifecycle.pid.is_none() || state.reusable_session_id.as_deref() != Some(session_id)
        {
            return None;
        }
        state.session_capabilities.as_ref().filter(|info| info.session_id == session_id).cloned()
    }

    /// Read current policy and control readiness without starting a process or sending RPCs.
    pub fn session_access_policy(&self, session_id: &str) -> Result<crate::AccessPolicy, AcpError> {
        self.ensure_session_controls_ready(session_id)?;
        let info = self
            .session_capabilities(session_id)
            .ok_or_else(|| AcpError::Prompt("ACP session is disconnected".into()))?;
        Ok(self.access_policy(info.modes.as_ref(), info.config_options.as_deref()))
    }

    pub fn agent_name(&self) -> &str {
        &self.agent_name
    }

    /// Non-secret runtime version from the current initialize handshake.
    pub fn agent_version(&self) -> Option<String> {
        let state = self.actor_state.lock();
        state.lifecycle.pid.and(state.agent_version.clone())
    }

    /// 获取当前代理进程生命周期快照。
    pub fn get_agent_lifecycle_snapshot(&self) -> AgentLifecycleSnapshot {
        self.actor_state.lock().lifecycle.clone()
    }

    pub(super) fn record_actor_start(&self, pid: Option<u32>) {
        let mut state = self.actor_state.lock();
        state.lifecycle.pid = pid;
        state.lifecycle.started_at = Some(iso_now());
        state.lifecycle.last_exit = None;
    }

    pub(super) fn record_actor_exit(
        &self,
        exit: ChildExitSummary,
        reason: Option<&str>,
        unexpected_during_prompt: bool,
    ) {
        let mut state = self.actor_state.lock();
        state.lifecycle.pid = None;
        state.agent_version = None;
        state.qwen_runtime_verified = false;
        state.qwen_confirmed_session = None;
        state.claude_runtime_verified = false;
        state.claude_confirmed_session = None;
        state.codex_runtime_verified = false;
        state.codex_confirmed_session = None;
        state.lifecycle.last_exit = Some(AgentLifecycleExit {
            exit_code: exit.exit_code,
            signal: exit.signal,
            exited_at: Some(iso_now()),
            reason: reason.map(ToOwned::to_owned),
            unexpected_during_prompt,
        });
    }

    pub(super) fn store_reusable_session(&self, session_id: Option<String>) {
        self.actor_state.lock().reusable_session_id = session_id;
    }
}

/// Sanitized outcome of an explicit initialize-only connection probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionDiagnostic {
    StartupFailed,
    HandshakeFailed,
    AuthenticationRequired,
    Connected,
    TimedOut,
    Cancelled,
}

struct DiagnosticClient;

enum DiagnosticTarget {
    Command(AcpAgentConfig),
    #[cfg(windows)]
    IsolatedCorust,
}

#[async_trait::async_trait(?Send)]
impl acp::Client for DiagnosticClient {
    async fn request_permission(
        &self,
        _: acp::RequestPermissionRequest,
    ) -> acp::Result<acp::RequestPermissionResponse> {
        Err(acp::Error::method_not_found())
    }
    async fn session_notification(&self, _: acp::SessionNotification) -> acp::Result<()> {
        Ok(())
    }
}

impl AcpClient {
    /// Probe initialization without authentication, sessions or client capabilities.
    /// Cancellation requests cleanup; dropping the waiter also requests cleanup.
    pub async fn diagnose_connection(
        &self,
        cancellation: tokio_util::sync::CancellationToken,
    ) -> ConnectionDiagnostic {
        Self::run_diagnostic(DiagnosticTarget::Command(self.config.clone()), cancellation).await
    }

    /// Probe only the built-in, verified Corust installation through private LPAC stdio.
    #[cfg(windows)]
    pub async fn diagnose_isolated_windows_corust(
        cancellation: tokio_util::sync::CancellationToken,
    ) -> ConnectionDiagnostic {
        Self::run_diagnostic(DiagnosticTarget::IsolatedCorust, cancellation).await
    }

    async fn run_diagnostic(
        target: DiagnosticTarget,
        cancellation: tokio_util::sync::CancellationToken,
    ) -> ConnectionDiagnostic {
        let (tx, rx) = oneshot::channel();
        let spawned = thread::Builder::new().name("acp-diagnostic".into()).spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
                let _ = tx.send(ConnectionDiagnostic::StartupFailed);
                return;
            };
            runtime.block_on(tokio::task::LocalSet::new().run_until(async move {
                let mut tx = tx;
                if cancellation.is_cancelled() || tx.is_closed() {
                    let _ = tx.send(ConnectionDiagnostic::Cancelled);
                    return;
                }
                let config = match target {
                    DiagnosticTarget::Command(config) => config,
                    #[cfg(windows)]
                    DiagnosticTarget::IsolatedCorust => {
                        let result = probe_isolated_corust(&cancellation, &mut tx).await;
                        let _ = tx.send(result);
                        return;
                    }
                };
                let client = AcpClient::new("connection-diagnostic", config);
                let Ok(ProcessHandles { mut child, stderr_task }) = client.spawn_child_with_stderr(true) else {
                    let _ = tx.send(ConnectionDiagnostic::StartupFailed);
                    return;
                };
                // Diagnostic spawning directs stderr to the null device.
                debug_assert!(stderr_task.is_none());
                let targets = process_cleanup_targets(child.id());
                let result = initialize_probe(
                    child.stdin.take().expect("piped stdin"),
                    child.stdout.take().expect("piped stdout"),
                    &cancellation,
                    &mut tx,
                ).await;
                let _ = client.finalize_child_with_cleanup_targets(child, None, targets).await;
                let _ = tx.send(result);
            }));
        });
        if spawned.is_err() {
            return ConnectionDiagnostic::StartupFailed;
        }
        rx.await.unwrap_or(ConnectionDiagnostic::StartupFailed)
    }
}

async fn initialize_probe(
    outgoing: impl tokio::io::AsyncWrite + Unpin + 'static,
    incoming: impl tokio::io::AsyncRead + Unpin + 'static,
    cancellation: &tokio_util::sync::CancellationToken,
    result_tx: &mut oneshot::Sender<ConnectionDiagnostic>,
) -> ConnectionDiagnostic {
    let (conn, io) = acp::ClientSideConnection::new(
        DiagnosticClient, outgoing.compat_write(), incoming.compat(),
        |future| { tokio::task::spawn_local(future); },
    );
    let io_task = tokio::task::spawn_local(async move { let _ = io.await; });
    let result = tokio::select! {
        biased;
        _ = cancellation.cancelled() => ConnectionDiagnostic::Cancelled,
        _ = result_tx.closed() => ConnectionDiagnostic::Cancelled,
        response = timeout(Duration::from_secs(10), conn.initialize(acp::InitializeRequest::new(acp::ProtocolVersion::V1))) => match response {
            Err(_) => ConnectionDiagnostic::TimedOut,
            Ok(Err(_)) => ConnectionDiagnostic::HandshakeFailed,
            Ok(Ok(response)) if !response.auth_methods.is_empty() => ConnectionDiagnostic::AuthenticationRequired,
            Ok(Ok(_)) => ConnectionDiagnostic::Connected,
        }
    };
    drop(conn);
    io_task.abort();
    let _ = io_task.await;
    result
}

#[cfg(windows)]
async fn probe_isolated_corust(
    cancellation: &tokio_util::sync::CancellationToken,
    result_tx: &mut oneshot::Sender<ConnectionDiagnostic>,
) -> ConnectionDiagnostic {
    const AGENT: &str = "corust-agent";
    let Ok(Some((command, args))) = acp_agent_registry::reviewed_agent_command(AGENT) else {
        return ConnectionDiagnostic::StartupFailed;
    };
    if !args.is_empty() {
        return ConnectionDiagnostic::StartupFailed;
    }
    if cancellation.is_cancelled() || result_tx.is_closed() {
        return ConnectionDiagnostic::Cancelled;
    }
    let Ok(mut child) = acp_host_io::isolated_stdio::spawn_isolated_stdio_with_scratch(
        Path::new(&command), &[],
    ) else {
        return ConnectionDiagnostic::StartupFailed;
    };
    let (Some(stdin), Some(stdout), Some(mut stderr)) =
        (child.take_stdin(), child.take_stdout(), child.take_stderr())
    else {
        let _ = child.cancel().await;
        return ConnectionDiagnostic::StartupFailed;
    };
    let drain = tokio::task::spawn_local(async move {
        let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
    });
    let result = initialize_probe(stdin, stdout, cancellation, result_tx).await;
    let cleanup = child.cancel().await;
    drain.abort();
    let _ = drain.await;
    if cleanup.is_err() {
        return ConnectionDiagnostic::StartupFailed;
    }
    result
}
