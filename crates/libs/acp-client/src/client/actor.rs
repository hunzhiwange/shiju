use super::*;

impl AcpClient {
    pub(super) fn run_actor_thread(
        self,
        command_rx: mpsc::UnboundedReceiver<ActorCommand>,
        startup_tx: oneshot::Sender<Result<(), AcpError>>,
    ) {
        let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => runtime,
            Err(err) => {
                let _ = startup_tx.send(Err(AcpError::Initialize(err.to_string())));
                self.invalidate_actor();
                return;
            }
        };

        runtime.block_on(async move {
            let local_set = tokio::task::LocalSet::new();
            local_set
                .run_until(async move {
                    let _ = startup_tx.send(Ok(()));
                    self.actor_loop(command_rx).await;
                })
                .await;
        });
    }

    async fn actor_loop(&self, mut command_rx: mpsc::UnboundedReceiver<ActorCommand>) {
        let mut runtime = None::<ActorRuntime>;
        let mut deferred_commands = std::collections::VecDeque::new();
        loop {
            let command = if let Some(command) = deferred_commands.pop_front() {
                Some(command)
            } else if runtime.is_some() {
                tokio::select! {
                    maybe_command = command_rx.recv() => maybe_command,
                    _ = tokio::time::sleep(self.actor_idle_timeout) => {
                        if let Some(active_runtime) = runtime.take() {
                            self.shutdown_actor_runtime(active_runtime, Some("idle_timeout"), false)
                                .await;
                        }
                        continue;
                    }
                    _ = async {
                        if let Some(active_runtime) = runtime.as_mut() {
                            let _ = (&mut active_runtime.io_closed_rx).await;
                        }
                    } => {
                        if runtime.as_ref().is_some_and(|active_runtime| active_runtime.io_task.is_finished())
                            && let Some(active_runtime) = runtime.take()
                        {
                            self.shutdown_actor_runtime(active_runtime, Some("io_closed"), false)
                                .await;
                        }
                        continue;
                    }
                }
            } else if Arc::strong_count(&self.actor_state) <= 1 {
                match command_rx.try_recv() {
                    Ok(command) => Some(command),
                    Err(mpsc::error::TryRecvError::Empty)
                    | Err(mpsc::error::TryRecvError::Disconnected) => {
                        self.store_reusable_session(None);
                        break;
                    }
                }
            } else {
                command_rx.recv().await
            };
            let Some(command) = command else {
                break;
            };
            match command {
                ActorCommand::CreateSession { cwd, response_tx } => {
                    let _ = response_tx.send(self.actor_create_session(&mut runtime, cwd).await);
                }
                ActorCommand::LoadSession { session_id, cwd, mut response_tx } => {
                    let result = tokio::select! {
                        result = self.actor_load_session(&mut runtime, session_id, cwd) => Some(result),
                        _ = response_tx.closed() => None,
                    };
                    if let Some(result) = result {
                        let _ = response_tx.send(result);
                    } else if let Some(active_runtime) = runtime.take() {
                        self.shutdown_actor_runtime(active_runtime, Some("load_cancelled"), false)
                            .await;
                    }
                }
                ActorCommand::ResumeSession { session_id, cwd, mut response_tx } => {
                    let result = tokio::select! {
                        result = self.actor_resume_session(&mut runtime, session_id, cwd) => Some(result),
                        _ = response_tx.closed() => None,
                    };
                    if let Some(result) = result {
                        let _ = response_tx.send(result);
                    } else if let Some(active_runtime) = runtime.take() {
                        self.shutdown_actor_runtime(
                            active_runtime,
                            Some("resume_cancelled"),
                            false,
                        )
                        .await;
                    }
                }
                ActorCommand::SetSessionMode { session_id, cwd, mode_id, response_tx } => {
                    let _ = response_tx.send(
                        self.actor_set_session_mode(&mut runtime, session_id, cwd, mode_id).await,
                    );
                }
                ActorCommand::SetSessionConfigOption {
                    session_id,
                    cwd,
                    option_name,
                    value_id,
                    response_tx,
                } => {
                    let _ = response_tx.send(
                        self.actor_set_session_config_option(
                            &mut runtime,
                            session_id,
                            cwd,
                            option_name,
                            value_id,
                        )
                        .await,
                    );
                }
                ActorCommand::SetSessionConfigValue {
                    session_id,
                    cwd,
                    option_name,
                    value,
                    mut response_tx,
                } => {
                    if response_tx.is_closed() {
                        continue;
                    }
                    let Some(active) = runtime.as_ref() else {
                        let _ = response_tx.send(Err(AcpError::SetSessionConfigOption(
                            "Native session is disconnected".into(),
                        )));
                        continue;
                    };
                    let result = tokio::select! {
                        biased;
                        _ = response_tx.closed() => None,
                        result = self.actor_set_session_config_value(
                            active, &session_id, &cwd, &option_name, value,
                        ) => Some(result),
                    };
                    if let Some(result) = result {
                        let _ = response_tx.send(result);
                    } else if let Some(active) = runtime.take() {
                        self.shutdown_actor_runtime(active, Some("config_cancelled"), false).await;
                    }
                }
                ActorCommand::SetSessionModel { session_id, cwd, model, response_tx } => {
                    let _ = response_tx.send(
                        self.actor_set_session_model(&mut runtime, session_id, cwd, model).await,
                    );
                }
                ActorCommand::RunPrompt { request, event_tx, response_tx } => {
                    let _ = response_tx.send(
                        self.actor_run_prompt(
                            &mut runtime,
                            request,
                            event_tx,
                            &mut command_rx,
                            &mut deferred_commands,
                        )
                        .await,
                    );
                }
                ActorCommand::Close { response_tx } => {
                    if let Some(active_runtime) = runtime.take() {
                        self.shutdown_actor_runtime(active_runtime, Some("client_close"), false)
                            .await;
                    } else {
                        self.store_reusable_session(None);
                    }
                    let _ = response_tx.send(());
                    return;
                }
            }
        }

        if let Some(active_runtime) = runtime.take() {
            self.shutdown_actor_runtime(active_runtime, Some("actor_channel_closed"), false).await;
        } else {
            self.store_reusable_session(None);
        }
    }

    async fn actor_run_prompt(
        &self,
        runtime: &mut Option<ActorRuntime>,
        request: PromptRequest,
        event_tx: mpsc::UnboundedSender<PromptEvent>,
        command_rx: &mut mpsc::UnboundedReceiver<ActorCommand>,
        deferred: &mut std::collections::VecDeque<ActorCommand>,
    ) -> Result<PromptResult, AcpError> {
        *self.permission_stats.lock() = PermissionStats::default();
        self.prepare_actor_runtime(runtime, request.cwd.clone()).await?;
        let active_runtime = runtime
            .as_mut()
            .ok_or_else(|| AcpError::Initialize("ACP actor runtime is missing".to_string()))?;

        let result = self
            .run_actor_prompt_with_controls(active_runtime, request, event_tx, Some(command_rx), deferred)
            .await;
        #[cfg(windows)]
        if matches!(&result, Err(AcpError::Cancel(_)))
            && let Some(active_runtime) = runtime.take()
        {
            self.shutdown_actor_runtime(active_runtime, Some("prompt_cancel_failed"), false).await;
        }
        result
    }
}

#[cfg(test)]
#[path = "actor_tests.rs"]
mod actor_tests;
