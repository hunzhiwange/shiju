use super::*;

impl AcpClient {
    #[cfg(all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    pub fn with_sigit_skill_snapshot(
        mut self,
        snapshot: Arc<dyn crate::SigitSkillSnapshot>,
    ) -> Self {
        self.skill_mounts = None;
        self.skill_mount_lease = None;
        self.sigit_skill = Some(Arc::new(super::sigit_skill::SkillAccess::new(snapshot)));
        self
    }

    pub fn with_kilocode_sandbox(mut self, sandbox: Option<super::KilocodeSandbox>) -> Self {
        self.kilocode_sandbox = sandbox;
        self
    }

    pub fn with_vtcode_linux_sandbox(mut self, sandbox: Option<super::VtcodeLinuxSandbox>) -> Self {
        self.vtcode_linux_sandbox = sandbox;
        self
    }

    pub fn with_openclaw_sandbox(mut self, sandbox: Option<super::OpenClawSandbox>) -> Self {
        self.openclaw_sandbox = sandbox;
        self
    }

    pub fn with_opencode_sandbox(mut self, sandbox: Option<super::OpenCodeSandbox>) -> Self {
        self.opencode_sandbox = sandbox;
        self
    }

    pub fn with_auggie_sandbox(mut self, sandbox: Option<super::AuggieSandbox>) -> Self {
        self.auggie_sandbox = sandbox;
        self
    }

    pub fn with_droid_sandbox(mut self, sandbox: Option<super::DroidSandbox>) -> Self {
        self.droid_sandbox = sandbox;
        self
    }

    pub fn with_hermes_sandbox(mut self, sandbox: Option<super::HermesSandbox>) -> Self {
        self.hermes_sandbox = sandbox;
        self
    }

    pub fn with_managed_mcp_approval(mut self, approval: Option<crate::ManagedMcpApproval>) -> Self {
        self.managed_mcp_approval = approval;
        self
    }

    pub fn with_desktop_workspace(mut self, workspace: Option<PathBuf>) -> Self {
        if workspace.is_some()
            && let Some(target) = crate::agent_registry::desktop_permission_agent(&self.agent_name)
        {
            self.agent_name = target.into();
        }
        self.desktop_workspace = workspace;
        self
    }

    pub fn with_permission_confirmation(
        mut self,
        confirmation: crate::PermissionConfirmation,
    ) -> Self {
        self.permission_confirmation = Some(confirmation);
        self
    }

    pub fn new(agent_name: impl Into<String>, config: AcpAgentConfig) -> Self {
        Self {
            harn_linux: Arc::default(),
            stakpak_windows: Arc::default(),
            mimo_windows: Arc::default(),
            omp_windows: Arc::default(),
            auggie_sandbox: None,
            hermes_sandbox: None,
            droid_sandbox: None,
            kilocode_sandbox: None,
            opencode_sandbox: None,
            openclaw_sandbox: None,
            vtcode_linux_sandbox: None,
            agent_name: agent_name.into(),
            config,
            client_name: "vibewindow-acp-client".to_string(),
            client_version: product_version::VERSION.to_string(),
            mcp_servers: Vec::new(),
            workflow_mcp: None,
            permission_mode: PermissionMode::ApproveAll,
            full_access: false,
            non_interactive_permissions: None,
            permission_confirmation: None,
            managed_mcp_approval: None,
            desktop_workspace: None,
            auth_credentials: HashMap::new(),
            auth_policy: AuthPolicy::Skip,
            session_options: None,
            claude_settings: Default::default(),
            skill_mounts: None,
            skill_mount_lease: None,
            #[cfg(all(
                target_os = "linux",
                target_env = "gnu",
                any(target_arch = "x86_64", target_arch = "aarch64")
            ))]
            sigit_skill: None,
            verbose: false,
            on_acp_message: None,
            on_acp_output_message: None,
            on_session_update: None,
            on_client_operation: None,
            permission_stats: Arc::new(Mutex::new(PermissionStats::default())),
            active_prompt: Arc::new(Mutex::new(None)),
            cancelling_session_ids: Arc::new(Mutex::new(HashSet::new())),
            actor_state: Arc::new(Mutex::new(AcpClientActorState::default())),
            actor_idle_timeout: DEFAULT_ACTOR_IDLE_TIMEOUT,
        }
    }

    pub fn with_client_info(
        mut self,
        client_name: impl Into<String>,
        client_version: impl Into<String>,
    ) -> Self {
        self.client_name = client_name.into();
        self.client_version = client_version.into();
        self
    }

    pub fn with_mcp_servers(mut self, mcp_servers: Vec<acp::McpServer>) -> Self {
        self.mcp_servers = mcp_servers;
        self
    }

    pub fn with_workflow_mcp(mut self, server: Option<acp::McpServerHttp>) -> Self {
        self.workflow_mcp = server;
        self
    }

    pub fn with_skill_mounts(
        mut self,
        selection: Option<crate::SessionMountSelection>,
        lease: Option<Arc<dyn super::SkillMountLease>>,
    ) -> Self {
        self.skill_mounts = selection;
        self.skill_mount_lease = lease;
        self
    }

    pub fn with_permission_mode(mut self, permission_mode: PermissionMode) -> Self {
        self.permission_mode = permission_mode;
        self
    }

    pub fn with_full_access(mut self, full_access: bool) -> Self {
        self.full_access = full_access;
        self
    }

    pub fn access_policy(
        &self,
        modes: Option<&acp::SessionModeState>,
        config_options: Option<&[acp::SessionConfigOption]>,
    ) -> crate::AccessPolicy {
        if self.agent_name == "pi" {
            let mut policy =
                crate::AccessPolicy::resolve(self.full_access, self.permission_mode, None, None);
            if self.full_access && self.permission_mode == PermissionMode::ApproveAll {
                policy.support = crate::FullAccessSupport::Partial;
            }
            return policy;
        }
        if matches!(
            self.agent_name.as_str(),
            "opencode"
                | "copilot"
                | "auggie"
                | "goose"
                | "snow"
                | "cursor"
                | "droid"
                | "kilocode"
                | "openclaw"
                | "trae"
        ) {
            return crate::AccessPolicy::resolve(
                self.full_access,
                self.permission_mode,
                None,
                None,
            );
        }
        let mut policy = crate::AccessPolicy::resolve(
            self.full_access,
            self.permission_mode,
            modes,
            config_options,
        );
        if matches!(self.agent_name.as_str(), "kiro" | "hermes" | "iflow")
            && self.full_access
            && self.permission_mode == PermissionMode::ApproveAll
        {
            policy.support = crate::FullAccessSupport::Partial;
            policy.reason = crate::AccessPolicyReason::UnverifiedControls;
            return policy;
        }
        if self.agent_name == "qoder"
            && self.full_access
            && self.permission_mode == PermissionMode::ApproveAll
            && crate::access_policy::qoder::current_mode(config_options)
                == Some(crate::access_policy::qoder::FULL_MODE)
        {
            policy.support = crate::FullAccessSupport::Partial;
            policy.reason = crate::AccessPolicyReason::UnverifiedControls;
            return policy;
        }
        if self.agent_name == "codebuddy"
            && self.full_access
            && self.permission_mode == PermissionMode::ApproveAll
            && crate::access_policy::codebuddy::current_mode(config_options)
                == Some(crate::access_policy::codebuddy::FULL_MODE)
        {
            policy.support = crate::FullAccessSupport::Partial;
            policy.reason = crate::AccessPolicyReason::UnverifiedControls;
            return policy;
        }
        if self.agent_name == "kimi"
            && self.full_access
            && self.permission_mode == PermissionMode::ApproveAll
            && crate::access_policy::kimi::current_mode(config_options)
                == Some(crate::access_policy::kimi::FULL_MODE)
        {
            policy.support = crate::FullAccessSupport::Partial;
            policy.reason = crate::AccessPolicyReason::UnverifiedControls;
            return policy;
        }
        if !matches!(self.agent_name.as_str(), "codex" | "claude" | "qwen")
            || !self.full_access
            || self.permission_mode != PermissionMode::ApproveAll
        {
            return policy;
        }
        let state = self.actor_state.lock();
        if self.agent_name == "claude" {
            if state.claude_runtime_verified
                && state.session_capabilities.as_ref().is_some_and(|info| {
                    state.claude_confirmed_session.as_deref() == Some(info.session_id.as_str())
                        && info.config_options.as_deref() == config_options
                        && crate::access_policy::claude::current_mode(config_options)
                            == Some(crate::access_policy::claude::FULL_MODE)
                })
            {
                policy.support = crate::FullAccessSupport::Native;
                policy.reason = crate::AccessPolicyReason::VerifiedNativeControl;
            }
            return policy;
        }
        if self.agent_name == "qwen" {
            if state.qwen_runtime_verified
                && state.session_capabilities.as_ref().is_some_and(|info| {
                    state.qwen_confirmed_session.as_deref() == Some(info.session_id.as_str())
                        && info.config_options.as_deref() == config_options
                        && crate::access_policy::qwen::current_mode(config_options)
                            == Some(crate::access_policy::qwen::FULL_MODE)
                })
            {
                policy.support = crate::FullAccessSupport::Native;
                policy.reason = crate::AccessPolicyReason::VerifiedNativeControl;
            }
            return policy;
        }
        if state.codex_runtime_verified
            && state.session_capabilities.as_ref().is_some_and(|info| {
                state.codex_confirmed_session.as_deref() == Some(info.session_id.as_str())
                    && info.config_options.as_deref() == config_options
                    && crate::access_policy::codex::current_mode(config_options)
                        == Some(crate::access_policy::codex::FULL_MODE)
            })
        {
            policy.support = crate::FullAccessSupport::Native;
            policy.reason = crate::AccessPolicyReason::VerifiedNativeControl;
        }
        policy
    }

    pub fn with_non_interactive_permissions(
        mut self,
        non_interactive_permissions: Option<NonInteractivePermissionPolicy>,
    ) -> Self {
        self.non_interactive_permissions = non_interactive_permissions;
        self
    }

    pub fn with_session_options(mut self, session_options: Option<AcpSessionOptions>) -> Self {
        self.session_options = session_options;
        self
    }

    pub fn with_auth_credentials(mut self, auth_credentials: HashMap<String, String>) -> Self {
        self.auth_credentials = auth_credentials;
        self
    }

    pub fn with_auth_policy(mut self, auth_policy: AuthPolicy) -> Self {
        self.auth_policy = auth_policy;
        self
    }

    pub fn with_verbose(mut self, verbose: bool) -> Self {
        self.verbose = verbose;
        self
    }

    pub fn with_acp_message_callback(mut self, callback: Option<AcpMessageCallback>) -> Self {
        self.on_acp_message = callback;
        self
    }

    pub fn with_acp_output_message_callback(
        mut self,
        callback: Option<AcpMessageCallback>,
    ) -> Self {
        self.on_acp_output_message = callback;
        self
    }

    pub fn with_session_update_callback(mut self, callback: Option<SessionUpdateCallback>) -> Self {
        self.on_session_update = callback;
        self
    }

    pub fn with_client_operation_callback(
        mut self,
        callback: Option<ClientOperationCallback>,
    ) -> Self {
        self.on_client_operation = callback;
        self
    }

    #[cfg(test)]
    pub(super) fn with_actor_idle_timeout(mut self, actor_idle_timeout: Duration) -> Self {
        self.actor_idle_timeout = actor_idle_timeout;
        self
    }

    pub fn permission_stats(&self) -> PermissionStats {
        self.permission_stats.lock().clone()
    }
}
