//! Request-owned launch material. No Debug/Serialize: credentials never form a record.
use agent_config::schema::AcpAgentConfig;
use model_transport::{RelayBinding, RelayIdentity};
use model_relay_http::RelayServer;
use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};

pub const REFERENCE_ENV: &str = "VW_ACP_LAUNCH_REFERENCE";

#[cfg(target_os = "linux")]
pub(in crate::acp) fn verify_linux_directory_tree(path: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::MetadataExt;
    use std::path::Component;

    anyhow::ensure!(
        path.is_absolute() && !path.components().any(|part| part == Component::ParentDir),
        "invalid ACP directory path"
    );
    // Normalize trailing separators so symlink_metadata inspects the link itself.
    let path: PathBuf = path.components().collect();
    let uid = unsafe { libc::geteuid() };
    let ancestors: Vec<_> = path.ancestors().collect();
    for ancestor in ancestors.into_iter().rev() {
        let metadata = ancestor.symlink_metadata()?;
        let mode = metadata.mode();
        // A trusted sticky directory such as /tmp protects trusted-owned entries.
        anyhow::ensure!(
            metadata.is_dir()
                && (metadata.uid() == 0 || metadata.uid() == uid)
                && (mode & 0o022 == 0 || mode & 0o1000 != 0),
            "insecure ACP directory ancestor"
        );
    }
    Ok(())
}

#[cfg(unix)]
pub(super) fn verify_private_directory(path: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::MetadataExt;

    let metadata = path.symlink_metadata()?;
    let mode_mask = if cfg!(target_os = "linux") { 0o7777 } else { 0o777 };
    anyhow::ensure!(
        metadata.is_dir()
            && metadata.mode() & mode_mask == 0o700
            && metadata.uid() == unsafe { libc::geteuid() },
        "insecure ACP private directory"
    );
    Ok(())
}

pub fn launch_reference(
    identity: &RelayIdentity,
) -> anyhow::Result<String> {
    use sha2::Digest;
    Ok(format!(
        "vw-session-model:{}",
        hex::encode(sha2::Sha256::digest(serde_json::to_vec(&serde_json::json!({
            "tenant": identity.tenant, "project": identity.project, "session": identity.session,
            "provider": identity.provider, "model": identity.model, "generation": identity.generation,
        }))?))
    ))
}

/// Only the request owner may expose this configuration to the child process.
/// Dropping the profile revokes HTTP access before removing its private files.
pub struct AcpLaunchProfile {
    config: AcpAgentConfig,
    #[cfg(target_os = "linux")]
    linux_runtime: Option<acp_agent_registry::LinuxRuntimeLease>,
    #[cfg(target_os = "linux")]
    directory: Arc<tempfile::TempDir>,
    #[cfg(not(any(windows, target_os = "linux")))]
    directory: tempfile::TempDir,
    #[cfg(windows)]
    directory: super::windows_private_dir::PrivateTempDir,
    pub binding: Arc<RelayBinding>,
    server: Option<RelayServer>,
    #[cfg(target_os = "linux")]
    pub harn_linux_session: Option<acp_client::HarnLinuxSession>,
    #[cfg(windows)]
    pub stakpak_windows_session: Option<acp_client::StakpakWindowsSession>,
    #[cfg(windows)]
    pub mimo_windows_session: Option<acp_client::MimoWindowsSession>,
    #[cfg(windows)]
    pub omp_windows_session: Option<acp_client::OmpWindowsSession>,
    pub gateway: Option<super::gateway::OwnedGateway>,
    #[allow(dead_code)] // Read by individual CLI drivers as they are verified.
    pub model_alias: String,
    pub model_output_limit: u64,
    pub model_context_limit: u64,
    pub model_supports_temperature: bool,
    pub model_supports_reasoning: bool,
    pub model_reasoning_options:
        Option<Vec<model_reasoning::ReasoningOption>>,
    pub model_supports_tool_call: bool,
    pub(super) model_supports_image_input: bool,
    pub state_root: Option<PathBuf>,
    #[cfg(windows)]
    _state_root_guard: Option<config_runtime_paths::windows_private_dir::DirectoryGuard>,
    #[cfg(windows)]
    grok_windows_files: Vec<std::fs::File>,
    #[cfg(windows)]
    grok_windows_directories: Vec<config_runtime_paths::windows_private_dir::DirectoryGuard>,
    #[cfg(windows)]
    pub(crate) gemini_windows_state: Option<super::drivers::gemini::windows::State>,
    #[cfg(windows)]
    pub(super) antigravity_windows_directories: Vec<config_runtime_paths::windows_private_dir::DirectoryGuard>,
    pub model_api: Option<model_types::ApiInfo>,
    pub(super) model_has_connection: bool,
    /// A selected native provider/model that must be applied by ACP RPC before prompt.
    pub session_model_id: Option<String>,
    pub(in crate::acp) vtcode_linux_sandbox: Option<acp_client::VtcodeLinuxSandbox>,
    #[cfg(all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    pub(in crate::acp) sigit_skill: Option<Arc<dyn acp_client::SigitSkillSnapshot>>,
    pub managed_mcp_current: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
    pub managed_mcp: Option<(Vec<agent_client_protocol::McpServer>, acp_client::ManagedMcpApproval)>,
}
impl AcpLaunchProfile {
    pub fn new(config: &AcpAgentConfig, identity: RelayIdentity) -> anyhow::Result<Self> {
        Self::new_for_agent("", config, identity)
    }

    pub(super) fn new_for_agent(
        _agent: &str,
        config: &AcpAgentConfig,
        identity: RelayIdentity,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(
            !config.env.keys().any(|key| {
                key.eq_ignore_ascii_case(REFERENCE_ENV)
                    || key.eq_ignore_ascii_case(acp_client::CONNECTION_RELAY_ENV)
            }),
            "reserved ACP launch environment"
        );
        #[cfg(not(any(unix, windows)))]
        {
            let _ = identity;
            anyhow::bail!("private ACP launch directory verification unavailable on this platform");
        }
        #[cfg(unix)]
        let directory = {
            use std::os::unix::fs::PermissionsExt;
            let mut builder = tempfile::Builder::new();
            builder.prefix("shiju-acp-launch-").permissions(std::fs::Permissions::from_mode(0o700));
            #[cfg(target_os = "linux")]
            let directory = {
                let parent = std::env::temp_dir();
                verify_linux_directory_tree(&parent)?;
                let directory = builder.tempdir_in(parent)?;
                verify_private_directory(directory.path())?;
                directory
            };
            #[cfg(not(target_os = "linux"))]
            let directory = builder.tempdir()?;
            #[cfg(not(target_os = "linux"))]
            anyhow::ensure!(
                directory.path().symlink_metadata()?.permissions().mode() & 0o777 == 0o700,
                "insecure ACP launch directory"
            );
            directory
        };
        #[cfg(windows)]
        let directory = {
            anyhow::ensure!(
                _agent == "omp" ||
                _agent == "junie" ||
                _agent == "grok" || _agent == "gemini" || _agent == "vibe" || _agent == "antigravity" ||
                matches!(_agent, "glm-acp-agent" | "kimi" | "opencode" | "qwen" | "stakpak" | "mimo-code") || matches!(_agent, "codex" | "deepagents"),
                "private ACP launch directory ACL verification unavailable for this adapter"
            );
            if _agent == "grok" {
                super::drivers::validate_grok_windows_launch(config)?;
            }
            if _agent == "vibe" {
                anyhow::ensure!(config.env.is_empty(), "Windows Vibe requires a gateway-owned launch environment");
                acp_agent_registry::verify_windows_acp_launch(
                    "vibe", &config.command, &config.args, true,
                ).map_err(anyhow::Error::msg)?;
            }
            if _agent == "kimi" {
                anyhow::ensure!(
                    config.env.is_empty(),
                    "Windows Kimi requires a gateway-owned launch environment"
                );
            }
            if _agent == "opencode" {
                // Keep policy/config checks ahead of request material creation.
                super::drivers::opencode::validate_windows_environment(&config.env)?;
                super::drivers::opencode::reject_managed_configuration(
                    "opencode", "OPENCODE_TEST_MANAGED_CONFIG_DIR",
                )?;
            }
            if matches!(_agent, "codex" | "deepagents") {
                anyhow::ensure!(config.env.is_empty(), "Windows managed Node ACP requires a gateway-owned launch environment");
                acp_agent_registry::verify_windows_acp_installation(
                    _agent, &config.command, &config.args,
                ).map_err(anyhow::Error::msg)?;
            }
            if _agent == "gemini" {
                anyhow::ensure!(config.env.is_empty(), "Windows Gemini requires a gateway-owned launch environment");
            }
            if _agent == "mimo-code" {
                anyhow::ensure!(config.env.is_empty(), "Windows MiMo requires a gateway-owned launch environment");
            }
            if _agent == "qwen" {
                // prepare_profile verifies the installation before allocation;
                // the driver rechecks exact Node/JS identity before settings.
                anyhow::ensure!(config.env.is_empty(), "Windows Qwen requires a gateway-owned launch environment");
            }
            let local_app_data = std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .filter(|root| root.is_absolute())
                .ok_or_else(|| anyhow::anyhow!("Missing Windows local application data directory"))?;
            super::windows_private_dir::secure_new_temporary_directory(
                &local_app_data,
                "shiju-acp-launch-",
            )?
        };
        #[cfg(any(unix, windows))]
        {
            let reference = launch_reference(&identity)?;
            let model_alias = identity.model.clone();
            let binding = RelayBinding::for_prompt(identity)?;
            let mut config = config.clone();
            config.env.insert(REFERENCE_ENV.into(), reference);
            Ok(Self {
                config,
                #[cfg(target_os = "linux")]
                linux_runtime: None,
                #[cfg(target_os = "linux")]
                directory: Arc::new(directory),
                #[cfg(not(target_os = "linux"))]
                directory,
                binding,
                server: None,
                #[cfg(target_os = "linux")]
                harn_linux_session: None,
                #[cfg(windows)]
                stakpak_windows_session: None,
                #[cfg(windows)]
                mimo_windows_session: None,
                #[cfg(windows)]
                omp_windows_session: None,
                gateway: None,
                model_alias,
                model_output_limit: model_state::DEFAULT_MODEL_OUTPUT_LIMIT,
                model_context_limit: model_state::DEFAULT_MODEL_CONTEXT_LIMIT,
                model_supports_temperature: false,
                model_supports_reasoning: false,
                model_reasoning_options: None,
                model_supports_tool_call: false,
                model_supports_image_input: false,
                state_root: None,
                #[cfg(windows)]
                _state_root_guard: None,
                #[cfg(windows)]
                grok_windows_files: Vec::new(),
                #[cfg(windows)]
                grok_windows_directories: Vec::new(),
                #[cfg(windows)]
                gemini_windows_state: None,
                #[cfg(windows)]
                antigravity_windows_directories: Vec::new(),
                model_api: None,
                model_has_connection: false,
                session_model_id: None,
                vtcode_linux_sandbox: None,
                #[cfg(all(
                    target_os = "linux",
                    target_env = "gnu",
                    any(target_arch = "x86_64", target_arch = "aarch64")
                ))]
                sigit_skill: None,
                managed_mcp_current: None,
                managed_mcp: None,
            })
        }
    }
    /// Apply the model snapshot freshly resolved by the host for this launch.
    pub fn apply_model(&mut self, resolved: &model_types::Model) {
        self.model_output_limit = resolved.limit.output;
        self.model_context_limit = resolved.limit.context;
        self.model_supports_temperature = resolved.capabilities.temperature;
        self.model_supports_reasoning = resolved.capabilities.reasoning;
        self.model_reasoning_options = resolved.capabilities.reasoning_options.clone();
        self.model_supports_tool_call = resolved.capabilities.toolcall;
        self.model_supports_image_input = resolved.capabilities.input.image;
        self.model_api = Some(resolved.api.clone());
        self.model_has_connection = resolved.connection().is_some();
    }

    pub(super) fn model_input_modalities(&self) -> &[&str] {
        if self.model_supports_image_input { &["text", "image"] } else { &["text"] }
    }

    #[cfg(windows)]
    pub(super) fn hold_grok_windows_material(
        &mut self,
        directories: Vec<config_runtime_paths::windows_private_dir::DirectoryGuard>,
        files: Vec<std::fs::File>,
    ) {
        self.grok_windows_files.extend(files);
        self.grok_windows_directories.extend(directories);
    }

    pub fn config(&self) -> &AcpAgentConfig {
        &self.config
    }

    pub fn isolate_connection_environment(&mut self) {
        #[cfg(target_os = "linux")]
        if self.harn_linux_session.is_some() {
            // The isolated Worker constructs its environment without the generic child launcher.
            return;
        }
        self.config.env.insert(acp_client::CONNECTION_RELAY_ENV.into(), "1".into());
    }
    #[allow(dead_code)] // Shared boundary used by the subsequent CLI drivers.
    pub fn directory(&self) -> &Path {
        self.directory.path()
    }

    /// Keep only the on-disk launch directory alive while the process is reaped.
    /// Relay, MCP and execution authorization remain owned by this profile.
    #[cfg(target_os = "linux")]
    pub(in crate::acp) fn retain_directory(&self) -> Arc<tempfile::TempDir> {
        Arc::clone(&self.directory)
    }

    /// Replace the installed entry with an attested runtime in this request's
    /// private directory. Call before creating the session's workspace/config.
    #[cfg(target_os = "linux")]
    pub fn bind_reviewed_linux_runtime(&mut self, agent: &str) -> anyhow::Result<()> {
        anyhow::ensure!(self.linux_runtime.is_none(), "Linux runtime already bound");
        let runtime = acp_agent_registry::agent_registry::stage_reviewed_linux_runtime_for_entry(
            agent,
            self.directory(),
            &self.config.command,
            &self.config.args,
        )
        .map_err(anyhow::Error::msg)?;
        let command = runtime.command().to_str()
            .ok_or_else(|| anyhow::anyhow!("Linux runtime command path is not Unicode"))?;
        acp_agent_registry::verify_reviewed_linux_host_entry(agent, command, runtime.args())
            .map_err(anyhow::Error::msg)?;
        self.config.command = command.to_owned();
        self.config.args = runtime.args().to_vec();
        self.linux_runtime = Some(runtime);
        Ok(())
    }

    pub(super) fn bind_state_root(&mut self, _agent: &str, root: PathBuf) -> anyhow::Result<()> {
        #[cfg(windows)]
        if _agent == "grok" {
            self._state_root_guard = Some(config_runtime_paths::windows_private_dir::DirectoryGuard::open(&root)?);
        }
        #[cfg(windows)]
        if matches!(_agent, "kimi" | "opencode" | "qwen" | "gemini" | "vibe") {
            // Kimi verifies the private namespace and session leaf separately.
            // Pin their existing host-owned parent and its ordinary ancestors
            // while the request-owned profile is alive.
            self._state_root_guard =
                Some(config_runtime_paths::windows_private_dir::DirectoryGuard::open(&root)?);
        }
        self.state_root = Some(root);
        Ok(())
    }

    /// Persistent SDK history is separate from revocable request credentials.
    pub fn claude_state_directory(&self) -> anyhow::Result<PathBuf> {
        self.private_state_directory("acp-claude-state")
    }

    pub(super) fn private_state_directory(&self, namespace: &str) -> anyhow::Result<PathBuf> {
        #[cfg(not(unix))]
        {
            let _ = namespace;
            anyhow::bail!("private ACP state directory ACL verification unavailable");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            let root = self.state_root.as_deref().unwrap_or(self.directory.path());
            #[cfg(target_os = "linux")]
            {
                verify_linux_directory_tree(root)?;
                if self.state_root.is_none() {
                    verify_private_directory(root)?;
                }
            }
            #[cfg(not(target_os = "linux"))]
            anyhow::ensure!(root.is_absolute() && root.is_dir(), "invalid ACP state root");
            let reference = self.config.env[REFERENCE_ENV]
                .strip_prefix("vw-session-model:")
                .ok_or_else(|| anyhow::anyhow!("invalid ACP state identity"))?;
            let mut path = root.to_path_buf();
            for component in [namespace, reference] {
                path.push(component);
                match std::fs::DirBuilder::new().mode(0o700).create(&path) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error.into()),
                }
                verify_private_directory(&path)?;
            }
            Ok(path)
        }
    }
    pub(in crate::acp) fn relay_address(&self) -> Option<std::net::SocketAddr> {
        let server = self.server.as_ref()?;
        #[cfg(unix)]
        if server.unix_socket().is_some() {
            return None;
        }
        Some(server.address())
    }

    #[cfg(target_os = "linux")]
    pub(in crate::acp) fn relay_unix_socket(&self) -> Option<&Path> {
        self.server.as_ref()?.unix_socket()
    }

    #[cfg(target_os = "linux")]
    pub fn sigit_mcp_unix_socket(&self) -> Option<&Path> {
        self.server.as_ref()?.sigit_mcp_unix_socket()
    }

    pub(in crate::acp) fn validate_managed_mcp(&self) -> anyhow::Result<()> {
        if self.managed_mcp_current.as_ref().is_some_and(|current| !current()) {
            self.binding.revoke();
            anyhow::bail!("Reviewed ACP MCP selection was revoked");
        }
        Ok(())
    }

    pub fn attach_server(&mut self, server: impl Into<RelayServer>) {
        self.server = Some(server.into());
    }

    pub(in crate::acp) fn set_claude_responses_effort(
        &self,
        effort: Option<String>,
    ) -> anyhow::Result<()> {
        self.server
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("missing Claude model relay"))?
            .set_claude_responses_effort(effort)
    }

    pub(super) fn bind_aionrs_mcp(&self, socket: PathBuf, token: String) -> anyhow::Result<()> {
        self.server.as_ref().ok_or_else(|| anyhow::anyhow!("missing aionrs model relay"))?
            .bind_aionrs_mcp_reviewed(socket, token, self.managed_mcp_current.clone())
    }

    /// The driver must enumerate every key it controls. Conflicting user values fail closed.
    #[allow(dead_code)] // Shared boundary used by the subsequent CLI drivers.
    pub fn overlay_environment(
        &mut self,
        overlay: HashMap<String, String>,
    ) -> anyhow::Result<()> {
        for (key, value) in &overlay {
            anyhow::ensure!(
                !matches!(
                    key.to_ascii_uppercase().as_str(),
                    "HOME" | "USERPROFILE" | "VW_ACP_LAUNCH_REFERENCE"
                ) && !key.eq_ignore_ascii_case(acp_client::CONNECTION_RELAY_ENV)
                    && !key.is_empty()
                    && !key.contains(['=', '\0'])
                    && !value.contains('\0'),
                "unsafe ACP environment override"
            );
            anyhow::ensure!(
                !self.config.env.keys().any(|existing| existing.eq_ignore_ascii_case(key)),
                "conflicting ACP environment override"
            );
        }
        self.config.env.extend(overlay);
        Ok(())
    }
    /// Credentials belong in the private environment or file, never in process argv.
    #[allow(dead_code)] // Used by drivers requiring explicit config/model flags.
    pub fn append_arguments(&mut self, args: &[String]) -> anyhow::Result<()> {
        anyhow::ensure!(
            args.iter()
                .all(|arg| !arg.contains('\0') && !arg.contains(self.binding.bearer_token())),
            "unsafe ACP launch argument"
        );
        self.config.args.extend_from_slice(args);
        Ok(())
    }

    /// Run the existing ACP command under an absolute driver-owned executable.
    #[cfg(any(unix, windows))]
    pub(super) fn wrap_command(&mut self, executable: &str, mut args: Vec<String>) -> anyhow::Result<()> {
        anyhow::ensure!(
            Path::new(executable).is_absolute() && Path::new(executable).is_file(),
            "ACP wrapper executable is unavailable"
        );
        args.push(self.config.command.clone());
        args.extend(self.config.args.iter().cloned());
        anyhow::ensure!(
            args.iter()
                .all(|arg| !arg.contains('\0') && !arg.contains(self.binding.bearer_token())),
            "unsafe ACP wrapper argument"
        );
        self.config.command = executable.into();
        self.config.args = args;
        Ok(())
    }

    /// Atomically publish a new private file; no path traversal, symlink reuse or overwrite.
    #[allow(dead_code)] // Shared boundary used by the subsequent CLI drivers.
    pub fn write_config(&self, name: &str, bytes: &[u8]) -> anyhow::Result<PathBuf> {
        anyhow::ensure!(
            !name.is_empty()
                && Path::new(name).components().count() == 1
                && matches!(
                    Path::new(name).components().next(),
                    Some(std::path::Component::Normal(_))
                ),
            "invalid ACP config filename"
        );
        #[cfg(target_os = "linux")]
        {
            verify_linux_directory_tree(self.directory.path())?;
            verify_private_directory(self.directory.path())?;
        }
        let path = self.directory.path().join(name);
        #[cfg(windows)]
        super::windows_private_dir::validate_file_name(std::ffi::OsStr::new(name))?;
        let mut file = tempfile::NamedTempFile::new_in(self.directory.path())?;
        #[cfg(windows)]
        super::windows_private_dir::verify_credential_file(file.as_file())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let metadata = file.as_file().metadata()?;
            let mode_mask = if cfg!(target_os = "linux") { 0o7777 } else { 0o777 };
            anyhow::ensure!(
                metadata.mode() & mode_mask == 0o600,
                "insecure ACP config file"
            );
            #[cfg(target_os = "linux")]
            anyhow::ensure!(
                metadata.uid() == unsafe { libc::geteuid() },
                "insecure ACP config owner"
            );
        }
        file.write_all(bytes)?;
        file.as_file().sync_all()?;
        file.persist_noclobber(&path)
            .map_err(|_| anyhow::anyhow!("ACP private config already exists"))?;
        Ok(path)
    }
}
impl Drop for AcpLaunchProfile {
    fn drop(&mut self) {
        self.binding.revoke();
        drop(self.server.take());
        // Reap the owned Gateway before its configuration and credentials disappear.
        drop(self.gateway.take());
        #[cfg(windows)]
        {
            // Release Grok's loader and path pins before PrivateTempDir cleanup.
            self.grok_windows_files.clear();
            self.grok_windows_directories.clear();
            self.antigravity_windows_directories.clear();
        }
    }
}

#[cfg(all(test, unix))]
#[path = "profile_tests.rs"]
mod tests;
