use super::*;

impl AcpClient {
    pub async fn create_session(&self, cwd: impl AsRef<Path>) -> Result<SessionInfo, AcpError> {
        let cwd = cwd.as_ref().to_path_buf();
        self.send_actor_request(move |response_tx| ActorCommand::CreateSession { cwd, response_tx })
            .await
    }

    pub async fn load_session(
        &self,
        session_id: impl Into<String>,
        cwd: impl AsRef<Path>,
    ) -> Result<SessionInfo, AcpError> {
        let session_id = session_id.into();
        let cwd = cwd.as_ref().to_path_buf();
        self.send_actor_request(move |response_tx| ActorCommand::LoadSession {
            session_id,
            cwd,
            response_tx,
        })
        .await
    }

    pub async fn resume_session(
        &self,
        session_id: impl Into<String>,
        cwd: impl AsRef<Path>,
    ) -> Result<SessionInfo, AcpError> {
        let session_id = session_id.into();
        let cwd = cwd.as_ref().to_path_buf();
        self.send_actor_request(move |response_tx| ActorCommand::ResumeSession {
            session_id,
            cwd,
            response_tx,
        })
        .await
    }

    pub async fn set_session_mode(
        &self,
        session_id: impl Into<String>,
        cwd: impl AsRef<Path>,
        mode_id: impl Into<String>,
    ) -> Result<(), AcpError> {
        let session_id = session_id.into();
        let cwd = cwd.as_ref().to_path_buf();
        let mode_id = mode_id.into();
        self.send_actor_request(move |response_tx| ActorCommand::SetSessionMode {
            session_id,
            cwd,
            mode_id,
            response_tx,
        })
        .await
    }

    pub async fn set_session_config_option(
        &self,
        session_id: impl Into<String>,
        cwd: impl AsRef<Path>,
        option_name: impl Into<String>,
        value_id: impl Into<String>,
    ) -> Result<acp::SetSessionConfigOptionResponse, AcpError> {
        let session_id = session_id.into();
        let cwd = cwd.as_ref().to_path_buf();
        let option_name = option_name.into();
        let value_id = value_id.into();
        self.send_actor_request(move |response_tx| ActorCommand::SetSessionConfigOption {
            session_id,
            cwd,
            option_name,
            value_id,
            response_tx,
        })
        .await
    }

    /// SDK 0.10.4 has neither session/options nor its agent capability.
    /// Callers must explicitly authorize a draft session before calling create_session.
    pub fn session_options_without_session(
        &self,
    ) -> Result<Vec<acp::SessionConfigOption>, AcpError> {
        Err(AcpError::Initialize("session/options unavailable in this ACP SDK".into()))
    }

    /// Exact IDs from the current live session. Does not restore or create a session.
    pub async fn set_session_config_value(
        &self,
        session_id: impl Into<String>,
        cwd: impl AsRef<Path>,
        option_name: impl Into<String>,
        value: acp::SessionConfigOptionValue,
    ) -> Result<acp::SetSessionConfigOptionResponse, AcpError> {
        let session_id = session_id.into();
        let cwd = cwd.as_ref().to_path_buf();
        let option_name = option_name.into();
        self.send_actor_request(move |response_tx| ActorCommand::SetSessionConfigValue {
            session_id,
            cwd,
            option_name,
            value,
            response_tx,
        })
        .await
    }

    pub async fn set_session_model(
        &self,
        session_id: impl Into<String>,
        cwd: impl AsRef<Path>,
        model: impl Into<String>,
    ) -> Result<(), AcpError> {
        self.set_session_model_with_evidence(session_id, cwd, model).await.map(|_| ())
    }

    pub async fn set_session_model_with_evidence(
        &self,
        session_id: impl Into<String>,
        cwd: impl AsRef<Path>,
        model: impl Into<String>,
    ) -> Result<crate::ModelControlEvidence, AcpError> {
        let session_id = session_id.into();
        let cwd = cwd.as_ref().to_path_buf();
        let model = model.into();
        self.send_actor_request(move |response_tx| ActorCommand::SetSessionModel {
            session_id,
            cwd,
            model,
            response_tx,
        })
        .await
    }

    pub async fn run_prompt(
        &self,
        request: PromptRequest,
        on_event: &mut impl FnMut(PromptEvent),
    ) -> Result<PromptResult, AcpError> {
        self.start().await?;
        let command_tx = self.actor_command_tx()?;
        let (event_tx, mut event_rx) = mpsc::unbounded_channel();
        let (response_tx, response_rx) = oneshot::channel();
        let command = ActorCommand::RunPrompt { request, event_tx, response_tx };
        let unavailable = "ACP client actor is unavailable";
        if command_tx.send(command).is_err() {
            self.invalidate_actor();
            return Err(AcpError::Initialize(unavailable.to_string()));
        }

        let mut events_open = true;
        tokio::pin!(response_rx);

        loop {
            tokio::select! {
                result = &mut response_rx => {
                    let result = result.map_err(|err| {
                        self.invalidate_actor();
                        AcpError::PromptJoin(err.to_string())
                    })?;
                    while let Ok(event) = event_rx.try_recv() {
                        on_event(event);
                    }
                    return result;
                }
                maybe_event = event_rx.recv(), if events_open => {
                    match maybe_event {
                        Some(event) => on_event(event),
                        None => events_open = false,
                    }
                }
            }
        }
    }
}
