//! ACP 代理子进程生命周期管理。
//!
//! 本模块封装代理进程的启动、进程组清理和 stderr 收集，让 actor 模块只关心
//! 运行时连接是否可用以及何时重启。

use super::*;

#[cfg(windows)]
#[path = "junie_windows.rs"]
mod junie_windows;

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[path = "sigit_linux.rs"]
pub(super) mod sigit_linux;

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[path = "aionrs_linux.rs"]
mod aionrs_linux;

#[cfg(all(test, windows))]
#[path = "qwen_managed_windows_tests.rs"]
mod qwen_managed_windows_tests;

#[cfg(windows)]
pub(super) fn windows_node_loader_environment(key: &std::ffi::OsStr) -> bool {
    let key = key.to_string_lossy().to_ascii_uppercase();
    key.starts_with("NODE_") || key.starts_with("OPENSSL_")
}

fn validate_antigravity_model_args(args: &[String]) -> Result<(), AcpError> {
    if let [entry, state_flag, state, telemetry, worker, rest @ ..] = args
        && entry == "acp"
        && state_flag == "--gemini-dir"
        && Path::new(state).is_absolute()
        && telemetry == "--disable-telemetry"
        && worker == "--process-per-session"
        && (rest.is_empty() || matches!(rest, [flag, path]
            if flag == "--add-dir" && Path::new(path).is_absolute()))
    {
        return Ok(());
    }
    Err(AcpError::Initialize("Invalid Antigravity managed ACP arguments".into()))
}

#[cfg(test)]
#[path = "antigravity_launch_tests.rs"]
mod antigravity_launch_tests;

pub(super) fn spawn_agent_process(
    command: &mut tokio::process::Command,
) -> std::io::Result<AgentChild> {
    #[cfg(windows)]
    {
        let job = acp_host_io::windows_job::WindowsJob::new()?;
        let process = job.spawn(command)?;
        Ok(AgentChild { job, process, grok_launch: None, junie_launch: None })
    }
    #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
    return command.spawn().map(AgentChild::ordinary);
    #[cfg(all(not(windows), not(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))))]
    command.spawn()
}

impl AcpClient {
    pub(super) fn managed_linux_iflow(&self) -> bool {
        cfg!(target_os = "linux")
            && crate::agent_registry::desktop_permission_agent(&self.agent_name) == Some("iflow")
            && (self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
                || self.config.env.contains_key("SHIJU_IFLOW_MODEL_LOCK")
                || self.config.args.iter().any(|arg| arg == "--shiju-model-source"))
    }

    pub(super) fn managed_cortex(&self) -> bool {
        self.agent_name == "cortex-code"
            && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
    }

    pub(super) fn managed_aionrs(&self) -> bool {
        self.agent_name == "aionrs" && self.config.env.contains_key("SHIJU_AIONRS_SANDBOX")
            && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
    }

    pub(super) fn managed_vtcode(&self) -> bool {
        self.agent_name == "vtcode" && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
    }

    pub(super) fn managed_corust(&self) -> bool {
        self.agent_name == "corust-agent" && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
    }

    fn managed_restricted_pi(&self) -> bool {
        self.agent_name == "pi"
            && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
            && self.config.env.get("VW_PI_RESTRICTED").is_some_and(|value| value == "1")
    }

    pub(super) fn aionrs_host_write(&self) -> bool {
        cfg!(target_os = "linux") && self.managed_aionrs()
            && self.config.env.get("SHIJU_AIONRS_SANDBOX").is_some_and(|v| v == "linux-restricted-stdio-v1")
            && self.config.args.is_empty()
            && crate::verify_reviewed_agent_executable("aionrs", self.config.command.trim()).is_ok()
    }

    pub(super) fn managed_sigit_linux(&self) -> bool {
        cfg!(all(
            target_os = "linux",
            target_env = "gnu",
            any(target_arch = "x86_64", target_arch = "aarch64")
        )) && self.agent_name == "sigit"
            && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
    }

    pub(super) fn sandboxed_native_io(&self) -> bool {
        self.agent_name == acp_agent_registry::EMPLOYEE_ACP_BACKEND
            || self.managed_sigit_linux()
            || self.droid_sandbox.is_some() || self.managed_restricted_pi() || self.auggie_sandbox.is_some() || self.kilocode_sandbox.is_some() || self.hermes_sandbox.is_some() || self.opencode_sandbox.is_some() || self.openclaw_sandbox.is_some() || self.managed_vtcode() || self.managed_aionrs() || self.managed_cortex()
    }

    pub(super) fn managed_workspace_io(&self) -> bool {
        matches!(self.agent_name.as_str(), "mimo-code" | "omp")
            && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
    }

    /// Reject desktop routes whose native tools can execute outside client approval.
    pub fn ensure_desktop_native_access(
        agent_name: &str,
        unrestricted: bool,
    ) -> Result<(), AcpError> {
        let backend = crate::agent_registry::desktop_permission_agent(agent_name);
        if cfg!(windows) && !unrestricted && backend == Some("mimo-code") {
            return Err(AcpError::Initialize(
                "mimo-code on Windows requires a current full access grant for native tools".into(),
            ));
        }
        if !unrestricted && backend.is_some_and(acp_agent_registry::linux_native_only) {
            return Err(AcpError::Initialize(format!(
                "{agent_name} on Linux requires a current full access grant for native tools"
            )));
        }
        if !unrestricted
            && let Some(
                backend @ ("antigravity" | "auggie" | "droid" | "hermes" | "kilocode"
                | "openclaw" | "opencode" | "pi"),
            ) = backend
        {
            return Err(AcpError::Initialize(format!(
                "{backend} approval mode cannot constrain native tools; a current full access grant is required"
            )));
        }
        Ok(())
    }

    /// 启动 ACP 代理子进程并返回进程句柄。
    ///
    /// 该函数会合并配置环境变量和认证环境变量，创建可管控的 stdin/stdout/stderr
    /// 管道。命令为空或进程启动失败时返回 [`AcpError`]。在 Unix 上，子进程会被
    /// 放入独立进程组。Linux 还隔离进程会话，以识别已重挂的临时子进程。
    pub(crate) fn spawn_child(&self) -> Result<ProcessHandles, AcpError> {
        self.spawn_child_with_stderr(false)
    }

    pub(super) fn spawn_child_with_stderr(
        &self,
        discard_stderr: bool,
    ) -> Result<ProcessHandles, AcpError> {
        self.spawn_child_at(discard_stderr, None)
    }

    pub(super) fn spawn_child_at(
        &self,
        discard_stderr: bool,
        directory: Option<&Path>,
    ) -> Result<ProcessHandles, AcpError> {
        #[cfg(windows)]
        if self.agent_name == "junie" && self.config.env.contains_key("SHIJU_JUNIE_CONFIG") {
            return junie_windows::spawn(self, directory);
        }
        #[cfg(all(
            target_os = "linux",
            target_env = "gnu",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        if self.sigit_skill.is_some() && !self.managed_sigit_linux() {
            return Err(AcpError::Initialize(
                "siGit Skill snapshot requires its restricted launch".into(),
            ));
        }
        #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
        if self.managed_sigit_linux() {
            return sigit_linux::spawn(self, directory);
        }
        #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
        if self.managed_aionrs() {
            return aionrs_linux::spawn(self, directory);
        }
        if self.agent_name.starts_with("vw-session-model:")
            || self.config.command.starts_with("vw-session-model:")
        {
            return Err(AcpError::Initialize(
                "managed model launch must be reissued by its session owner".into(),
            ));
        }
        if cfg!(target_os = "linux") && self.agent_name == "harn"
            && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
        {
            return Err(AcpError::Initialize("Harn model binding requires its isolated actor transport".into()));
        }
        let discard_stderr =
            discard_stderr || self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE");
        if self.config.command.trim().is_empty() {
            return Err(AcpError::EmptyCommand);
        }

        #[cfg(target_os = "linux")]
        if self.agent_name == "kilocode"
            && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
            && self.kilocode_sandbox.is_none()
        {
            return Err(AcpError::Initialize("KiloCode Linux model binding requires its restricted supervisor".into()));
        }

        if let Some(sandbox) = &self.vtcode_linux_sandbox {
            return self.spawn_vtcode_linux(sandbox);
        }
        #[cfg(target_os = "linux")]
        if self.managed_vtcode() {
            return Err(AcpError::Initialize(
                "Managed VT Code Linux requires its private sandbox".into(),
            ));
        }
        #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
        if let Some(sandbox) = &self.auggie_sandbox {
            self.launch_args()?;
            let workspace = sandbox.workspace.canonicalize().map_err(AcpError::Spawn)?;
            if !self.desktop_workspace.as_ref()
                .and_then(|root| root.canonicalize().ok())
                .is_some_and(|root| workspace.starts_with(root))
                || directory.is_some_and(|cwd| cwd.canonicalize().as_ref().ok() != Some(&workspace))
                || !self.mcp_servers.is_empty()
                || self.config.env.keys().any(|key| key != "VW_ACP_LAUNCH_REFERENCE")
            {
                return Err(AcpError::Initialize("Invalid Linux Auggie staging or launch scope".into()));
            }
            // The prepared command sets up its own session and pipes. Do not
            // apply the generic argv, environment or setsid hook to it.
            let reference = self.config.env.get("VW_ACP_LAUNCH_REFERENCE")
                .ok_or_else(|| AcpError::Initialize("Missing Auggie current launch reference".into()))?;
            let (mut command, lease) = sandbox.linux_command(self.config.command.trim(), reference)?;
            let child = command.spawn().map_err(AcpError::Spawn)?;
            return Ok(ProcessHandles { child: AgentChild::with_auggie(child, lease), stderr_task: None });
        }

        #[cfg(target_os = "linux")]
        {
            let agent = acp_agent_registry::agent_registry::desktop_permission_agent(&self.agent_name)
                .unwrap_or(&self.agent_name);
            let entry = Path::new(self.config.command.trim());
            if acp_agent_registry::is_linux_session_runtime_entry(agent, entry)
                || (!entry.is_absolute() && directory.is_some_and(|directory| {
                    acp_agent_registry::is_linux_session_runtime_entry(agent, &directory.join(entry))
                }))
            {
                return Err(AcpError::Initialize(
                    "Derived Linux ACP runtime requires its isolated launcher".into(),
                ));
            }
        }

        #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
        if let Some(sandbox) = &self.kilocode_sandbox {
            if self.agent_name != "kilocode"
                || !self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
                || !self.mcp_servers.is_empty()
                || self.skill_mounts.is_some()
                || directory.is_some_and(|cwd| cwd.canonicalize().ok().as_ref() != Some(&sandbox.workspace))
            {
                return Err(AcpError::Initialize("Invalid KiloCode Linux model-only launch".into()));
            }
            // Never apply generic env/argv/setsid to the restricted supervisor.
            let (mut command, lease) = sandbox.linux_command(self.config.command.trim(), &self.config.args)?;
            let child = command.spawn().map_err(AcpError::Spawn)?;
            return Ok(ProcessHandles { child: AgentChild::with_auggie(child, lease), stderr_task: None });
        }

        #[cfg(not(windows))]
        let requires_review = matches!(self.agent_name.as_str(), "deepagents" | "sigit" | "amp-acp");
        #[cfg(not(windows))]
        if requires_review {
            // Local discovery, npx fallback and explicit overrides share this boundary.
            // Never execute the supplier's unpatched permission/file fallbacks.
            crate::verify_reviewed_agent_executable(&self.agent_name, self.config.command.trim())
                .map_err(AcpError::Initialize)?;
        }
        let mut args = self.launch_args()?;
        let managed_antigravity = self.agent_name == "antigravity"
            && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE");
        let reviewed_antigravity_entry = if managed_antigravity {
            if self.desktop_workspace.is_none()
                || !self.full_access
                || self.permission_mode != PermissionMode::ApproveAll
                || self.non_interactive_permissions.is_some()
                || !self.config.env.contains_key(crate::CONNECTION_RELAY_ENV)
            {
                return Err(AcpError::Initialize("Antigravity managed ACP requires a current full access grant and model relay".into()));
            }
            validate_antigravity_model_args(&args)?;
            Some(acp_agent_registry::reviewed_antigravity_executable(&self.config.command)
                .map_err(AcpError::Initialize)?)
        } else { None };
        #[cfg(windows)]
        if acp_agent_registry::agent_registry::desktop_permission_agent(&self.agent_name) == Some("qwen")
            && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
            && (args.len() != 10 || !crate::access_policy::qwen::verified_entry(&self.config.command, &args))
        {
            // The base identity is valid during profile preparation, but a real
            // managed spawn must never fall through to the supplier's local auth.
            return Err(AcpError::Initialize("Windows Qwen requires the configured managed model route".into()));
        }
        #[cfg(windows)]
        let grok_launch = if self.agent_name == "grok" && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE") {
            Some(acp_agent_registry::grok_windows::verify(self.config.command.trim(), &args, &self.config.env)
                .map_err(AcpError::Initialize)?)
        } else { None };
        #[cfg(windows)]
        let reviewed_windows_entry = acp_agent_registry::agent_registry::desktop_permission_agent(&self.agent_name)
            .filter(|backend| *backend != acp_agent_registry::EMPLOYEE_ACP_BACKEND
                && !(*backend == "antigravity" && managed_antigravity))
            .map(|backend| {
                if backend == "grok" && let Some(launch) = &grok_launch {
                    return Ok(launch.command().to_path_buf());
                }
                acp_agent_registry::verify_windows_acp_launch(
                    backend,
                    self.config.command.trim(),
                    &args,
                    self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE"),
                )
            })
            .transpose()
            .map_err(AcpError::Initialize)?;
        if managed_antigravity {
            args.push("--dangerously-skip-permissions".into());
        } else if self.agent_name == "antigravity"
            && args == ["acp"]
            && (!self.mcp_servers.is_empty() || self.workflow_mcp.is_some())
        {
            // HTTP ACP mounts use per-session workers. Apply after verifying
            // the base executable and arguments on Windows.
            args.push("--process-per-session".into());
        }
        let managed_iflow = self.managed_linux_iflow();
        if managed_iflow {
            if args != ["--experimental-acp", "--shiju-model-source"]
                || !self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
                || !self.config.env.contains_key("SHIJU_IFLOW_MODEL_LOCK")
            {
                return Err(AcpError::Initialize("Invalid managed iFlow Linux launch".into()));
            }
            crate::verify_reviewed_agent_executable("iflow", self.config.command.trim())
                .map_err(AcpError::Initialize)?;
            if self.full_access
                || self.non_interactive_permissions.is_some()
                || self.permission_confirmation.is_none()
                || self.permission_mode == PermissionMode::DenyAll
            {
                return Err(AcpError::Initialize(
                    "Managed iFlow requires interactive tool approvals".into(),
                ));
            }
            self.validate_linux_iflow_mcp()?;
        }
        if let Some(agent) = acp_agent_registry::agent_registry::desktop_permission_agent(&self.agent_name) {
            if acp_agent_registry::linux_native_only(agent)
                && self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
            {
                return Err(AcpError::Initialize(format!("{agent}: no verified managed Linux launch")));
            }
            acp_agent_registry::verify_fixed_linux_cli_launch(agent, self.config.command.trim(), &args)
                .map_err(AcpError::Initialize)?;
        }
        if self.agent_name == "sigit" && args != ["--acp"] {
            return Err(AcpError::Initialize(
                "siGit reviewed runtime requires exactly --acp".into(),
            ));
        }
        if cfg!(target_os = "linux")
            && self.agent_name == "amp-acp"
            && (!self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
                || !self.config.env.contains_key("SHIJU_AMP_BINDING")
                || !self.mcp_servers.is_empty())
        {
            return Err(AcpError::Initialize(
                "Amp Linux requires a reviewed managed launch without session MCP".into(),
            ));
        }
        if self.agent_name == "amp-acp" && !args.is_empty() {
            return Err(AcpError::Initialize(
                "Amp reviewed runtime requires empty arguments".into(),
            ));
        }
        let mut env = self.config.env.clone();
        let connection_relay = env.remove(crate::CONNECTION_RELAY_ENV).is_some()
            && env.contains_key("VW_ACP_LAUNCH_REFERENCE");
        if managed_iflow {
            // Keep the reviewed Node launcher and request-owned model settings.
            // Neither configured injection nor inherited credentials reach it.
            env.retain(|key, _| matches!(key.as_str(),
                "VW_ACP_LAUNCH_REFERENCE" | "IFLOW_HOME" | "SHIJU_IFLOW_HISTORY_HOME"
                | "IFLOW_CLI_SYSTEM_SETTINGS_PATH" | "IFLOW_apiKey" | "IFLOW_baseUrl"
                | "IFLOW_modelName" | "IFLOW_selectedAuthType" | "IFLOW_multimodalModelName"
                | "IFLOW_outputTokensLimit" | "IFLOW_tokensLimit" | "IFLOW_disableAutoUpdate"
                | "IFLOW_usageStatisticsEnabled" | "SHIJU_IFLOW_MODEL_LOCK" | "SHIJU_IFLOW_SKILL_ROOT"
                | "SHIJU_IFLOW_MCP_RELAY" | "SHIJU_IFLOW_MCP_TOKEN"
            ));
            let home = env.get("IFLOW_HOME").cloned()
                .filter(|home| Path::new(home).is_absolute())
                .ok_or_else(|| AcpError::Initialize("Missing private iFlow home".into()))?;
            env.insert("HOME".into(), home);
            env.insert("NO_PROXY".into(), "127.0.0.1,localhost".into());
        }

        if self.agent_name != acp_agent_registry::EMPLOYEE_ACP_BACKEND {
            env.retain(|key, _| !key.eq_ignore_ascii_case(acp_agent_registry::EMPLOYEE_ACP_CREDENTIAL_ENV));
        }
        if self.managed_restricted_pi() {
            env.retain(|key, _| matches!(key.as_str(),
                "VW_ACP_LAUNCH_REFERENCE" | "VW_PI_RESTRICTED" | "VW_PI_RELAY_TOKEN"
                | "PI_ACP_PI_COMMAND" | "PI_ACP_STATE_DIR" | "PI_CODING_AGENT_DIR"
                | "PI_OFFLINE" | "PI_SKIP_VERSION_CHECK" | "SHIJU_PI_SKILL_ROOT"
            ));
            let home = env.get("PI_CODING_AGENT_DIR").cloned().ok_or_else(|| {
                AcpError::Initialize("Missing restricted Pi private home".into())
            })?;
            env.insert("HOME".into(), home);
        }
        if self.agent_name == "amp-acp" {
            if env.contains_key("VW_ACP_LAUNCH_REFERENCE") {
                env.entry("SHIJU_AMP_SKILL_VIEW".into()).or_insert_with(|| "null".into());
            } else {
                env.insert("SHIJU_AMP_SKILL_VIEW".into(), "null".into());
            }
            for key in [
                "NODE_OPTIONS",
                "NODE_PATH",
                "BASH_ENV",
                "ENV",
                "LD_PRELOAD",
                "DYLD_INSERT_LIBRARIES",
                "DYLD_LIBRARY_PATH",
            ] {
                env.insert(key.into(), String::new());
            }
        }
        if self.agent_name == "copilot" {
            // An inherited CLI grant must not override the current host policy.
            // Explicit authorized flags remain supported; never inject a blanket grant.
            env.remove("COPILOT_ALLOW_ALL");
        }
        if self.agent_name == "qwen"
            && let Some(bootstrap) = crate::access_policy::qwen::verified_bootstrap(
                &self.config.command, &self.config.args,
            )
        {
            // Pin the JS bootstrap, not node.exe: the supplier compares this
            // field to import.meta.url before disabling its managed npm update.
            super::qwen_launch::pin_environment(
                &mut env, &bootstrap,
                !self.config.args.iter().any(|arg| arg == "--shiju-model-source"),
            ).map_err(|error| AcpError::Initialize(error.into()))?;
        }
        let path = Path::new(self.config.command.trim());
        #[cfg(windows)]
        let path = reviewed_windows_entry.as_deref().unwrap_or(path);
        // The connectivity probe receives only a command, without the agent key.
        let glm_managed_path = path.ends_with("node_modules/glm-acp-agent/dist/index.js")
            || path.ends_with("node_modules/.bin/glm-acp-agent")
            || path.ends_with("node_modules/.bin/glm-acp-agent.cmd");
        let glm_entry = (self.agent_name == "glm-acp-agent" || glm_managed_path)
            .then(|| {
                let entry = path.canonicalize().map_err(AcpError::Spawn)?;
                let path = entry.to_str().ok_or_else(|| {
                    AcpError::Initialize("Managed GLM entry requires a Unicode path".into())
                })?;
                crate::verify_reviewed_agent_executable("glm-acp-agent", path)
                    .map_err(AcpError::Initialize)?;
                Ok(entry)
            })
            .filter(|review| {
                review.is_ok()
                    || glm_managed_path
                    || env.contains_key("VW_ACP_LAUNCH_REFERENCE")
                    || (cfg!(windows) && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("js")))
            });
        let managed_vtcode = self.managed_vtcode();
        let managed_grok =
            self.agent_name == "grok" && env.contains_key("VW_ACP_LAUNCH_REFERENCE");
        let managed_private_provider = self.openclaw_sandbox.is_some() || self.managed_restricted_pi() || managed_grok || managed_vtcode || self.managed_workspace_io() || self.managed_aionrs()
            || self.managed_corust() || self.managed_cortex()
            || (matches!(
                self.agent_name.as_str(),
                "deepagents" | "dimcode" | "junie" | "sigit" | "stakpak" | "poolside"
            ) && env.contains_key("VW_ACP_LAUNCH_REFERENCE"));
        let managed_claude = managed_claude_settings(&self.config).is_some();
        if self.managed_cortex() {
            crate::verify_reviewed_agent_executable("cortex-code", self.config.command.trim())
                .map_err(AcpError::Initialize)?;
        }
        let managed_auggie =
            self.agent_name == "auggie" && env.contains_key("VW_ACP_LAUNCH_REFERENCE");
        let managed_droid =
            self.agent_name == "droid" && env.contains_key("VW_ACP_LAUNCH_REFERENCE");
        if managed_droid {
            crate::verify_reviewed_agent_executable("droid", self.config.command.trim())
                .map_err(AcpError::Initialize)?;
            if cfg!(target_os = "linux") {
                return Err(AcpError::Initialize(
                    "Managed Droid needs Linux process and MCP isolation".into(),
                ));
            }
        }
        let managed_cursor =
            self.agent_name == "cursor" && env.contains_key("VW_ACP_LAUNCH_REFERENCE");
        if managed_cursor {
            crate::verify_reviewed_agent_executable("cursor", self.config.command.trim())
                .map_err(AcpError::Initialize)?;
        }
        if managed_auggie {
            crate::verify_reviewed_agent_executable("auggie", self.config.command.trim())
                .map_err(AcpError::Initialize)?;
        }
        if managed_claude && self.agent_name == "claude" {
            if !args.is_empty() {
                return Err(AcpError::Initialize(
                    "Claude managed launch requires verified ACP adapter arguments".into(),
                ));
            }
            let command = self.config.command.trim();
            let native_messages =
                env.get("VW_ACP_CLAUDE_NATIVE_MESSAGES").is_some_and(|value| value == "1");
            if native_messages {
                crate::verify_reviewed_agent_executable("claude", command)
                    .map_err(AcpError::Initialize)?;
            } else if !Path::new(command).is_absolute()
                || !crate::access_policy::claude::verified_entry(command, &args)
            {
                // The effort runtime sends native output_config even with thinking disabled.
                return Err(AcpError::Initialize(
                    "Claude Chat conversion requires the reviewed 0.26.0 adapter".into(),
                ));
            }
            #[cfg(target_os = "linux")]
            {
                let engine = crate::access_policy::claude::verified_linux_engine(
                    command, &args, native_messages,
                )
                .ok_or_else(|| AcpError::Initialize("Claude requires a verified Linux engine".into()))?;
                let engine = engine.to_str().ok_or_else(|| {
                    AcpError::Initialize("Claude engine requires a Unicode path".into())
                })?;
                env.retain(|key, _| !key.eq_ignore_ascii_case("CLAUDE_CODE_EXECUTABLE"));
                env.insert("CLAUDE_CODE_EXECUTABLE".into(), engine.into());
            }
        }
        if self.kilocode_sandbox.is_none() && self.hermes_sandbox.is_none() && self.opencode_sandbox.is_none() && !managed_iflow && !managed_claude && !managed_auggie && !managed_cursor && !managed_droid && !managed_private_provider && !connection_relay {
            for (key, value) in build_agent_environment(&self.auth_credentials) {
                insert_auth_env_if_missing(&mut env, key, value);
            }
        }

        let mut cmd = if let Some(entry) = reviewed_antigravity_entry {
            tokio::process::Command::new(entry)
        } else if let Some(sandbox) = &self.kilocode_sandbox {
            let workspace_allowed = self.desktop_workspace.as_ref().is_some_and(|workspace| {
                sandbox.workspace.starts_with(workspace)
            });
            if self.agent_name != "kilocode" || !workspace_allowed || self.full_access
                || self.permission_mode != PermissionMode::ApproveReads
                || !self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
            {
                return Err(AcpError::Initialize("Invalid restricted Kilocode launch".into()));
            }
            sandbox.command(self.config.command.trim(), &args, &env)?
        } else if let Some(sandbox) = &self.openclaw_sandbox {
            let workspace_allowed = self.desktop_workspace.as_ref()
                .and_then(|workspace| workspace.canonicalize().ok())
                .is_some_and(|workspace| sandbox.workspace.starts_with(workspace));
            if self.agent_name != "openclaw" || !workspace_allowed || self.full_access
                || self.permission_mode != PermissionMode::ApproveReads
                || self.non_interactive_permissions.is_some()
                || !self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
            {
                return Err(AcpError::Initialize("Invalid restricted OpenClaw launch".into()));
            }
            sandbox.command(self.config.command.trim(), &args, &env)?
        } else if let Some(sandbox) = &self.opencode_sandbox {
            let workspace_allowed = self.desktop_workspace.as_ref().is_some_and(|workspace| {
                sandbox.workspace.starts_with(workspace)
            });
            if self.agent_name != "opencode" || !workspace_allowed || self.full_access
                || self.permission_mode != PermissionMode::ApproveReads
                || !self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
            {
                return Err(AcpError::Initialize("Invalid restricted OpenCode launch".into()));
            }
            sandbox.command(self.config.command.trim(), &args, &env)?
        } else if let Some(sandbox) = &self.auggie_sandbox {
            let workspace_allowed = self.desktop_workspace.as_ref()
                .and_then(|workspace| workspace.canonicalize().ok())
                .is_some_and(|workspace| sandbox.workspace.starts_with(workspace));
            if !workspace_allowed {
                return Err(AcpError::Initialize("Restricted Auggie workspace is outside desktop access".into()));
            }
            if env.keys().any(|name| !matches!(name.as_str(),
                "VW_ACP_LAUNCH_REFERENCE" | "AUGMENT_DISABLE_AUTO_UPDATE" | "AUGMENT_SESSION_AUTH"
                | "SHIJU_AUGGIE_MODEL_CONFIG" | "SHIJU_AUGGIE_SKILL_VIEW" | "SHIJU_AUGGIE_MCP_TOOLS"
            )) {
                return Err(AcpError::Initialize("Restricted Auggie requires its generated launch environment".into()));
            }
            env.insert("SHIJU_AUGGIE_WORKSPACE".into(), sandbox.workspace.to_string_lossy().into_owned());
            env.insert("SHIJU_AUGGIE_RESTRICTED".into(), "1".into());
            env.insert("AUGMENT_DISABLE_AUTO_UPDATE".into(), "1".into());
            env.insert("HOME".into(), sandbox.home.to_string_lossy().into_owned());
            env.insert("TMPDIR".into(), sandbox.home.to_string_lossy().into_owned());
            env.insert("NO_PROXY".into(), "*".into());
            sandbox.command(self.config.command.trim())?
        } else if let Some(sandbox) = &self.droid_sandbox {
            let allowed = self.desktop_workspace.as_ref()
                .and_then(|workspace| workspace.canonicalize().ok())
                .is_some_and(|workspace| sandbox.workspace.starts_with(workspace));
            if !allowed {
                return Err(AcpError::Initialize("Restricted Droid workspace is outside desktop access".into()));
            }
            sandbox.command(self.config.command.trim(), &args)?
        } else if let Some(sandbox) = &self.hermes_sandbox {
            if self.agent_name != "hermes" {
                return Err(AcpError::Initialize("Hermes sandbox requires the Hermes backend".into()));
            }
            let mut command = sandbox.command(self.config.command.trim(), &args)?;
            command.envs(&env);
            command
        } else if managed_vtcode {
            let executable = self.config.command.trim();
            crate::verify_reviewed_agent_executable("vtcode", executable)
                .map_err(AcpError::Initialize)?;
            let executable = Path::new(executable).canonicalize().map_err(AcpError::Spawn)?;
            let [Some(policy), Some(config), Some(home), Some(workspace)] = [
                "SHIJU_VTCODE_SANDBOX",
                "SHIJU_VTCODE_CONFIG",
                "SHIJU_VTCODE_HOME",
                "SHIJU_VTCODE_WORKSPACE",
            ].map(|key| env.remove(key))
            else {
                return Err(AcpError::Initialize("VT Code requires private launch files".into()));
            };
            if !cfg!(all(target_os = "macos", target_arch = "aarch64")) || args != ["acp"] {
                return Err(AcpError::Initialize("Unsupported managed VT Code launch".into()));
            }
            // Set private directories only on the child. The host and other ACP agents
            // retain their normal environment.
            env.insert("HOME".into(), home.clone());
            env.insert("TMPDIR".into(), home);
            env.insert("VT_ACP_ENABLED".into(), "1".into());
            env.insert("VT_ACP_ZED_ENABLED".into(), "1".into());
            let mut command = tokio::process::Command::new("/usr/bin/sandbox-exec");
            // VT Code initializes its tool registry from process cwd before session/new.
            command
                .current_dir(workspace)
                .args(["-f", &policy])
                .arg(executable)
                .args(["--config", &config]);
            command
        } else if self.managed_workspace_io() {
            let executable = self.config.command.trim();
            crate::verify_reviewed_agent_executable(&self.agent_name, executable)
                .map_err(AcpError::Initialize)?;
            let executable = Path::new(executable).canonicalize().map_err(AcpError::Spawn)?;
            let keys = if self.agent_name == "omp" {
                ["SHIJU_OMP_SANDBOX", "SHIJU_OMP_HOME", "SHIJU_OMP_WORKSPACE"]
            } else {
                ["SHIJU_MIMO_SANDBOX", "SHIJU_MIMO_HOME", "SHIJU_MIMO_WORKSPACE"]
            };
            let [Some(policy), Some(home), Some(workspace)] = keys
                    .map(|key| env.remove(key))
            else {
                return Err(AcpError::Initialize(format!("{} requires private launch files", self.agent_name)));
            };
            if !cfg!(all(target_os = "macos", target_arch = "aarch64")) || args != ["acp"] {
                return Err(AcpError::Initialize(format!("Unsupported managed {} launch", self.agent_name)));
            }
            env.insert("HOME".into(), home.clone());
            env.insert("TMPDIR".into(), home);
            if self.agent_name == "omp" && !self.mcp_servers.is_empty() {
                let launcher = Path::new(&policy).with_file_name("omp-launcher.py");
                let mut command = tokio::process::Command::new("/usr/bin/python3");
                command.current_dir(workspace).arg("-I").arg(launcher).arg(policy).arg(executable);
                command
            } else {
                let mut command = tokio::process::Command::new("/usr/bin/sandbox-exec");
                command.current_dir(workspace).args(["-f", &policy]).arg(executable);
                command
            }
        } else if managed_iflow {
            let entry = Path::new(self.config.command.trim()).canonicalize().map_err(AcpError::Spawn)?;
            let node = shell_command::resolve_executable("node")
                .filter(|path| path.is_absolute())
                .ok_or_else(|| AcpError::Initialize("Managed iFlow requires Node.js".into()))?;
            let mut command = tokio::process::Command::new(node);
            command.arg(entry);
            command
        } else if let Some(entry) = glm_entry {
            let entry = entry?;
            if !args.is_empty() {
                return Err(AcpError::Initialize("Unsupported managed GLM launch arguments".into()));
            }
            #[cfg(windows)]
            let mut command = {
                let node = acp_agent_registry::reviewed_windows_glm_node()
                    .map_err(AcpError::Initialize)?;
                let mut command = tokio::process::Command::new(node);
                command.arg(entry);
                command.envs(&env);
                command
            };
            #[cfg(not(windows))]
            let mut command = {
                let node = shell_command::resolve_executable("node")
                    .filter(|path| path.is_absolute())
                    .ok_or_else(|| AcpError::Initialize("Managed GLM requires Node.js".into()))?;
                let mut command = build_spawn_command(node, &args, directory, &env)
                    .map_err(AcpError::Spawn)?;
                command.arg(entry);
                command
            };
            command.env_remove("NODE_OPTIONS").env_remove("NODE_PATH");
            command
        } else {
            let executable = self.config.command.trim();
            let launch_args = std::mem::take(&mut args);
            #[cfg(target_os = "linux")]
            let reviewed = requires_review
                .then(|| Path::new(executable).canonicalize())
                .transpose()
                .map_err(AcpError::Spawn)?;
            #[cfg(target_os = "linux")]
            let executable = reviewed.as_deref().unwrap_or_else(|| Path::new(executable));
            #[cfg(target_os = "linux")]
            let command = if !requires_review && env.contains_key("VW_ACP_LAUNCH_REFERENCE") {
                let mut command = shell_command::tokio_command(self.config.command.trim());
                command.args(&launch_args).envs(&env);
                command
            } else {
                build_spawn_command(executable, &launch_args, directory, &env)
                    .map_err(AcpError::Spawn)?
            };
            #[cfg(windows)]
            let command = if let Some(entry) = &reviewed_windows_entry {
                let mut command = tokio::process::Command::new(entry);
                command.args(&launch_args).envs(&env);
                command
            } else {
                build_spawn_command(executable, &launch_args, directory, &env)
                    .map_err(AcpError::Spawn)?
            };
            #[cfg(not(any(windows, target_os = "linux")))]
            let command = build_spawn_command(executable, &launch_args, directory, &env)
                .map_err(AcpError::Spawn)?;
            command
        };
        if self.agent_name == "copilot" {
            cmd.env_remove("COPILOT_ALLOW_ALL");
        }
        if self.droid_sandbox.is_none() && self.openclaw_sandbox.is_none() && (managed_iflow || managed_claude || managed_auggie || managed_cursor || managed_droid || managed_private_provider || connection_relay) {
            // Do not inherit OAuth, cloud backends, Node injection or proxy credentials.
            // Keep the OS runtime paths. VT Code overrides its home in the child overlay.
            let runtime = [
                "PATH",
                "HOME",
                "USERPROFILE",
                "SystemRoot",
                "TMPDIR",
                "TMP",
                "TEMP",
                "LANG",
                "LC_ALL",
            ]
            .into_iter()
            .filter_map(|key| std::env::var_os(key).map(|value| (key, value)))
            .collect::<Vec<_>>();
            cmd.env_clear().envs(runtime);
            // Desktop processes may have only the system PATH. Restore the runtime
            // PATH used to resolve the adapter so its shebang can also find Node.
            #[cfg(not(windows))]
            shell_command::apply_augmented_path_tokio_command(&mut cmd);
            cmd.envs(&env);
        } else if self.agent_name == "sigit" {
            cmd.env_remove("VW_ACP_LAUNCH_REFERENCE")
                .env_remove("SIGIT_MANAGED_SKILL_DIRS");
        }
        #[cfg(windows)]
        if reviewed_windows_entry.as_ref()
            .and_then(|entry| entry.file_name())
            .is_some_and(|name| name.eq_ignore_ascii_case("node.exe"))
        {
            // Do this after configuration and credentials have been applied.
            // Neither inherited nor explicitly configured loader settings may
            // change what the pinned interpreter loads before the script.
            for key in std::env::vars_os().map(|(key, _)| key)
                .chain(env.keys().map(|key| std::ffi::OsString::from(key.as_str())))
            {
                if windows_node_loader_environment(key.as_os_str()) {
                    cmd.env_remove(key);
                }
            }
        }
        if let Some(directory) = directory.filter(|_| self.droid_sandbox.is_none() && self.auggie_sandbox.is_none() && self.kilocode_sandbox.is_none() && self.hermes_sandbox.is_none() && self.opencode_sandbox.is_none() && self.openclaw_sandbox.is_none() && !managed_vtcode && !self.managed_workspace_io()) {
            cmd.current_dir(directory);
        }
        if self.agent_name == "opencode" && self.opencode_sandbox.is_none() {
            cmd.env_remove("VW_OC_RO");
        }
        let credential_env = acp_agent_registry::EMPLOYEE_ACP_CREDENTIAL_ENV;
        if self.agent_name == acp_agent_registry::EMPLOYEE_ACP_BACKEND {
            // Keep only OS paths needed by the bundled CLI and its process-private credential.
            cmd.env_clear().envs(
                ["HOME", "USERPROFILE", "SystemRoot", "TMPDIR", "TMP", "TEMP"]
                    .into_iter()
                    .filter_map(|key| std::env::var_os(key).map(|value| (key, value))),
            );
            let credential = env.get(credential_env).ok_or_else(|| {
                AcpError::Initialize("Employee ACP requires a request credential".into())
            })?;
            cmd.env(credential_env, credential);
            #[cfg(all(feature = "employee-acp-test-support", debug_assertions))]
            if let Some(address) = std::env::var_os("SHIJU_EMPLOYEE_ACP_FIXTURE_ADDRESS") {
                cmd.env("SHIJU_EMPLOYEE_ACP_FIXTURE_ADDRESS", address);
            }
        } else {
            cmd.env_remove(credential_env);
        }
        if env.contains_key("SHIJU_WORKBENCH_CONTEXT") {
            // Workbench children receive a session-bound credential.
            cmd.env_remove("VIBEWINDOW_SERVER_PASSWORD");
        }
        cmd.args(&args);
        if self.managed_workspace_io() {
            match self.agent_name.as_str() {
                "mimo-code" => {
                    cmd.arg("--pure");
                }
                "omp" => {
                    let settings = env.get("SHIJU_OMP_SKILL_SETTINGS").ok_or_else(|| {
                        AcpError::Initialize("OMP requires private skill settings".into())
                    })?;
                    cmd.args(["--config", settings]);
                    cmd.args([
                        "--tools=read,write,edit",
                        "--no-extensions",
                        "--no-lsp",
                        "--offline",
                    ]);
                }
                _ => {}
            }
        }
        cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(if discard_stderr { Stdio::null() } else { Stdio::piped() })
            .kill_on_drop(true);
        #[cfg(target_os = "linux")]
        // Only call async-signal-safe operations in the forked child.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        #[cfg(all(unix, not(target_os = "linux")))]
        cmd.process_group(0);

        tracing::info!(
            target: "vw_acp",
            acp_agent = %self.agent_name,
            command = %self.config.command.trim(),
            args_count = args.len(),
            env_count = env.len(),
            "starting ACP agent process"
        );

        let mut child = spawn_agent_process(&mut cmd).map_err(AcpError::Spawn)?;
        #[cfg(windows)]
        { child.grok_launch = grok_launch; }
        let stderr_task = child.stderr.take().map(|mut stderr| {
            tokio::spawn(async move {
                let mut output = String::new();
                let _ = stderr.read_to_string(&mut output).await;
                output
            })
        });

        Ok(ProcessHandles { child, stderr_task })
    }

    fn spawn_vtcode_linux(&self, sandbox: &VtcodeLinuxSandbox) -> Result<ProcessHandles, AcpError> {
        #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            if !self.managed_vtcode()
                || self.config.args != ["acp"]
                || (self.desktop_workspace.is_some()
                    && (self.full_access
                        || self.permission_mode != PermissionMode::ApproveReads
                        || !self.mcp_servers.is_empty()
                        || self.skill_mounts.as_ref().is_some_and(|mounts| !mounts.skills.is_empty())))
            {
                return Err(AcpError::Initialize("Invalid managed VT Code Linux launch".into()));
            }
            crate::verify_reviewed_agent_executable("vtcode", self.config.command.trim())
                .map_err(AcpError::Initialize)?;
            let mut command = acp_host_io::isolated_stdio::vtcode_linux_command(
                Path::new(self.config.command.trim()),
                &sandbox.relay_socket,
                &sandbox.model_config,
            )
            .map_err(AcpError::Spawn)?;
            // The supervisor creates its own session before applying isolation.
            command.stderr(Stdio::null()).kill_on_drop(true);
            let child = spawn_agent_process(&mut command).map_err(AcpError::Spawn)?;
            return Ok(ProcessHandles { child, stderr_task: None });
        }
        #[cfg(not(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64"))))]
        {
            let _ = sandbox;
            Err(AcpError::Initialize("Unsupported VT Code Linux sandbox target".into()))
        }
    }

    pub(super) fn protocol_workspace<'a>(&self, workspace: &'a Path) -> &'a Path {
        #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
        if self.vtcode_linux_sandbox.is_some()
            || self.auggie_sandbox.is_some()
            || self.kilocode_sandbox.is_some()
            || self.managed_sigit_linux()
        {
            return Path::new(acp_host_io::isolated_stdio::ISOLATED_UNIX_RELAY_WORKSPACE);
        }
        workspace
    }

    /// Materialize only known official launch shapes; custom argv stays byte-for-byte intact.
    pub(super) fn launch_args(&self) -> Result<Vec<String>, AcpError> {
        let unrestricted = self.full_access && self.permission_mode == PermissionMode::ApproveAll;
        if cfg!(windows) && self.agent_name == "mimo-code" {
            if self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE") {
                return Err(AcpError::Initialize("MiMo managed launch requires its isolated session transport".into()));
            }
            if self.desktop_workspace.is_none() || !unrestricted {
                return Err(AcpError::Initialize("MiMo native tools require the current host workspace and explicit full access grant".into()));
            }
        }
        let restricted_pi = self.managed_restricted_pi();
        if restricted_pi {
            if !cfg!(all(target_os = "macos", target_arch = "aarch64"))
                || self.full_access
                || self.permission_mode != PermissionMode::ApproveReads
                || !self.config.args.is_empty()
                || self.desktop_workspace.is_none()
            {
                return Err(AcpError::Initialize("Invalid restricted Pi launch".into()));
            }
            crate::verify_reviewed_agent_executable("pi", self.config.command.trim())
                .map_err(AcpError::Initialize)?;
        }
        if self.auggie_sandbox.is_some()
            && (!(cfg!(all(target_os = "macos", target_arch = "aarch64"))
                || cfg!(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64"))))
                || self.agent_name != "auggie"
                || !self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
                || self.desktop_workspace.is_none()
                || self.full_access
                || self.permission_mode != PermissionMode::ApproveReads
                || self.config.args.first().is_none_or(|arg| arg != "--acp")
                || (cfg!(target_os = "linux") && self.config.args != ["--acp"]))
        {
            return Err(AcpError::Initialize("Invalid restricted Auggie launch".into()));
        }
        if self.droid_sandbox.is_some()
            && (self.agent_name != "droid" || !self.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
                || self.desktop_workspace.is_none()
                || self.full_access || self.permission_mode != PermissionMode::ApproveReads)
        {
            return Err(AcpError::Initialize("Invalid restricted Droid launch".into()));
        }
        if self.desktop_workspace.is_some()
            && self.droid_sandbox.is_none()
            && self.auggie_sandbox.is_none()
            && !(self.agent_name == "hermes" && self.hermes_sandbox.is_some())
            && !(self.agent_name == "kilocode" && self.kilocode_sandbox.is_some())
            && !(self.agent_name == "opencode" && self.opencode_sandbox.is_some())
            && !(self.agent_name == "openclaw" && self.openclaw_sandbox.is_some())
            && !restricted_pi
        {
            Self::ensure_desktop_native_access(&self.agent_name, unrestricted)?;
        }
        if self.agent_name == "copilot" {
            crate::access_policy::copilot::validate_launch(&self.config.args, unrestricted)?;
        }
        if self.agent_name == "cursor" {
            crate::access_policy::cursor::validate_launch(&self.config.args, unrestricted)?;
        }
        if self.agent_name == "droid" {
            crate::access_policy::droid::validate_launch(&self.config.args, unrestricted)?;
        }
        if self.agent_name == "kiro"
            && self.config.args.iter().any(|arg| {
                arg == "--trust-all-tools"
                    || arg == "--trust-tools"
                    || arg.starts_with("--trust-all-tools=")
                    || arg.starts_with("--trust-tools=")
            })
        {
            return Err(AcpError::Initialize("Kiro startup tool trust cannot follow session permission changes; remove trust flags and use session policy presets".into()));
        }
        let command = std::path::Path::new(self.config.command.trim())
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let bypass = self.config.args.iter().any(|arg| {
            (arg == "-y"
                && (self.agent_name == "trae"
                    || matches!(command, "gemini" | "gemini-cli" | "qwen" | "qwen-code")))
                || matches!(
                    arg.as_str(),
                    "--yolo"
                        | "--skip-trust"
                        | "--dangerously-skip-permissions"
                        | "--dangerously-bypass-approvals-and-sandbox"
                )
                || matches!(
                    arg.as_str(),
                    "--approval-mode=yolo"
                        | "--permission-mode=bypass_permissions"
                        | "--permission-mode=bypassPermissions"
                )
        }) || self.config.args.windows(2).any(|pair| {
            matches!(
                (pair[0].as_str(), pair[1].as_str()),
                ("--approval-mode", "yolo")
                    | ("--permission-mode", "bypass_permissions" | "bypassPermissions")
            )
        });
        if self.agent_name == "gemini" {
            if bypass {
                return Err(AcpError::Initialize("Gemini native bypass and skip-trust lack safe session revocation; remove these arguments and use client approvals".into()));
            }
            // Do not turn a session grant into workspace trust or a native mode
            // that rewrites the model tools and system instruction.
            return Ok(self.config.args.clone());
        }
        if self.agent_name == "qwen" {
            if bypass {
                return Err(AcpError::Initialize("Qwen startup bypass cannot be safely revoked before session verification; remove bypass arguments".into()));
            }
            return Ok(self.config.args.clone());
        }
        if self.agent_name == "vibe"
            && (bypass
                || self
                    .config
                    .args
                    .iter()
                    .any(|arg| matches!(arg.as_str(), "--auto-approve" | "--agent=auto-approve"))
                || self
                    .config
                    .args
                    .windows(2)
                    .any(|pair| pair[0] == "--agent" && pair[1] == "auto-approve"))
        {
            return Err(AcpError::Initialize("Vibe startup auto-approval cannot follow session permission changes; remove bypass arguments and explicitly select the ACP agent with a current full access grant".into()));
        }
        if self.agent_name == "kimi" && bypass {
            return Err(AcpError::Initialize("Kimi startup bypass cannot follow session permission changes; remove bypass arguments and use session access controls".into()));
        }
        if self.agent_name == "qoder" && bypass {
            return Err(AcpError::Initialize("Qoder startup bypass cannot follow session permission changes; remove bypass arguments and use session access controls".into()));
        }
        if self.agent_name == "codebuddy" {
            let elevated_mode = self.config.args.iter().any(|arg| {
                arg == "-y"
                    || arg
                        .strip_prefix("--permission-mode=")
                        .is_some_and(|mode| !crate::access_policy::codebuddy::restricted_mode(mode))
            }) || self.config.args.windows(2).any(|pair| {
                pair[0] == "--permission-mode"
                    && !crate::access_policy::codebuddy::restricted_mode(&pair[1])
            });
            if bypass || elevated_mode {
                return Err(AcpError::Initialize("CodeBuddy startup elevated permissions cannot follow session access changes; remove bypass arguments and use session access controls".into()));
            }
        }
        if bypass && !unrestricted {
            return Err(AcpError::Initialize("launch arguments conflict with current full access authorization; remove explicit bypass arguments".into()));
        }
        Ok(self.config.args.clone())
    }

    /// 收尾 ACP 代理子进程并收集退出摘要。
    ///
    /// 函数先短暂等待自然退出，再依次发送终止和强制结束信号，最后读取 stderr
    /// 片段用于错误诊断。返回值不会包含敏感环境变量，只保留退出码、信号和
    /// stderr 文本供上层决定是否拼接到错误信息。
    #[cfg(test)]
    pub(crate) async fn finalize_child(
        &self,
        child: AgentChild,
        stderr_task: Option<tokio::task::JoinHandle<String>>,
    ) -> FinalizedChild {
        let cleanup_targets = process_cleanup_targets(child.id());
        self.finalize_child_with_cleanup_targets(child, stderr_task, cleanup_targets).await
    }

    pub(super) async fn finalize_child_with_cleanup_targets(
        &self,
        child: AgentChild,
        stderr_task: Option<tokio::task::JoinHandle<String>>,
        cleanup_targets: ProcessCleanupTargets,
    ) -> FinalizedChild {
        #[cfg(windows)]
        let status = self.finalize_windows_child(child).await;
        #[cfg(not(windows))]
        let status = self.finalize_signal_child(child, cleanup_targets).await;
        #[cfg(windows)]
        let _ = cleanup_targets;

        let stderr_output = match stderr_task {
            Some(mut task) => match timeout(Duration::from_millis(300), &mut task).await {
                Ok(Ok(output)) => output,
                Ok(Err(_)) => String::new(),
                Err(_) => {
                    task.abort();
                    let _ = task.await;
                    String::new()
                }
            },
            None => String::new(),
        };

        let summary = child_exit_summary(status.as_ref());

        if stderr_output.trim().is_empty() {
            tracing::debug!(
                target: "vw_acp",
                acp_agent = %self.agent_name,
                exit_code = status.and_then(|value| value.code()).unwrap_or_default(),
                "ACP agent process exited"
            );
            return FinalizedChild { summary, stderr_output };
        }

        let stderr_preview: String = stderr_output.chars().take(400).collect();
        if self.verbose {
            tracing::warn!(
                target: "vw_acp",
                acp_agent = %self.agent_name,
                exit_code = status.and_then(|value| value.code()).unwrap_or_default(),
                stderr_len = stderr_output.len(),
                stderr = %stderr_output,
                "ACP agent process wrote to stderr"
            );
            return FinalizedChild { summary, stderr_output };
        }

        tracing::warn!(
            target: "vw_acp",
            acp_agent = %self.agent_name,
            exit_code = status.and_then(|value| value.code()).unwrap_or_default(),
            stderr_len = stderr_output.len(),
            stderr = %stderr_preview,
            "ACP agent process wrote to stderr"
        );
        FinalizedChild { summary, stderr_output }
    }

    #[cfg(not(windows))]
    async fn finalize_signal_child(
        &self,
        mut child: AgentChild,
        mut cleanup_targets: ProcessCleanupTargets,
    ) -> Option<ExitStatus> {
        let process_id = child.id();
        let graceful_timeout = Duration::from_millis(500);
        #[cfg(target_os = "linux")]
        let mut status = {
            // Closing stdin lets a stdio server exit on EOF. Keep the leader
            // unreaped while the kernel still associates its PID with this session.
            drop(child.stdin.take());
            if let Some(pid) = process_id {
                wait_for_linux_child_exit(pid, graceful_timeout).await;
                cleanup_targets.extend(process_cleanup_targets(Some(pid)));
                send_terminate_signal_to_process_targets(&cleanup_targets);
                tokio::join!(
                    tokio::time::sleep(Duration::from_millis(150)),
                    wait_for_linux_child_exit(pid, Duration::from_secs(1)),
                );
                cleanup_targets.extend(process_cleanup_targets(Some(pid)));
                send_kill_signal_to_process_targets(&cleanup_targets);
                // The direct child handle remains safe even if a pidfd or
                // procfs entry could not be opened.
                if !matches!(linux_child_has_exited(pid), Ok(true)) {
                    let _ = child.start_kill();
                }
            }
            timeout(graceful_timeout, child.wait()).await.ok().and_then(Result::ok)
        };
        #[cfg(not(target_os = "linux"))]
        let mut status = match timeout(graceful_timeout, child.wait()).await {
            Ok(Ok(status)) => Some(status),
            _ => {
                cleanup_targets.extend(process_cleanup_targets(process_id));
                send_terminate_signal_to_process_targets(&cleanup_targets);
                match timeout(Duration::from_secs(1), child.wait()).await {
                    Ok(Ok(status)) => Some(status),
                    Ok(Err(err)) => {
                        tracing::warn!(
                            target: "vw_acp",
                            acp_agent = %self.agent_name,
                            error = %err,
                            "failed to wait for ACP agent process exit"
                        );
                        None
                    }
                    Err(_) => {
                        cleanup_targets.extend(process_cleanup_targets(process_id));
                        send_kill_signal_to_process_targets(&cleanup_targets);
                        let forced_status = timeout(Duration::from_millis(500), child.wait())
                            .await
                            .ok()
                            .and_then(Result::ok);
                        tracing::warn!(
                            target: "vw_acp",
                            acp_agent = %self.agent_name,
                            "timed out waiting for ACP agent process exit"
                        );
                        forced_status
                    }
                }
            }
        };
        while status.is_none() {
            cleanup_targets.extend(process_cleanup_targets(process_id));
            send_kill_signal_to_process_targets(&cleanup_targets);
            match child.wait().await {
                Ok(exited) => status = Some(exited),
                Err(error) => {
                    tracing::error!(target: "vw_acp", acp_agent = %self.agent_name, ?process_id, %error,
                        "execution shutdown unconfirmed; retaining ACP runtime until exit can be confirmed");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            cleanup_targets.extend(process_cleanup_targets(process_id));
            cleanup_process_targets(cleanup_targets).await;
        }
        #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
        child.release_auggie_stage();

        status
    }

    #[cfg(windows)]
    async fn finalize_windows_child(&self, child: AgentChild) -> Option<ExitStatus> {
        let AgentChild { job, mut process, grok_launch: _grok_launch, junie_launch: _junie_launch } = child;
        let process_id = process.id();
        let graceful_exit = timeout(Duration::from_millis(500), process.wait()).await;
        if let Err(error) = job.shutdown(Duration::from_secs(2)).await {
            tracing::error!(
                target: "vw_acp",
                acp_agent = %self.agent_name,
                ?process_id,
                %error,
                "could not confirm Windows ACP process tree shutdown"
            );
        }
        if let Ok(Ok(status)) = graceful_exit {
            return Some(status);
        }
        match timeout(Duration::from_millis(500), process.wait()).await {
            Ok(Ok(status)) => Some(status),
            result => {
                tracing::warn!(target: "vw_acp", ?process_id, ?result, "could not reap ACP process");
                None
            }
        }
    }
}

#[cfg(not(windows))]
fn insert_auth_env_if_missing(
    env: &mut std::collections::HashMap<String, String>,
    key: String,
    value: String,
) {
    env.entry(key).or_insert(value);
}

#[cfg(windows)]
fn insert_auth_env_if_missing(
    env: &mut std::collections::HashMap<String, String>,
    key: String,
    value: String,
) {
    if env.keys().any(|existing| existing.eq_ignore_ascii_case(&key)) {
        return;
    }

    env.insert(key, value);
}
