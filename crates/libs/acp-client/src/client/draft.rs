use super::*;
use std::ops::ControlFlow;

#[derive(Debug, Clone, Copy)]
pub enum DraftFailure {
    NotInstalled,
    LoginRequired,
    ConnectionRequired,
    Rejected,
    Timeout,
    PreviewUnavailable,
}

type Next<T> = ControlFlow<T, (String, acp::SessionConfigOptionValue)>;

impl AcpClient {
    /// Only for a host-approved, non-persistent adapter. Never share the caller's actor.
    /// Dropping the receiver interrupts even a stalled initialize or session/new.
    pub async fn probe_draft<T: Send + 'static>(
        &self,
        cwd: PathBuf,
        mut next: impl FnMut(&crate::SessionCapabilities) -> Next<T> + Send + 'static,
    ) -> Result<T, DraftFailure> {
        let client = Self::new(self.agent_name.clone(), self.config.clone())
            .with_desktop_workspace(Some(cwd.clone()))
            .with_permission_mode(PermissionMode::DenyAll)
            .with_non_interactive_permissions(Some(NonInteractivePermissionPolicy::Deny));
        let (mut tx, rx) = oneshot::channel();
        let run = move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build()
            else {
                return;
            };
            let probe = async move {
                if tx.is_closed() {
                    return;
                }
                let ProcessHandles { mut child, stderr_task } =
                    match client.spawn_scoped(true, Some(&cwd), true) {
                        Ok(process) => process,
                        Err(err) => {
                            let failure = match err {
                                AcpError::Spawn(e) if e.kind() == std::io::ErrorKind::NotFound => {
                                    DraftFailure::NotInstalled
                                }
                                _ => DraftFailure::ConnectionRequired,
                            };
                            let _ = tx.send(Err(failure));
                            return;
                        }
                    };
                let (conn, io) = acp::ClientSideConnection::new(
                    DiagnosticClient,
                    protocol::InitializeWriter::new(child.stdin.take().expect("piped stdin"))
                        .compat_write(),
                    child.stdout.take().expect("piped stdout").compat(),
                    |future| {
                        tokio::task::spawn_local(future);
                    },
                );
                let io = tokio::task::spawn_local(async move {
                    let _ = io.await;
                });
                let result = tokio::select! {
                    biased;
                    _ = tx.closed() => None,
                    result = timeout(Duration::from_secs(15), client.exchange_draft(&conn, &io, &cwd, &mut next)) =>
                        Some(result.unwrap_or(Err(DraftFailure::Timeout))),
                };
                let targets = process_cleanup_targets(child.id());
                drop(conn);
                io.abort();
                let _ = io.await;
                let _ =
                    client.finalize_child_with_cleanup_targets(child, stderr_task, targets).await;
                if let Some(result) = result {
                    let _ = tx.send(result);
                }
            };
            runtime.block_on(tokio::task::LocalSet::new().run_until(probe));
        };
        thread::Builder::new()
            .name("acp-draft".into())
            .spawn(run)
            .map_err(|_| DraftFailure::ConnectionRequired)?;
        rx.await.unwrap_or(Err(DraftFailure::ConnectionRequired))
    }

    async fn exchange_draft<T>(
        &self,
        conn: &acp::ClientSideConnection,
        io: &tokio::task::JoinHandle<()>,
        cwd: &Path,
        next: &mut impl FnMut(&crate::SessionCapabilities) -> Next<T>,
    ) -> Result<T, DraftFailure> {
        // The SDK cancels pending requests with InternalError when the pipe closes.
        // An adapter that cannot start offline needs a live session to report options.
        let remote = |error: acp::Error| match error.code {
            acp::ErrorCode::AuthRequired => DraftFailure::LoginRequired,
            acp::ErrorCode::InternalError if io.is_finished() => DraftFailure::ConnectionRequired,
            _ => DraftFailure::Rejected,
        };
        // No authenticate, native access sync, MCP mounts, session restore or prompts.
        conn.initialize(acp::InitializeRequest::new(acp::ProtocolVersion::V1))
            .await
            .map_err(remote)?;
        let session = conn
            .new_session(acp::NewSessionRequest::new(cwd.to_path_buf()))
            .await
            .map_err(remote)?;
        let mut info = crate::SessionCapabilities {
            session_id: session.session_id.to_string(),
            modes: session.modes,
            models: session.models,
            config_options: session.config_options,
        };
        if info.session_id.trim().is_empty() {
            return Err(DraftFailure::Rejected);
        }
        loop {
            let (id, value) = match next(&info) {
                ControlFlow::Break(result) => return Ok(result),
                ControlFlow::Continue(change) => change,
            };
            let option = info
                .config_options
                .iter()
                .flatten()
                .find(|o| o.id.0.as_ref() == id.as_str())
                .ok_or(DraftFailure::PreviewUnavailable)?;
            if crate::session_mode_preference::is_private_config(option) {
                return Err(DraftFailure::PreviewUnavailable);
            }
            let response = self
                .confirmed_typed_control(conn, &info.session_id, &id, value, Some(option))
                .await
                .map_err(|err| match err {
                    AcpError::SetSessionConfigOption(reason) if reason.contains("timed out") => {
                        DraftFailure::Timeout
                    }
                    AcpError::SetSessionConfigOption(reason)
                        if reason.ends_with(&format!("(ACP {})", acp::ErrorCode::AuthRequired)) =>
                    {
                        DraftFailure::LoginRequired
                    }
                    AcpError::SetSessionConfigOption(reason)
                        if reason.contains("rejected (ACP") =>
                    {
                        DraftFailure::Rejected
                    }
                    _ => DraftFailure::PreviewUnavailable,
                })?;
            info.config_options = Some(response.config_options);
        }
    }
}
