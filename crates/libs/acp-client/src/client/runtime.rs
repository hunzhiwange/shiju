//! ACP actor runtime 管理。
//!
//! 本模块负责按需创建、复用、重启和关闭承载 ACP 连接的 runtime。actor 主循环只
//! 持有 `Option<ActorRuntime>` 并在命令到来时调用这里的窄方法。

use super::*;

impl AcpClient {
    pub(super) fn actor_runtime_restart_reason(
        &self,
        runtime: &mut ActorRuntime,
        cwd: &Path,
    ) -> Option<&'static str> {
        if runtime.cwd != cwd {
            return Some("cwd_changed");
        }
        if runtime.io_task.is_finished() {
            return Some("io_closed");
        }
        let exited = runtime.child.exited();
        match exited {
            Ok(true) => Some("agent_exited"),
            Ok(false) => None,
            Err(err) => {
                tracing::warn!(
                    target: "vw_acp",
                    acp_agent = %self.agent_name,
                    error = %err,
                    "failed to query ACP agent process state before reusing runtime"
                );
                Some("child_wait_error")
            }
        }
    }

    pub(super) async fn prepare_actor_runtime(
        &self,
        runtime: &mut Option<ActorRuntime>,
        cwd: PathBuf,
    ) -> Result<(), AcpError> {
        let restart_reason = runtime
            .as_mut()
            .and_then(|active_runtime| self.actor_runtime_restart_reason(active_runtime, &cwd));

        if let Some(reason) = restart_reason {
            if let Some(active_runtime) = runtime.take() {
                self.shutdown_actor_runtime(active_runtime, Some(reason), false).await;
            }
        } else if runtime.is_some() {
            return Ok(());
        }

        *runtime = Some(self.spawn_actor_runtime(&cwd).await?);
        Ok(())
    }

    async fn spawn_actor_runtime(&self, cwd: &Path) -> Result<ActorRuntime, AcpError> {
        let harn = self.harn_linux.lock().clone();
        if let Some(session) = harn {
            self.validate_harn_linux_session(&session)?;
            let (lease, stream) = harn_linux::SessionLease::start(&session).await?;
            let (input, output) = tokio::io::split(stream);
            return self.connect_actor_transport(cwd, ActorChild::Harn(lease), None,
                Box::pin(input), Box::pin(output)).await;
        }
        if cfg!(target_os = "linux") && self.agent_name == "harn"
            && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
        {
            return Err(AcpError::Initialize("Missing Linux Harn isolated transport".into()));
        }
        type Reader = Pin<Box<dyn AsyncRead + Unpin>>;
        type Writer = Pin<Box<dyn AsyncWrite + Unpin>>;
        let omp = self.omp_windows.lock().clone();
        if let Some(session) = omp {
            self.validate_omp_windows_session(&session)?;
            let (lease, stream) = omp_windows::SessionLease::start(&session).await?;
            let (input, output) = tokio::io::split(stream);
            return self.connect_actor_transport(cwd, ActorChild::Omp(lease), None,
                Box::pin(input), Box::pin(output)).await;
        }
        if cfg!(windows) && self.agent_name == "omp"
            && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
        {
            return Err(AcpError::Initialize("Missing Windows OMP isolated transport".into()));
        }
        let mimo = self.mimo_windows.lock().clone();
        if let Some(session) = mimo {
            self.validate_mimo_windows_session(&session)?;
            let (lease, stream) = mimo_windows::SessionLease::start(&session).await?;
            let (input, output) = tokio::io::split(stream);
            return self.connect_actor_transport(cwd, ActorChild::Mimo(lease), None,
                Box::pin(input), Box::pin(output)).await;
        }
        if cfg!(windows) && self.agent_name == "mimo-code"
            && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
        {
            return Err(AcpError::Initialize("Missing Windows MiMo isolated transport".into()));
        }
        let session = self.stakpak_windows.lock().clone();
        let (child, stderr_task, incoming, outgoing): (ActorChild, _, Reader, Writer) =
            if let Some(session) = session {
                self.validate_stakpak_windows_session(&session)?;
                let (lease, stream) = stakpak_windows::SessionLease::start(&session).await?;
                let (input, output) = tokio::io::split(stream);
                (ActorChild::Stakpak(lease), None, Box::pin(input), Box::pin(output))
            } else {
                // A managed Stakpak request must never fall back to a plain Job.
                if cfg!(windows) && self.agent_name == "stakpak"
                    && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
                {
                    return Err(AcpError::Initialize("Missing Windows Stakpak isolated transport".into()));
                }
                let ProcessHandles { mut child, stderr_task } =
                    if self.managed_corust()
                        || (cfg!(target_os = "linux") && self.auggie_sandbox.is_some())
                        || matches!(self.agent_name.as_str(), "codebuddy" | "nova" | "poolside")
                        || (matches!(self.agent_name.as_str(), "stakpak" | "cursor")
                            && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE"))
                    {
                        self.spawn_child_at(false, Some(cwd))?
                    } else {
                        self.spawn_child()?
                    };
                let input = child.stdout.take().ok_or(AcpError::MissingStdout)?;
                let output = child.stdin.take().ok_or(AcpError::MissingStdin)?;
                (child.into(), stderr_task, Box::pin(input), Box::pin(output))
            };
        self.connect_actor_transport(cwd, child, stderr_task, incoming, outgoing).await
    }

    pub(super) async fn connect_actor_transport(
        &self, cwd: &Path, child: ActorChild,
        stderr_task: Option<tokio::task::JoinHandle<String>>,
        incoming: Pin<Box<dyn AsyncRead + Unpin>>,
        outgoing: Pin<Box<dyn AsyncWrite + Unpin>>,
    ) -> Result<ActorRuntime, AcpError> {
        let pid = child.id();
        let outgoing = TappedWriter::new(outgoing, self.make_message_tap(AcpMessageDirection::Outbound)).compat_write();
        let expected_session_id = Arc::new(Mutex::new(None::<String>));
        let (event_tx, event_rx) = mpsc::unbounded_channel::<InternalEvent>();
        let incoming = TappedReader::new(
            nova_io::NovaReader::new(incoming, self.agent_name == "nova"),
            self.make_message_tap(AcpMessageDirection::Inbound),
        ).compat();
        let (conn, handle_io) = acp::ClientSideConnection::new(
            self.build_event_client(cwd, expected_session_id.clone(), event_tx),
            outgoing,
            incoming,
            |fut| {
                tokio::task::spawn_local(fut);
            },
        );
        let (io_closed_tx, io_closed_rx) = oneshot::channel();
        let io_task = tokio::task::spawn_local(async move {
            let _ = handle_io.await;
            let _ = io_closed_tx.send(());
        });

        match self.initialize_connection(&conn).await {
            Ok(prompt_capabilities) => {
                self.record_actor_start(pid);
                Ok(ActorRuntime {
                    cwd: cwd.to_path_buf(),
                    child,
                    stderr_task,
                    expected_session_id,
                    event_rx,
                    conn,
                    prompt_capabilities,
                    io_closed_rx,
                    io_task,
                })
            }
            Err(err) => {
                let cleanup_targets = process_cleanup_targets(match &child {
                    ActorChild::Harn(_) => None,
                    ActorChild::Process(child) => child.id(),
                    ActorChild::Stakpak(_) | ActorChild::Mimo(_) | ActorChild::Omp(_) => None,
                });
                self.shutdown_io_task(io_task).await;
                let finalized = self.finalize_actor_child(child, stderr_task, cleanup_targets).await;
                Err(enrich_acp_error_with_process_context(err, &finalized))
            }
        }
    }

    pub(super) async fn shutdown_actor_runtime(
        &self,
        runtime: ActorRuntime,
        reason: Option<&str>,
        unexpected_during_prompt: bool,
    ) -> FinalizedChild {
        let ActorRuntime {
            cwd: _,
            child,
            stderr_task,
            expected_session_id,
            event_rx,
            conn,
            prompt_capabilities: _,
            io_closed_rx,
            io_task,
        } = runtime;
        let cleanup_targets = process_cleanup_targets(match &child {
                    ActorChild::Harn(_) => None,
                    ActorChild::Process(child) => child.id(),
                    ActorChild::Stakpak(_) | ActorChild::Mimo(_) | ActorChild::Omp(_) => None,
                });
        drop(conn);
        drop(event_rx);
        drop(expected_session_id);
        drop(io_closed_rx);
        self.shutdown_io_task(io_task).await;
        let finalized =
            self.finalize_actor_child(child, stderr_task, cleanup_targets).await;
        self.record_actor_exit(finalized.summary.clone(), reason, unexpected_during_prompt);
        self.store_reusable_session(None);
        finalized
    }

    async fn finalize_actor_child(
        &self, child: ActorChild, stderr_task: Option<tokio::task::JoinHandle<String>>,
        cleanup_targets: ProcessCleanupTargets,
    ) -> FinalizedChild {
        match child {
            ActorChild::Harn(lease) => lease.close().await,
            ActorChild::Process(child) => self.finalize_child_with_cleanup_targets(child, stderr_task, cleanup_targets).await,
            ActorChild::Stakpak(lease) => lease.close().await,
            ActorChild::Mimo(lease) => lease.close().await,
            ActorChild::Omp(lease) => lease.close().await,
        }
    }

    async fn shutdown_io_task(&self, io_task: tokio::task::JoinHandle<()>) {
        io_task.abort();
        let _ = io_task.await;
    }
}
