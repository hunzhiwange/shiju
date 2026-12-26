use super::*;
use crate::session_mode_preference::{
    is_reasoning_config, is_reasoning_config_id, is_unadvertised_reasoning_config,
    resolve_config_value, validate_select_value,
};

#[cfg(not(test))]
pub(super) const CONTROL_TIMEOUT: Duration = Duration::from_secs(30);
#[cfg(test)]
pub(super) const CONTROL_TIMEOUT: Duration = Duration::from_millis(100);

impl AcpClient {
    pub(super) fn ensure_session_controls_ready(&self, session_id: &str) -> Result<(), AcpError> {
        if self.cancelling_session_ids.lock().contains(session_id) {
            return Err(AcpError::Prompt(
                "ACP session cancellation is in progress; retry later".into(),
            ));
        }
        let state = self.actor_state.lock();
        if state
            .pending_controls
            .keys()
            .chain(state.pending_native.iter())
            .any(|(id, _)| id == session_id)
        {
            return Err(AcpError::Prompt(
                "ACP session control is not confirmed; retry the failed control before prompting"
                    .into(),
            ));
        }
        Ok(())
    }

    pub(super) async fn confirmed_config_control(
        &self,
        conn: &acp::ClientSideConnection,
        session_id: &str,
        option_name: &str,
        value_id: &str,
    ) -> Result<acp::SetSessionConfigOptionResponse, AcpError> {
        let resolved_option = {
            let state = self.actor_state.lock();
            let options = state
                .session_capabilities
                .as_ref()
                .filter(|info| info.session_id == session_id)
                .and_then(|info| info.config_options.as_deref());
            let option_id = option_name.trim();
            if is_reasoning_config_id(option_id)
                || options.is_some_and(|options| {
                    options.iter().any(|option| {
                        option.id.0.as_ref() == option_id && is_reasoning_config(option)
                    })
                })
            {
                Some(resolve_config_value(options, option_id, value_id).map_err(|error| {
                    if self.agent_name == "codex"
                        && is_unadvertised_reasoning_config(options, option_id)
                    {
                        AcpError::UnadvertisedReasoningOption(error)
                    } else {
                        AcpError::SetSessionConfigOption(error)
                    }
                })?)
            } else {
                None
            }
        };
        self.confirmed_config_control_exact(
            conn,
            session_id,
            resolved_option.as_deref().unwrap_or(option_name),
            value_id,
        )
        .await
    }

    async fn confirmed_config_control_exact(
        &self,
        conn: &acp::ClientSideConnection,
        session_id: &str,
        option_name: &str,
        value_id: &str,
    ) -> Result<acp::SetSessionConfigOptionResponse, AcpError> {
        self.confirmed_typed_control(
            conn,
            session_id,
            option_name,
            acp::SessionConfigOptionValue::value_id(value_id.to_owned()),
            None,
        )
        .await
    }

    pub(super) async fn confirmed_typed_control(
        &self,
        conn: &acp::ClientSideConnection,
        session_id: &str,
        option_name: &str,
        value: acp::SessionConfigOptionValue,
        native_option: Option<&acp::SessionConfigOption>,
    ) -> Result<acp::SetSessionConfigOptionResponse, AcpError> {
        let native = native_option.is_some();
        let mode = native_option
            .is_some_and(|opt| opt.category == Some(acp::SessionConfigOptionCategory::Mode));
        let select = value.as_value_id().map(|id| id.0.as_ref());
        let guarded = || {
            select.ok_or_else(|| {
                AcpError::SetSessionConfigOption("Permission controls require named values".into())
            })
        };
        if option_name == "permission" {
            self.guard_dimcode_permission(session_id, guarded()?).await?;
        }
        if self.agent_name == "hermes" && option_name == "edit_approval_policy" {
            let mode = if guarded()? == "ask" { "default" } else { "dont_ask" };
            self.guard_hermes_mode(session_id, mode).await?;
        }
        if mode || option_name == "mode" {
            self.guard_native_mode(session_id, guarded()?).await?;
        }
        let key = (session_id.to_string(), option_name.to_string());
        if native {
            let mut state = self.actor_state.lock();
            state.pending_native.insert(key.clone());
            let mut order = state.config_order.lock();
            if order.session != session_id {
                *order = ConfigOrder { session: session_id.to_owned(), ..Default::default() };
            }
            order.active = true;
            order.request = None;
            order.replied = false;
            order.newer_update = false;
        } else {
            self.actor_state.lock().pending_controls.insert(key.clone(), guarded()?.into());
        }
        let response = timeout(
            CONTROL_TIMEOUT,
            conn.set_session_config_option(acp::SetSessionConfigOptionRequest::new(
                session_id.to_string(),
                option_name.to_string(),
                value.clone(),
            )),
        )
        .await;
        let newer_update = if native {
            let state = self.actor_state.lock();
            let mut order = state.config_order.lock();
            order.active = false;
            order.newer_update
        } else {
            false
        };
        let response = response
            .map_err(|_| {
                AcpError::SetSessionConfigOption(
                    "session/set_config_option timed out; retry before prompting".into(),
                )
            })?
            .map_err(|err| {
                if native {
                    return AcpError::SetSessionConfigOption(format!(
                        "session/set_config_option rejected (ACP {})",
                        err.code
                    ));
                }
                wrap_session_control_error(
                    "session/set_config_option",
                    select.map(|id| format!(r#"for "{}"="{}""#, option_name, id)),
                    err,
                    AcpError::SetSessionConfigOption,
                )
            })?;
        let mut matches =
            response.config_options.iter().filter(|option| option.id.0.as_ref() == option_name);
        let option = matches.next().ok_or_else(|| {
            AcpError::SetSessionConfigOption("Requested option missing from response".into())
        })?;
        let confirmed = match &option.kind {
            acp::SessionConfigKind::Select(s) => value.as_value_id() == Some(&s.current_value),
            acp::SessionConfigKind::Boolean(b) => value.as_bool() == Some(b.current_value),
            _ => false,
        };
        if !confirmed || matches.next().is_some() {
            return Err(AcpError::SetSessionConfigOption(
                "Agent returned a different or ambiguous value; retry before prompting".into(),
            ));
        }
        let mut state = self.actor_state.lock();
        if native {
            state.pending_native.remove(&key);
        } else if state.pending_controls.get(&key).map(String::as_str) == select {
            state.pending_controls.remove(&key);
        } else {
            return Err(AcpError::SetSessionConfigOption(
                "Superseded configuration response".into(),
            ));
        }
        if !newer_update
            && let Some(info) = state.session_capabilities.as_mut()
            && info.session_id == session_id
        {
            info.config_options = Some(response.config_options.clone());
        }
        Ok(response)
    }

    pub(super) async fn confirmed_mode_control(
        &self,
        conn: &acp::ClientSideConnection,
        session_id: &str,
        mode_id: &str,
    ) -> Result<(), AcpError> {
        self.guard_native_mode(session_id, mode_id).await?;
        let key = (session_id.to_string(), "session/set_mode".to_string());
        self.actor_state.lock().pending_controls.insert(key.clone(), mode_id.to_string());
        let capabilities = self
            .actor_state
            .lock()
            .session_capabilities
            .clone()
            .filter(|info| info.session_id == session_id);
        if let Some(options) = capabilities.as_ref().and_then(|info| info.config_options.as_ref())
            && let Some(option) = options
                .iter()
                .find(|option| option.category == Some(acp::SessionConfigOptionCategory::Mode))
        {
            validate_select_value(option, mode_id).map_err(AcpError::SetSessionConfigOption)?;
            self.confirmed_config_control_exact(conn, session_id, option.id.0.as_ref(), mode_id)
                .await?;
            self.actor_state.lock().pending_controls.remove(&key);
            return Ok(());
        }
        let modes = capabilities.as_ref().and_then(|info| info.modes.as_ref());
        let iflow_load_mode = self.agent_name == "iflow"
            && modes.is_none()
            && matches!(
                mode_id,
                crate::access_policy::iflow::FULL_MODE
                    | crate::access_policy::iflow::RESTRICTED_MODE
            );
        if !iflow_load_mode
            && !modes.is_some_and(|modes| {
                modes.available_modes.iter().any(|mode| mode.id.0.as_ref() == mode_id)
            })
        {
            return Err(AcpError::Prompt("Agent did not advertise the requested session mode; retry with a supported control".into()));
        }
        timeout(
            CONTROL_TIMEOUT,
            conn.set_session_mode(acp::SetSessionModeRequest::new(
                session_id.to_string(),
                mode_id.to_string(),
            )),
        )
        .await
        .map_err(|_| AcpError::Prompt("session/set_mode timed out; retry before prompting".into()))?
        .map_err(|err| AcpError::Prompt(err.to_string()))?;
        self.actor_state.lock().pending_controls.remove(&key);
        if self.agent_name == "iflow" {
            self.actor_state.lock().iflow_acknowledged_mode =
                Some((session_id.into(), mode_id.into()));
        }
        Ok(())
    }
}

impl AcpClient {
    async fn guard_native_mode(&self, session_id: &str, mode_id: &str) -> Result<(), AcpError> {
        if self.managed_corust() && !matches!(mode_id, "default" | "readonly") {
            return Err(AcpError::Prompt(
                "Managed Corust requires native tool approval callbacks".into(),
            ));
        }
        self.guard_goose_mode(session_id, mode_id).await?;
        self.guard_hermes_mode(session_id, mode_id).await?;
        self.guard_iflow_mode(session_id, mode_id).await?;
        self.guard_kimi_mode(session_id, mode_id).await?;
        self.guard_codebuddy_mode(session_id, mode_id).await?;
        self.guard_qoder_mode(session_id, mode_id).await?;
        self.guard_vibe_mode(session_id, mode_id).await?;
        if self.agent_name == "gemini" {
            if !crate::access_policy::gemini::restricted_mode(mode_id) {
                return Err(AcpError::Prompt("Gemini native approval modes lack confirmed revocation and change tools or prompts; use client approvals".into()));
            }
            if self.has_active_prompt() {
                self.cancel(session_id).await?;
                return Err(AcpError::Prompt("Gemini mode changes cannot revoke an active turn; cancellation requested, wait for completion before retrying".into()));
            }
        }
        if self.agent_name == "claude" {
            use crate::access_policy::claude::{AUTO_MODE, FULL_MODE, desktop_restricted_mode};
            self.actor_state.lock().claude_confirmed_session = None;
            if (mode_id == FULL_MODE
                || (mode_id == AUTO_MODE && managed_claude_settings(&self.config).is_some())
                || (self.desktop_workspace.is_some() && !desktop_restricted_mode(mode_id)))
                && !(self.full_access && self.permission_mode == PermissionMode::ApproveAll)
            {
                return Err(AcpError::Prompt(
                    "Claude native auto-approval requires the current full access grant".into(),
                ));
            }
            if self.has_active_prompt() {
                self.cancel(session_id).await?;
                return Err(AcpError::Prompt("Claude mode changes cannot revoke an active turn; cancellation requested, wait for completion before retrying".into()));
            }
        }
        if self.agent_name == "qwen" {
            self.actor_state.lock().qwen_confirmed_session = None;
            if mode_id == crate::access_policy::qwen::FULL_MODE
                && !self.actor_state.lock().qwen_runtime_verified
            {
                return Err(AcpError::Prompt(
                    "Qwen native access requires a verified runtime and confirmed config control"
                        .into(),
                ));
            }
            if mode_id == crate::access_policy::qwen::FULL_MODE
                && !(self.full_access && self.permission_mode == PermissionMode::ApproveAll)
            {
                return Err(AcpError::Prompt(
                    "Qwen bypass requires the current host grant; host deny cannot be overridden"
                        .into(),
                ));
            }
            if self.has_active_prompt() {
                self.cancel(session_id).await?;
                return Err(AcpError::Prompt("Qwen mode changes cannot revoke an active turn; cancellation requested, wait for completion before retrying".into()));
            }
        }
        self.guard_codex_mode(session_id, mode_id).await
    }

    pub(super) async fn sync_native_access(
        &self,
        conn: &acp::ClientSideConnection,
        session_id: &str,
    ) -> Result<(), AcpError> {
        self.sync_dimcode_access(conn, session_id).await?;
        self.sync_codex_access(conn, session_id).await?;
        self.sync_claude_access(conn, session_id).await?;
        self.sync_qwen_access(conn, session_id).await?;
        self.sync_qoder_access(conn, session_id).await?;
        self.sync_hermes_access(conn, session_id).await?;
        self.sync_iflow_access(conn, session_id).await?;
        self.sync_kimi_access(conn, session_id).await?;
        self.sync_codebuddy_access(conn, session_id).await?;
        self.sync_goose_access(conn, session_id).await?;
        self.ensure_vibe_access(session_id)?;
        if self.agent_name == "gemini" {
            let state = self.actor_state.lock();
            let restricted = state.session_capabilities.as_ref().is_some_and(|info| {
                info.session_id == session_id
                    && crate::access_policy::gemini::restricted_session(
                        info.modes.as_ref(),
                        info.config_options.as_deref(),
                    )
            });
            if !restricted {
                return Err(AcpError::Prompt("Cannot confirm restricted Gemini permissions; native revocation is unsupported, restore default mode before prompting".into()));
            }
        }
        Ok(())
    }

    async fn guard_codex_mode(&self, session_id: &str, mode_id: &str) -> Result<(), AcpError> {
        if self.agent_name != "codex" {
            return Ok(());
        }
        self.actor_state.lock().codex_confirmed_session = None;
        if (mode_id == crate::access_policy::codex::FULL_MODE
            || (self.desktop_workspace.is_some()
                && mode_id != crate::access_policy::codex::RESTRICTED_MODE))
            && !(self.full_access && self.permission_mode == PermissionMode::ApproveAll)
        {
            return Err(AcpError::Prompt(
                "Codex native write modes require the current host grant; host deny cannot be overridden"
                    .into(),
            ));
        }
        if self.has_active_prompt() {
            self.cancel(session_id).await?;
            return Err(AcpError::Prompt("Codex mode changes cannot revoke an active turn; cancellation requested, wait for completion before retrying".into()));
        }
        Ok(())
    }

    pub(super) async fn sync_codex_access(
        &self,
        conn: &acp::ClientSideConnection,
        session_id: &str,
    ) -> Result<(), AcpError> {
        use crate::access_policy::codex::{FULL_MODE, RESTRICTED_MODE, advertises_mode};
        let capabilities = {
            let mut state = self.actor_state.lock();
            if !state.codex_runtime_verified {
                if self.agent_name == "codex"
                    && self.desktop_workspace.is_some()
                    && !self.full_access
                    && self.non_interactive_permissions
                        == Some(acp_types::NonInteractivePermissionPolicy::Deny)
                {
                    return Err(AcpError::Prompt(
                        "Cannot confirm read-only access for this Codex runtime".into(),
                    ));
                }
                let elevated = state.session_capabilities.as_ref().is_some_and(|info| {
                    let config =
                        crate::access_policy::codex::current_mode(info.config_options.as_deref());
                    let legacy = info.modes.as_ref().map(|modes| modes.current_mode_id.0.as_ref());
                    info.session_id == session_id
                        && [config, legacy].into_iter().flatten().any(|mode| {
                            mode == FULL_MODE
                                || (self.desktop_workspace.is_some() && mode != RESTRICTED_MODE)
                        })
                });
                if self.agent_name == "codex"
                    && elevated
                    && !(self.full_access && self.permission_mode == PermissionMode::ApproveAll)
                {
                    state.codex_confirmed_session = None;
                    state
                        .pending_controls
                        .insert((session_id.into(), "mode".into()), RESTRICTED_MODE.into());
                    return Err(AcpError::Prompt("Cannot revoke native write access from an unverified Codex runtime; use a reviewed runtime before prompting".into()));
                }
                return Ok(());
            }
            state.codex_confirmed_session = None;
            state.session_capabilities.clone().filter(|info| info.session_id == session_id)
        };
        let desired = if self.full_access && self.permission_mode == PermissionMode::ApproveAll {
            FULL_MODE
        } else if self.desktop_workspace.is_some() {
            RESTRICTED_MODE
        } else {
            crate::access_policy::codex::current_mode(
                capabilities.as_ref().and_then(|info| info.config_options.as_deref()),
            )
            .filter(|mode| matches!(*mode, "read-only" | "workspace-write" | "agent"))
            .unwrap_or(RESTRICTED_MODE)
        };
        if !advertises_mode(
            capabilities.as_ref().and_then(|info| info.config_options.as_deref()),
            desired,
        ) {
            self.actor_state
                .lock()
                .pending_controls
                .insert((session_id.into(), "mode".into()), desired.into());
            return Err(AcpError::Prompt("Verified Codex runtime did not advertise its required permission control; refusing to prompt".into()));
        }
        self.confirmed_config_control(conn, session_id, "mode", desired).await?;
        if desired == FULL_MODE {
            self.actor_state.lock().codex_confirmed_session = Some(session_id.into());
        }
        Ok(())
    }
    pub(super) async fn sync_claude_access(
        &self,
        conn: &acp::ClientSideConnection,
        session_id: &str,
    ) -> Result<(), AcpError> {
        use crate::access_policy::claude::{
            ACCEPT_EDITS_MODE, AUTO_MODE, FULL_MODE, RESTRICTED_MODE, advertises_mode,
            current_mode, desktop_restricted_mode,
        };
        let capabilities = {
            let mut state = self.actor_state.lock();
            if !state.claude_runtime_verified {
                let info = state
                    .session_capabilities
                    .as_ref()
                    .filter(|info| info.session_id == session_id);
                let config = current_mode(info.and_then(|info| info.config_options.as_deref()));
                let legacy = info
                    .and_then(|info| info.modes.as_ref())
                    .map(|modes| modes.current_mode_id.0.as_ref());
                let modes = [config, legacy];
                let unsafe_mode = if self.desktop_workspace.is_some() {
                    (config.is_none() && legacy.is_none())
                        || modes.into_iter().flatten().any(|mode| !desktop_restricted_mode(mode))
                } else {
                    modes.into_iter().flatten().any(|mode| {
                        mode == FULL_MODE
                            || (mode == AUTO_MODE
                                && managed_claude_settings(&self.config).is_some())
                    })
                };
                if self.agent_name == "claude"
                    && unsafe_mode
                    && !(self.full_access && self.permission_mode == PermissionMode::ApproveAll)
                {
                    state.claude_confirmed_session = None;
                    state
                        .pending_controls
                        .insert((session_id.into(), "mode".into()), RESTRICTED_MODE.into());
                    return Err(AcpError::Prompt("Cannot confirm restricted permissions for an unverified Claude runtime; use a reviewed runtime before prompting".into()));
                }
                return Ok(());
            }
            state.claude_confirmed_session = None;
            state.session_capabilities.clone().filter(|info| info.session_id == session_id)
        };
        if crate::access_policy::claude::current_mode(
            capabilities.as_ref().and_then(|info| info.config_options.as_deref()),
        ) == Some("plan")
        {
            if self.full_access && self.permission_mode == PermissionMode::ApproveAll {
                self.actor_state
                    .lock()
                    .pending_controls
                    .insert((session_id.into(), "mode".into()), FULL_MODE.into());
                return Err(AcpError::Prompt("Claude full access cannot replace plan mode; explicitly leave planning before retrying".into()));
            }
            return Ok(());
        }
        let desired = if self.full_access && self.permission_mode == PermissionMode::ApproveAll {
            FULL_MODE
        } else if self.desktop_workspace.is_some() {
            RESTRICTED_MODE
        } else {
            crate::access_policy::claude::current_mode(
                capabilities.as_ref().and_then(|info| info.config_options.as_deref()),
            )
            .filter(|mode| matches!(*mode, RESTRICTED_MODE | ACCEPT_EDITS_MODE))
            .unwrap_or(RESTRICTED_MODE)
        };
        if !advertises_mode(
            capabilities.as_ref().and_then(|info| info.config_options.as_deref()),
            desired,
        ) {
            self.actor_state
                .lock()
                .pending_controls
                .insert((session_id.into(), "mode".into()), desired.into());
            return Err(AcpError::Prompt("Verified Claude runtime did not advertise its required permission control; refusing to prompt".into()));
        }
        self.confirmed_config_control(conn, session_id, "mode", desired).await?;
        if desired == FULL_MODE {
            self.actor_state.lock().claude_confirmed_session = Some(session_id.into());
        }
        Ok(())
    }
    pub(super) async fn sync_qwen_access(
        &self,
        conn: &acp::ClientSideConnection,
        session_id: &str,
    ) -> Result<(), AcpError> {
        use crate::access_policy::qwen::{FULL_MODE, RESTRICTED_MODE, advertises_mode};
        let capabilities = {
            let mut state = self.actor_state.lock();
            if !state.qwen_runtime_verified {
                let elevated = state.session_capabilities.as_ref().is_some_and(|info| {
                    info.session_id == session_id
                        && (crate::access_policy::qwen::current_mode(
                            info.config_options.as_deref(),
                        ) == Some(FULL_MODE)
                            || info
                                .modes
                                .as_ref()
                                .is_some_and(|modes| modes.current_mode_id.0.as_ref() == FULL_MODE))
                });
                if self.agent_name == "qwen" && elevated {
                    state.qwen_confirmed_session = None;
                    state
                        .pending_controls
                        .insert((session_id.into(), "mode".into()), RESTRICTED_MODE.into());
                    return Err(AcpError::Prompt("Cannot revoke full access from an unverified Qwen runtime; use a reviewed runtime before prompting".into()));
                }
                return Ok(());
            }
            state.qwen_confirmed_session = None;
            state.session_capabilities.clone().filter(|info| info.session_id == session_id)
        };
        if crate::access_policy::qwen::current_mode(
            capabilities.as_ref().and_then(|info| info.config_options.as_deref()),
        ) == Some("plan")
        {
            if self.full_access && self.permission_mode == PermissionMode::ApproveAll {
                self.actor_state
                    .lock()
                    .pending_controls
                    .insert((session_id.into(), "mode".into()), FULL_MODE.into());
                return Err(AcpError::Prompt("Qwen full access cannot replace plan mode; explicitly leave planning before retrying".into()));
            }
            return Ok(());
        }
        let desired = if self.full_access && self.permission_mode == PermissionMode::ApproveAll {
            FULL_MODE
        } else {
            RESTRICTED_MODE
        };
        if !advertises_mode(
            capabilities.as_ref().and_then(|info| info.config_options.as_deref()),
            desired,
        ) {
            self.actor_state
                .lock()
                .pending_controls
                .insert((session_id.into(), "mode".into()), desired.into());
            return Err(AcpError::Prompt("Verified Qwen runtime did not advertise its required permission control; refusing to prompt".into()));
        }
        let response = self.confirmed_config_control(conn, session_id, "mode", desired).await?;
        let previous_model = capabilities
            .as_ref()
            .and_then(|info| info.config_options.as_ref())
            .and_then(|options| options.iter().find(|option| option.id.0.as_ref() == "model"));
        let current_model =
            response.config_options.iter().find(|option| option.id.0.as_ref() == "model");
        if previous_model != current_model {
            self.actor_state
                .lock()
                .pending_controls
                .insert((session_id.into(), "mode".into()), desired.into());
            return Err(AcpError::Prompt(
                "Qwen permission control changed model configuration; refusing to prompt".into(),
            ));
        }
        if desired == FULL_MODE {
            self.actor_state.lock().qwen_confirmed_session = Some(session_id.into());
        }
        Ok(())
    }
}
