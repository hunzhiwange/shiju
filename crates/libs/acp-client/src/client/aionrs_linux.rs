//! Launch only the reviewed host bridge; it isolates every supplier/MCP process.
use super::{AcpClient, AcpError, AgentChild, PermissionMode, ProcessHandles};
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    process::Stdio,
};

struct Lease {
    _stage: File,
}
impl crate::auggie_linux_io::ProcessLease for Lease {}

fn invalid() -> AcpError {
    AcpError::Initialize("Invalid AionRS private reviewed bridge launch".into())
}

fn private_directory(path: &Path) -> Result<File, AcpError> {
    if !path.is_absolute() || path.canonicalize().map_err(AcpError::Spawn)? != path {
        return Err(invalid());
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(path)
        .map_err(AcpError::Spawn)?;
    let info = file.metadata().map_err(AcpError::Spawn)?;
    if info.uid() != unsafe { libc::geteuid() } || info.mode() & 0o7777 != 0o700 {
        return Err(invalid());
    }
    Ok(file)
}

fn binding_paths(
    command: &Path,
    env: &HashMap<String, String>,
    directory: &Path,
) -> Result<PathBuf, AcpError> {
    const KEYS: &[&str] = &[
        "VW_ACP_LAUNCH_REFERENCE",
        "SHIJU_AIONRS_SANDBOX",
        "SHIJU_AIONRS_MCP",
        "SHIJU_AIONRS_MCP_TOKEN",
        "SHIJU_AIONRS_STATE",
        "SHIJU_AIONRS_SKILL_ROOT",
        "SHIJU_AIONRS_WORKSPACE",
        "SHIJU_AIONRS_WRITE_ROOT",
        "API_KEY",
        "BASE_URL",
        "MODEL",
        "PROVIDER",
        "VW_ACP_CONNECTION_RELAY",
    ];
    if env.keys().any(|key| !KEYS.contains(&key.as_str()))
        || env.get("SHIJU_AIONRS_SANDBOX").map(String::as_str) != Some("linux-restricted-stdio-v1")
        || env.get("PROVIDER").map(String::as_str) != Some("openai")
        || !env
            .get("VW_ACP_LAUNCH_REFERENCE")
            .and_then(|r| r.strip_prefix("vw-session-model:"))
            .is_some_and(|r| r.len() == 64 && r.bytes().all(|b| b.is_ascii_hexdigit()))
        || !command.is_absolute()
        || command.canonicalize().map_err(AcpError::Spawn)? != command
        || command.file_name().and_then(|n| n.to_str()) != Some("aionrs-acp")
        || command.parent().and_then(Path::file_name).and_then(|n| n.to_str()) != Some("linux")
    {
        return Err(invalid());
    }
    let root = command.parent().and_then(Path::parent).ok_or_else(invalid)?;
    let required = |key: &str| env.get(key).map(PathBuf::from).ok_or_else(invalid);
    let workspace = required("SHIJU_AIONRS_WORKSPACE")?;
    let write = required("SHIJU_AIONRS_WRITE_ROOT")?;
    if workspace != directory
        || workspace.canonicalize().map_err(AcpError::Spawn)? != workspace
        || !workspace.is_dir()
        || root.starts_with(&workspace)
        || workspace.starts_with(root)
        || write.canonicalize().map_err(AcpError::Spawn)? != write
        || !write.is_dir()
        || !write.starts_with(&workspace)
        || required("SHIJU_AIONRS_STATE")? != root.join("state")
        || required("SHIJU_AIONRS_SKILL_ROOT")? != root.join("skills")
        || required("SHIJU_AIONRS_MCP")? != root.join("state/m")
    {
        return Err(invalid());
    }
    for key in ["API_KEY", "SHIJU_AIONRS_MCP_TOKEN"] {
        if !env.get(key).is_some_and(|value| {
            value.len() == 64
                && value.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        }) {
            return Err(invalid());
        }
    }
    if !env
        .get("MODEL")
        .is_some_and(|v| !v.trim().is_empty() && v.len() <= 256 && !v.chars().any(char::is_control))
    {
        return Err(invalid());
    }
    // Parse only the fixed loopback endpoint produced by the session model relay.
    if !env
        .get("BASE_URL")
        .and_then(|value| value.strip_prefix("http://127.0.0.1:"))
        .and_then(|value| value.strip_suffix("/v1"))
        .and_then(|port| port.parse::<u16>().ok())
        .is_some_and(|port| port != 0)
    {
        return Err(invalid());
    }
    Ok(root.to_owned())
}

pub(super) fn spawn(
    client: &AcpClient,
    directory: Option<&Path>,
) -> Result<ProcessHandles, AcpError> {
    if !client.managed_aionrs()
        || !client.config.args.is_empty()
        || client.full_access
        || client.permission_mode != PermissionMode::ApproveReads
        || client.non_interactive_permissions.is_some()
    {
        return Err(invalid());
    }
    let workspace =
        client.config.env.get("SHIJU_AIONRS_WORKSPACE").map(PathBuf::from).ok_or_else(invalid)?;
    let directory = directory.unwrap_or(&workspace);
    let command = Path::new(&client.config.command);
    let root = binding_paths(command, &client.config.env, directory)?;
    if !client
        .desktop_workspace
        .as_ref()
        .and_then(|p| p.canonicalize().ok())
        .is_some_and(|scope| workspace.starts_with(scope))
        || !acp_agent_registry::is_linux_session_runtime_entry("aionrs", command)
    {
        return Err(invalid());
    }
    // This rejects forged paths, expired leases and changes to any bridge sibling.
    acp_agent_registry::verify_reviewed_linux_host_entry("aionrs", &client.config.command, &[])
        .map_err(AcpError::Initialize)?;
    let stage = private_directory(&root)?;
    private_directory(&root.join("state"))?;
    private_directory(&root.join("skills"))?;
    if unsafe { libc::flock(stage.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(AcpError::Spawn(std::io::Error::last_os_error()));
    }
    let mut process = tokio::process::Command::new(command);
    process
        .env_clear()
        .envs(
            client.config.env.iter().filter(|(key, _)| key.as_str() != crate::CONNECTION_RELAY_ENV),
        )
        .env("HOME", root.join("state"))
        .env("TMPDIR", root.join("state"))
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "C.UTF-8")
        .current_dir(&workspace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    // Only the trusted reviewed bridge runs on the host. Its supplier engine and
    // independent MCP workers must continue through their restricted launchers.
    unsafe {
        process.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let child = process.spawn().map_err(AcpError::Spawn)?;
    Ok(ProcessHandles {
        child: AgentChild::with_auggie(child, Lease { _stage: stage }),
        stderr_task: None,
    })
}

#[cfg(test)]
#[path = "aionrs_linux_tests.rs"]
mod tests;
