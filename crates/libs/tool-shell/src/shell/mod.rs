pub use agent_security::shell::{ast, compound, path, permissions, readonly, security, sed};
#[cfg(not(target_arch = "wasm32"))]
pub mod processes;
#[cfg(not(target_arch = "wasm32"))]
pub use processes::shutdown_shell_processes;
#[cfg(not(target_arch = "wasm32"))]
pub mod session_tools;
use tool_context::host::ContextHost;
use std::marker::PhantomData;
use tool_types::{Tool, ToolResult, ToolSpec};
use runtime_types::RuntimeAdapter;
use syscall_anomaly::SyscallAnomalyDetector;
use agent_security::{SecurityPolicy, ShellRedirectPolicy};
use crate::shell::ast::parse_command;
use crate::shell::compound::semantics::{ExitInterpretation, ExitSemantics};
use crate::shell::permissions::{Permission, PermissionContext, PermissionMode};
use async_trait::async_trait;
use serde_json::json;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const DEFAULT_INITIAL_YIELD_TIME_MS: u64 = 30_000;

pub const SAFE_ENV_VARS: &[&str] =
    &["PATH", "HOME", "TERM", "LANG", "LC_ALL", "LC_CTYPE", "USER", "SHELL", "TMPDIR"];

#[cfg(windows)]
pub const PLATFORM_SAFE_ENV_VARS: &[&str] = &[
    "SYSTEMROOT",
    "WINDIR",
    "SYSTEMDRIVE",
    "COMSPEC",
    "PATHEXT",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "USERNAME",
    "USERDOMAIN",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "TEMP",
    "TMP",
];
#[cfg(not(windows))]
pub const PLATFORM_SAFE_ENV_VARS: &[&str] = &[];

pub struct ShellTool<H: ContextHost> {
    host: PhantomData<H>,
    docker_sandbox: Option<Arc<agent_runtime::DockerRuntime>>,
    security: Arc<SecurityPolicy>,
    runtime: Arc<dyn RuntimeAdapter>,
    syscall_detector: Option<Arc<SyscallAnomalyDetector>>,
    #[cfg(not(target_arch = "wasm32"))]
    tenant: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[doc(hidden)]
pub struct ShellArgs {
    pub command: String,
    pub description: String,
    pub timeout_ms: Option<u64>,
    pub yield_time_ms: u64,
    pub workdir: PathBuf,
    pub approved: bool,
}

struct ShellExecutionPlan {
    effective_command: String,
}

impl<H: ContextHost> ShellTool<H> {
    #[cfg(feature = "test-support")]
    pub fn parse_args_for_test(&self, args: &serde_json::Value) -> anyhow::Result<ShellArgs> {
        self.parse_args(args)
    }

    pub fn with_docker_sandbox(mut self, docker: agent_runtime::DockerRuntime) -> Self {
        self.docker_sandbox = Some(Arc::new(docker));
        self
    }

    fn command_description(&self) -> String {
        if self.docker_sandbox.is_some() {
            return "Execute POSIX sh syntax in the configured Docker sandbox.".into();
        }
        let shell = self
            .runtime
            .as_any()
            .downcast_ref::<agent_runtime::native::NativeRuntime>()
            .and_then(|runtime| runtime.selected_shell_kind());
        match shell {
            Some("powershell") => "Execute Windows PowerShell 5.1 syntax. Use pwd; ls -Force to show the current directory and list hidden files. Here pwd and ls are aliases for Get-Location and Get-ChildItem. The && and || operators are unsupported; POSIX ls flags such as -a are not supported.",
            Some("pwsh") => "Execute PowerShell 7 syntax. Use pwd and ls -Force (Get-Location and Get-ChildItem); ls is a PowerShell alias and does not accept POSIX flags such as -a.",
            Some("cmd") => "Execute Windows CMD syntax. Use cd to print the current directory and dir /a to list files, including hidden files. POSIX commands and PowerShell syntax are not supported.",
            Some("bash") => "Execute Bash syntax, including POSIX commands such as pwd && ls -a.",
            Some("sh") => "Execute POSIX sh syntax, including pwd && ls -a.",
            Some("zsh") => "Execute Zsh syntax, including pwd && ls -a.",
            _ => "Shell command to execute using the configured runtime's shell syntax.",
        }.to_string()
    }

    pub fn new(security: Arc<SecurityPolicy>, runtime: Arc<dyn RuntimeAdapter>) -> Self {
        Self::new_with_syscall_detector(security, runtime, None)
    }

    pub fn new_with_syscall_detector(
        security: Arc<SecurityPolicy>,
        runtime: Arc<dyn RuntimeAdapter>,
        syscall_detector: Option<Arc<SyscallAnomalyDetector>>,
    ) -> Self {
        Self {
            host: PhantomData,
            docker_sandbox: None,
            security,
            runtime,
            syscall_detector,
            #[cfg(not(target_arch = "wasm32"))]
            tenant: session_tools::trusted_tenant::<H>(),
        }
    }

    fn parse_args(&self, args: &serde_json::Value) -> anyhow::Result<ShellArgs> {
        let command = extract_command_argument(args)
            .ok_or_else(|| anyhow::anyhow!("Missing 'command' parameter"))?;
        let description =
            extract_description_argument(args).unwrap_or_else(|| format!("run: {command}"));
        let timeout_ms = parse_timeout_ms(args)?;
        let yield_time_ms = parse_yield_time_ms(args, DEFAULT_INITIAL_YIELD_TIME_MS)?;
        let approved = args.get("approved").and_then(|v| v.as_bool()).unwrap_or(false);
        let workdir =
            resolve_workdir(args.get("workdir").and_then(|value| value.as_str()), &self.security)?;

        Ok(ShellArgs { command, description, timeout_ms, yield_time_ms, workdir, approved })
    }

    fn permission_context(
        &self,
        shell_args: &ShellArgs,
        in_sandbox: bool,
    ) -> PermissionContext {
        PermissionContext {
            autonomy: self.security.autonomy,
            in_sandbox,
            mode: PermissionMode::Normal,
            approved: shell_args.approved,
            workspace_dir: shell_args.workdir.clone(),
            allowed_roots: self.security.allowed_roots.clone(),
        }
    }

    fn validate_execution_plan(
        &self,
        shell_args: &ShellArgs,
    ) -> anyhow::Result<ShellExecutionPlan> {
        let effective_command = self.security.apply_shell_redirect_policy(&shell_args.command);
        let permission_context = self.permission_context(shell_args, self.docker_sandbox.is_some());

        match self
            .security
            .check_shell_permission(&effective_command, &permission_context)
            .permission
        {
            Some(Permission::Allow) => {}
            Some(Permission::Deny { reason }) => anyhow::bail!("Command not allowed: {reason}"),
            Some(Permission::Ask { reason, warning }) => {
                let message =
                    warning.map_or(reason.clone(), |warning| format!("{reason}. {warning}"));
                anyhow::bail!(message);
            }
            None => anyhow::bail!("Shell permission check returned no decision"),
        }

        if self.security.bash_forbidden_paths_enabled()
            && let Some(path) = self.security.forbidden_path_argument(&effective_command)
        {
            anyhow::bail!("Path blocked by security policy: {path}");
        }

        if self.security.bash_redirects_enabled()
            && self.security.shell_redirect_policy == ShellRedirectPolicy::Strip
            && parse_command(&effective_command).info().is_some_and(|info| {
                info.redirects
                    .iter()
                    .any(|redirect| !redirect.is_fd_duplicate && redirect.target != "/dev/null")
            })
        {
            anyhow::bail!("Command not allowed: unsupported redirection target");
        }

        Ok(ShellExecutionPlan { effective_command })
    }
}

#[doc(hidden)]
pub fn is_valid_env_var_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

pub fn collect_allowed_shell_env_vars(security: &SecurityPolicy) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for key in SAFE_ENV_VARS
        .iter()
        .copied()
        .chain(PLATFORM_SAFE_ENV_VARS.iter().copied())
        .chain(security.shell_env_passthrough.iter().map(|s| s.as_str()))
    {
        let candidate = key.trim();
        if candidate.is_empty()
            || (!PLATFORM_SAFE_ENV_VARS.contains(&candidate) && !is_valid_env_var_name(candidate))
        {
            continue;
        }
        let identity =
            if cfg!(windows) { candidate.to_ascii_uppercase() } else { candidate.to_string() };
        if seen.insert(identity) {
            out.push(candidate.to_string());
        }
    }
    out
}

pub fn allowed_shell_env_value(var: &str) -> Option<String> {
    if var == "PATH" || (cfg!(windows) && var.eq_ignore_ascii_case("PATH")) {
        shell_command::effective_path_env()
    } else {
        shell_command::shell_profile_env_var(var)
    }
}

pub fn apply_allowed_shell_environment(
    cmd: &mut tokio::process::Command,
    security: &SecurityPolicy,
) {
    cmd.env_clear();

    for var in collect_allowed_shell_env_vars(security) {
        if let Some(val) = allowed_shell_env_value(&var) {
            cmd.env(&var, val);
        }
    }
    #[cfg(windows)]
    if allowed_shell_env_value("PATHEXT").is_none() {
        cmd.env("PATHEXT", ".COM;.EXE;.BAT;.CMD");
    }
}

#[doc(hidden)]
pub fn extract_command_argument(args: &serde_json::Value) -> Option<String> {
    if let Some(command) =
        args.get("command").and_then(|v| v.as_str()).map(str::trim).filter(|cmd| !cmd.is_empty())
    {
        return Some(command.to_string());
    }

    for alias in ["cmd", "script", "shell_command", "command_line", "bash", "sh", "input"] {
        if let Some(command) =
            args.get(alias).and_then(|v| v.as_str()).map(str::trim).filter(|cmd| !cmd.is_empty())
        {
            return Some(command.to_string());
        }
    }

    args.as_str().map(str::trim).filter(|cmd| !cmd.is_empty()).map(ToString::to_string)
}

#[doc(hidden)]
pub fn extract_description_argument(args: &serde_json::Value) -> Option<String> {
    args.get("description")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
}

#[doc(hidden)]
pub fn parse_timeout_ms(args: &serde_json::Value) -> anyhow::Result<Option<u64>> {
    match args.get("timeout") {
        None => Ok(None),
        Some(value) => {
            let timeout = value
                .as_u64()
                .or_else(|| value.as_i64().and_then(|value| u64::try_from(value).ok()))
                .ok_or_else(|| {
                    anyhow::anyhow!("'timeout' must be a positive integer in milliseconds")
                })?;

            if timeout == 0 {
                anyhow::bail!("'timeout' must be greater than 0");
            }

            Ok(Some(timeout))
        }
    }
}

#[doc(hidden)]
pub fn parse_yield_time_ms(args: &serde_json::Value, default_ms: u64) -> anyhow::Result<u64> {
    let value = match args.get("yield_time_ms") {
        None => default_ms,
        Some(value) => {
            value.as_u64().ok_or_else(|| anyhow::anyhow!("'yield_time_ms' must be an integer"))?
        }
    };
    if !(250..=30_000).contains(&value) {
        anyhow::bail!("'yield_time_ms' must be between 250 and 30000");
    }
    Ok(value)
}

fn resolve_workdir(raw: Option<&str>, security: &SecurityPolicy) -> anyhow::Result<PathBuf> {
    let requested = raw.map(str::trim).filter(|value| !value.is_empty());
    let candidate = match requested {
        Some(path) => {
            let path = PathBuf::from(path);
            if path.is_absolute() { path } else { security.workspace_dir.join(path) }
        }
        None => security.workspace_dir.clone(),
    };

    let resolved = candidate.canonicalize().unwrap_or(candidate);
    if !security.bash_security_enabled || security.is_resolved_path_allowed(&resolved) {
        Ok(resolved)
    } else {
        anyhow::bail!(security.resolved_path_violation_message(&resolved));
    }
}

#[doc(hidden)]
pub fn normalize_line_endings(output: String) -> String {
    output.replace("\r\n", "\n").replace('\r', "\n")
}

#[doc(hidden)]
pub fn merge_shell_output(stdout: &str, stderr: &str) -> String {
    match (stdout.trim_end(), stderr.trim_end()) {
        ("", "") => String::new(),
        ("", _) => stderr.to_string(),
        (_, "") => stdout.to_string(),
        _ => format!("{stdout}\n{stderr}"),
    }
}

#[doc(hidden)]
pub fn dedupe_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut unique = Vec::new();
    for path in paths {
        if !unique.iter().any(|existing| existing == &path) {
            unique.push(path);
        }
    }
    unique
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl<H: ContextHost> Tool for ShellTool<H> {
    fn name(&self) -> &str {
        "shell"
    }

    fn description(&self) -> &str {
        include_str!("./shell.txt")
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "description": self.command_description()
                },
                "description": {
                    "type": "string",
                    "description": "Describe the command's purpose in 5-10 words"
                },
                "timeout": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "Optional positive execution deadline in milliseconds; no default deadline."
                },
                "yield_time_ms": {
                    "type": "integer", "minimum": 250, "maximum": 30000, "default": DEFAULT_INITIAL_YIELD_TIME_MS,
                    "description": "Initial wait for command completion in milliseconds. Omit for ordinary commands. Set a shorter wait only when intentionally returning before completion."
                },
                "workdir": {
                    "type": "string",
                    "description": "Working directory for the command. Prefer this argument over cd."
                },
                "approved": {
                    "type": "boolean",
                    "description": "Set true only after actual user approval of this command; never self-authorize",
                    "default": false
                }
            },
            "required": ["command", "description"]
        })
    }

    async fn check_permissions(&self, input: &serde_json::Value) -> anyhow::Result<()> {
        let shell_args = self.parse_args(input)?;

        let _ = self.validate_execution_plan(&shell_args)?;
        Ok(())
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::new(
            "bash",
            format!("{}\n\n{}", self.description(), self.command_description()),
            self.parameters_schema(),
        )
        .with_display_name("bash")
        .with_aliases(["shell"])
        .with_read_only(false)
        .with_destructive(true)
        .with_concurrency_safe(false)
        .with_requires_user_interaction(false)
        .with_strict(true)
    }

    async fn call(
        &self,
        input: serde_json::Value,
    ) -> anyhow::Result<tool_types::ToolCallResult> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.call_session(input).await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = input;
            anyhow::bail!("Shell sessions require a native runtime")
        }
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let result = self.call(args).await?;
        Ok(ToolResult {
            success: result.is_success(),
            output: result.data["output"].as_str().unwrap_or_default().to_string(),
            error: result.data["error"].as_str().map(str::to_owned),
        })
    }
}

#[doc(hidden)]
pub fn tool_result_from_interpretation(
    interpretation: ExitInterpretation,
    stdout: String,
    stderr: String,
) -> ToolResult {
    let merged_output = merge_shell_output(&stdout, &stderr);
    match interpretation {
        ExitInterpretation::Success
        | ExitInterpretation::ConditionTrue
        | ExitInterpretation::DifferencesFound => {
            ToolResult { success: true, output: merged_output, error: None }
        }
        ExitInterpretation::NoMatches => ToolResult {
            success: true,
            output: append_note(merged_output, "[No matches found]"),
            error: None,
        },
        ExitInterpretation::PartialSuccess => ToolResult {
            success: true,
            output: append_note(merged_output, "[Command completed with partial success]"),
            error: None,
        },
        ExitInterpretation::ConditionFalse => ToolResult {
            success: true,
            output: append_note(merged_output, "[Condition evaluated to false]"),
            error: None,
        },
        ExitInterpretation::Error { message } => ToolResult {
            success: false,
            output: merged_output,
            error: Some(if stderr.is_empty() { message } else { format!("{message}: {stderr}") }),
        },
    }
}

#[doc(hidden)]
pub fn append_note(mut output: String, note: &str) -> String {
    if output.trim().is_empty() {
        note.to_string()
    } else {
        if !output.ends_with('\n') {
            output.push('\n');
        }
        output.push_str(note);
        output
    }
}

#[cfg(test)]
#[path = "../host_migration_31_tests.rs"]
mod host_migration_31_tests;
