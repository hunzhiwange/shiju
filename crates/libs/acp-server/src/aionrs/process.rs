use super::{
    failure::{Reason, failure as protocol_failure},
    protocol::Frame,
};
use crate::server::BackendError;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout},
};

pub fn failure(_: impl std::fmt::Display) -> BackendError {
    // Do not echo upstream diagnostics, credentials, tool arguments or model payloads.
    BackendError::Internal(
        "aionrs transport or protocol failure; check the installed CLI revision".into(),
    )
}
fn decode_frame(bytes: &[u8]) -> Result<Frame, BackendError> {
    serde_json::from_slice(bytes).map_err(|_| protocol_failure(Reason::InvalidFrame))
}

/// State and snapshot roots must be private at creation, regardless of umask.
pub(super) fn private_directory_in(parent: Option<&Path>) -> std::io::Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    match parent {
        Some(parent) => builder.tempdir_in(parent),
        None => builder.tempdir(),
    }
}

fn prepare_home_config(home: &Path) -> std::io::Result<()> {
    use std::io::Write;
    let config = "[tools]\nauto_approve = false\nallow_list = []\n[session]\nenabled = false\n";
    let write = |path: &Path| -> std::io::Result<()> {
        let mut options = std::fs::OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(path)?.write_all(config.as_bytes())
    };
    write(&home.join(".aionrs.toml"))?;
    // dirs::config_dir differs on Linux, macOS and Windows. Populate all three.
    for relative in
        [".config/aionrs", "Library/Application Support/aionrs", "AppData/Roaming/aionrs"]
    {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        let directory = home.join(relative);
        builder.create(&directory)?;
        write(&directory.join("config.toml"))?;
    }
    Ok(())
}

pub(super) fn reviewed_ready(frame: Frame) -> bool {
    frame.kind == "ready"
        && frame.version.as_deref() == Some("0.2.11")
        && frame.capabilities.is_some_and(|c| c.tool_approval && c.current_mode == "default")
}

pub struct Process {
    #[cfg(unix)]
    pub mcp: Option<super::mcp::Broker>,
    pub child: Child,
    #[cfg(all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    pub(super) linux: Option<super::linux::Lease>,
    pub workspace: std::path::PathBuf,
    pub managed_skills: bool,
    pub skill_root: Option<std::path::PathBuf>,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    buffer: Vec<u8>,
    _home: tempfile::TempDir,
}
impl Process {
    pub async fn spawn(cwd: &Path) -> Result<Self, BackendError> {
        let managed = std::env::var_os("SHIJU_AIONRS_SANDBOX");
        // Linux installation is reviewed only for the private selected-model path.
        // Never start the installed engine through the unrestricted native fallback.
        if cfg!(target_os = "linux") && managed.is_none() {
            return Err(failure("Linux aionrs requires a managed model binding"));
        }
        let home = if managed.is_some() {
            let workspace = std::env::var_os("SHIJU_AIONRS_WORKSPACE")
                .ok_or_else(|| failure("missing workspace"))?;
            if cwd != Path::new(&workspace) {
                return Err(failure("wrong workspace"));
            }
            let state =
                std::env::var_os("SHIJU_AIONRS_STATE").ok_or_else(|| failure("missing state"))?;
            private_directory_in(Some(Path::new(&state)))
        } else {
            private_directory_in(None)
        }
        .map_err(failure)?;
        prepare_home_config(home.path()).map_err(failure)?;
        let sibling = std::env::current_exe().map_err(failure)?.with_file_name("aionrs");
        let skill_root = managed.as_ref().and_then(|_| {
            std::env::var_os("SHIJU_AIONRS_SKILL_ROOT").map(std::path::PathBuf::from)
        });
        #[allow(unused_mut)]
        let mut restricted_linux = false;
        #[cfg(all(
            target_os = "linux",
            target_env = "gnu",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        let mut linux = None;
        let mut command = if let Some(policy) = managed {
            if !sibling.is_file() {
                return Err(failure("missing managed engine"));
            }
            #[cfg(all(
                target_os = "linux",
                target_env = "gnu",
                any(target_arch = "x86_64", target_arch = "aarch64")
            ))]
            {
                if policy != std::ffi::OsStr::new("linux-restricted-stdio-v1") {
                    return Err(failure("invalid Linux launch binding"));
                }
                let (command, lease) = super::linux::Lease::engine(
                    &sibling,
                    cwd,
                    home.path(),
                    skill_root.as_deref(),
                    &std::env::var("BASE_URL").map_err(failure)?,
                    &std::env::var("API_KEY").map_err(failure)?,
                    &std::env::var("MODEL").map_err(failure)?,
                )?;
                linux = Some(lease);
                restricted_linux = true;
                command
            }
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            {
                let mut command = tokio::process::Command::new("/usr/bin/sandbox-exec");
                command.args([std::ffi::OsStr::new("-f"), &policy]).arg(sibling);
                command.env_clear();
                for key in ["API_KEY", "PROVIDER", "MODEL", "BASE_URL"] {
                    command.env(
                        key,
                        std::env::var_os(key).ok_or_else(|| failure("missing relay binding"))?,
                    );
                }
                if let Some(root) = &skill_root {
                    command
                        .env("SHIJU_AIONRS_READ_ONLY_SKILLS", "1")
                        .env("SHIJU_AIONRS_SKILL_ROOT", root);
                }
                command.env("PATH", "/usr/bin:/bin").env("NO_PROXY", "127.0.0.1,localhost");
                command
            }
            #[cfg(not(any(
                all(target_os = "macos", target_arch = "aarch64"),
                all(
                    target_os = "linux",
                    target_env = "gnu",
                    any(target_arch = "x86_64", target_arch = "aarch64")
                ),
            )))]
            {
                return Err(failure("unsupported managed engine platform"));
            }
        } else {
            let mut command = tokio::process::Command::new(if sibling.is_file() {
                sibling
            } else {
                "aionrs".into()
            });
            command.env_clear();
            for key in [
                "PATH",
                "SystemRoot",
                "WINDIR",
                "PATHEXT",
                "API_KEY",
                "PROVIDER",
                "MODEL",
                "BASE_URL",
                "ANTHROPIC_API_KEY",
                "ANTHROPIC_BASE_URL",
                "OPENAI_API_KEY",
                "OPENAI_BASE_URL",
            ] {
                if let Some(value) = std::env::var_os(key) {
                    command.env(key, value);
                }
            }
            command
        };
        if !restricted_linux {
            command
                .env("HOME", home.path())
                .env("USERPROFILE", home.path())
                .env("CFFIXED_USER_HOME", home.path())
                .env("TMPDIR", home.path())
                .env("XDG_CONFIG_HOME", home.path().join(".config"))
                .env("APPDATA", home.path().join("AppData/Roaming"))
                .args(["--json-stream", "--no-color", "--project-dir"])
                .arg(home.path())
                .current_dir(cwd);
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(unix)]
        if !restricted_linux {
            command.process_group(0);
        }
        let mut child = command.spawn().map_err(failure)?;
        let input = child.stdin.take().ok_or_else(|| failure("stdin"))?;
        let output = BufReader::new(child.stdout.take().ok_or_else(|| failure("stdout"))?);
        let mut process = Self {
            #[cfg(unix)]
            mcp: None,
            child,
            #[cfg(all(
                target_os = "linux",
                target_env = "gnu",
                any(target_arch = "x86_64", target_arch = "aarch64")
            ))]
            linux,
            workspace: cwd.to_path_buf(),
            managed_skills: skill_root.is_some(),
            skill_root: skill_root
                .map(|root| root.join(".aionrs/skills"))
                .filter(|root| root.is_dir()),
            input,
            output,
            buffer: Vec::new(),
            _home: home,
        };
        #[cfg(all(
            target_os = "linux",
            target_env = "gnu",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        if process.linux.is_some() {
            let socket = std::env::var_os("SHIJU_AIONRS_MCP")
                .ok_or_else(|| failure("missing host filesystem socket"))?;
            let token = std::env::var("SHIJU_AIONRS_MCP_TOKEN").map_err(failure)?;
            process.mcp = Some(super::mcp::Broker::start(socket.into(), token, cwd, vec![]).await?);
        }
        let ready = process.read().await?;
        if !reviewed_ready(ready) {
            return Err(failure("unsupported handshake"));
        }
        Ok(process)
    }
    pub async fn send(&mut self, value: serde_json::Value) -> Result<(), BackendError> {
        let mut bytes = serde_json::to_vec(&value).map_err(failure)?;
        bytes.push(b'\n');
        self.input.write_all(&bytes).await.map_err(failure)?;
        self.input.flush().await.map_err(failure)
    }
    pub async fn read(&mut self) -> Result<Frame, BackendError> {
        tokio::time::timeout(Duration::from_secs(180), async {
            // Bound each NDJSON frame without allowing read_line to allocate without limit.
            loop {
                let available = self.output.fill_buf().await
                    .map_err(|_| protocol_failure(Reason::Read))?;
                if available.is_empty() {
                    return Err(protocol_failure(Reason::Eof));
                }
                let end = available.iter().position(|b| *b == b'\n');
                let count = end.map_or(available.len(), |n| n + 1);
                if self.buffer.len() + count > 1024 * 1024 {
                    return Err(protocol_failure(Reason::OversizedFrame));
                }
                self.buffer.extend_from_slice(&available[..count]);
                self.output.consume(count);
                if end.is_some() {
                    let frame = decode_frame(&self.buffer);
                    self.buffer.clear();
                    return frame;
                }
            }
        })
        .await
        .map_err(|_| protocol_failure(Reason::FrameTimeout))?
    }
    #[cfg(unix)]
    pub async fn attach_mcp(
        &mut self,
        servers: Vec<agent_client_protocol::McpServer>,
    ) -> Result<(), BackendError> {
        let socket = std::env::var_os("SHIJU_AIONRS_MCP").ok_or_else(|| {
            BackendError::InvalidRequest("aionrs MCP requires the managed model relay".into())
        })?;
        let endpoint = std::env::var("BASE_URL").map_err(failure)?;
        let token = std::env::var("API_KEY").map_err(failure)?;
        let endpoint =
            endpoint.strip_suffix("/v1").ok_or_else(|| failure("invalid managed MCP relay"))?;
        #[cfg(all(
            target_os = "linux",
            target_env = "gnu",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        let endpoint = if self.linux.is_some() { "http://127.0.0.1:1" } else { endpoint };
        let broker_token = std::env::var("SHIJU_AIONRS_MCP_TOKEN").map_err(failure)?;
        let count = servers.len();
        if let Some(broker) = self.mcp.take() {
            broker.shutdown().await;
        }
        self.mcp = Some(
            super::mcp::Broker::start(socket.into(), broker_token, &self.workspace, servers)
                .await?,
        );
        for mount in 0..count {
            let name = format!("mount-{mount}");
            self.send(serde_json::json!({
                "type": "add_mcp_server",
                "name": name,
                "transport": "streamable-http",
                "url": format!("{endpoint}/shiju/aionrs/mcp/{mount}"),
                "headers": { "Authorization": format!("Bearer {token}") },
            }))
            .await?;
            let ready = tokio::time::timeout(Duration::from_secs(20), self.read())
                .await
                .map_err(failure)??;
            if ready.kind != "mcp_ready"
                || ready.name.as_deref() != Some(name.as_str())
                || ready.tools.as_ref().is_none_or(|tools| tools.is_empty())
            {
                return Err(failure("MCP discovery failed"));
            }
        }
        Ok(())
    }

    pub async fn kill(&mut self) {
        self.kill_tree();
        let _ = self.child.kill().await;
        let _ = self.child.wait().await;
        #[cfg(unix)]
        if let Some(broker) = self.mcp.take() {
            broker.shutdown().await;
        }
        #[cfg(all(
            target_os = "linux",
            target_env = "gnu",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        if let Some(lease) = &mut self.linux {
            lease.stop_relay().await;
        }
    }
    fn kill_tree(&mut self) {
        if let Some(id) = self.child.id() {
            #[cfg(unix)]
            // The child leads its own process group; never signal the host group.
            unsafe {
                libc::kill(-(id as i32), libc::SIGKILL);
            }
            #[cfg(windows)]
            {
                let _ = std::process::Command::new("taskkill")
                    .args(["/F", "/T", "/PID", &id.to_string()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.kill_tree();
    }
}

#[cfg(all(test, unix))]
#[path = "process_private_tests.rs"]
mod private_tests;
