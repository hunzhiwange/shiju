//! ACP actor 会话控制命令。
//!
//! 本模块承载 actor 收到的 session/new、load、resume 和 session/set_* 控制命令。
//! actor 主循环只负责分发，具体协议调用和本地状态更新放在这里。

use super::*;

impl AcpClient {
    pub(super) async fn actor_create_session(
        &self,
        runtime: &mut Option<ActorRuntime>,
        cwd: PathBuf,
    ) -> Result<SessionInfo, AcpError> {
        self.prepare_actor_runtime(runtime, cwd.clone()).await?;
        let mut active_runtime = runtime
            .take()
            .ok_or_else(|| AcpError::Initialize("ACP actor runtime is missing".to_string()))?;
        match self.new_session_info(&active_runtime.conn, &cwd).await {
            Ok(session_info) => {
                let session_id = session_info.session_id.clone();
                *active_runtime.expected_session_id.lock() = Some(session_id.clone());
                tokio::task::yield_now().await;
                if let Some(reason) = self.actor_runtime_restart_reason(&mut active_runtime, &cwd) {
                    self.shutdown_actor_runtime(active_runtime, Some(reason), false).await;
                } else {
                    self.store_reusable_session(Some(session_id.clone()));
                    *runtime = Some(active_runtime);
                }
                Ok(session_info)
            }
            Err(err) => {
                let finalized = self
                    .shutdown_actor_runtime(active_runtime, Some("create_session_failed"), false)
                    .await;
                Err(enrich_acp_error_with_process_context(err, &finalized))
            }
        }
    }

    pub(super) async fn actor_load_session(
        &self,
        runtime: &mut Option<ActorRuntime>,
        session_id: String,
        cwd: PathBuf,
    ) -> Result<SessionInfo, AcpError> {
        self.prepare_actor_runtime(runtime, cwd.clone()).await?;
        let runtime = runtime
            .as_mut()
            .ok_or_else(|| AcpError::Initialize("ACP actor runtime is missing".to_string()))?;
        let session_info = self.load_session_info(&runtime.conn, &cwd, session_id.clone()).await?;
        *runtime.expected_session_id.lock() = Some(session_id.clone());
        self.store_reusable_session(Some(session_id.clone()));
        Ok(session_info)
    }

    pub(super) async fn actor_resume_session(
        &self,
        runtime: &mut Option<ActorRuntime>,
        session_id: String,
        cwd: PathBuf,
    ) -> Result<SessionInfo, AcpError> {
        self.prepare_actor_runtime(runtime, cwd.clone()).await?;
        let runtime = runtime
            .as_mut()
            .ok_or_else(|| AcpError::Initialize("ACP actor runtime is missing".to_string()))?;
        let session_info =
            self.resume_session_info(&runtime.conn, &cwd, session_id.clone()).await?;
        *runtime.expected_session_id.lock() = Some(session_id.clone());
        self.store_reusable_session(Some(session_id.clone()));
        Ok(session_info)
    }

    pub(super) async fn actor_set_session_mode(
        &self,
        runtime: &mut Option<ActorRuntime>,
        session_id: String,
        cwd: PathBuf,
        mode_id: String,
    ) -> Result<(), AcpError> {
        self.prepare_actor_runtime(runtime, cwd.clone()).await?;
        let runtime = runtime
            .as_mut()
            .ok_or_else(|| AcpError::Initialize("ACP actor runtime is missing".to_string()))?;
        self.resolve_existing_session(
            &runtime.conn,
            &cwd,
            session_id.clone(),
            &runtime.expected_session_id,
        )
        .await?;
        self.confirmed_mode_control(&runtime.conn, &session_id, &mode_id).await?;
        self.store_reusable_session(Some(session_id));
        Ok(())
    }

    pub(super) async fn actor_set_session_config_option(
        &self,
        runtime: &mut Option<ActorRuntime>,
        session_id: String,
        cwd: PathBuf,
        option_name: String,
        value_id: String,
    ) -> Result<acp::SetSessionConfigOptionResponse, AcpError> {
        self.prepare_actor_runtime(runtime, cwd.clone()).await?;
        let runtime = runtime
            .as_mut()
            .ok_or_else(|| AcpError::Initialize("ACP actor runtime is missing".to_string()))?;
        self.resolve_existing_session(
            &runtime.conn,
            &cwd,
            session_id.clone(),
            &runtime.expected_session_id,
        )
        .await?;
        let response = self
            .confirmed_config_control(&runtime.conn, &session_id, &option_name, &value_id)
            .await?;
        self.store_reusable_session(Some(session_id));
        Ok(response)
    }

    pub(super) async fn actor_set_session_model(
        &self,
        runtime: &mut Option<ActorRuntime>,
        session_id: String,
        cwd: PathBuf,
        model: String,
    ) -> Result<(), AcpError> {
        self.prepare_actor_runtime(runtime, cwd.clone()).await?;
        let runtime = runtime
            .as_mut()
            .ok_or_else(|| AcpError::Initialize("ACP actor runtime is missing".to_string()))?;
        self.resolve_existing_session(
            &runtime.conn,
            &cwd,
            session_id.clone(),
            &runtime.expected_session_id,
        )
        .await?;
        if self.agent_name == "junie" && self.config.env.contains_key("SHIJU_JUNIE_CONFIG") {
            self.confirmed_config_control(&runtime.conn, &session_id, "brave_mode", "off")
                .await?;
            self.confirmed_config_control(&runtime.conn, &session_id, "model", &model)
                .await?;
            self.store_reusable_session(Some(session_id));
            return Ok(());
        }
        if matches!(self.agent_name.as_str(), "harn" | "poolside" | "vtcode" | "aionrs")
            || (self.agent_name == "antigravity" && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE"))
            || self.managed_cortex()
            || (self.agent_name == "omp" && self.managed_workspace_io())
        {
            // These engines select the model through ACP config options. Require readback.
            self.confirmed_config_control(&runtime.conn, &session_id, "model", &model)
                .await?;
            self.store_reusable_session(Some(session_id));
            return Ok(());
        }
        if self.agent_name == "nova" {
            let state = self.actor_state.lock();
            let advertised = state
                .session_capabilities
                .as_ref()
                .and_then(|info| info.models.as_ref())
                .is_some_and(|models| {
                    models
                        .available_models
                        .iter()
                        .any(|entry| entry.model_id.0.as_ref() == model.as_str())
                });
            if !advertised {
                return Err(AcpError::SetSessionModel(
                    "Nova model is not in the current session catalog".into(),
                ));
            }
        }
        let error_context = format!(r#"for model "{}""#, model);
        runtime
            .conn
            .set_session_model(acp::SetSessionModelRequest::new(
                acp::SessionId::new(session_id.clone()),
                model.clone(),
            ))
            .await
            .map_err(|err| {
                wrap_session_control_error(
                    "session/set_model",
                    Some(error_context),
                    err,
                    AcpError::SetSessionModel,
                )
            })?;
        if let Some(info) = self.actor_state.lock().session_capabilities.as_mut()
            && let Some(models) = info.models.as_mut()
        {
            models.current_model_id = model.into();
        }
        self.store_reusable_session(Some(session_id));
        Ok(())
    }
}
