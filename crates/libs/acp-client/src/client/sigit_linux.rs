//! Request-owned siGit chat under the existing restricted GNU supervisor.
use super::{AcpClient, AcpError, AgentChild, PermissionMode, ProcessHandles};
use acp_host_io::isolated_stdio::{
    PrivateStdioRelay, RestrictedStdioPaths, prepare_restricted_stdio,
};
use std::{
    fs::{self, File, OpenOptions},
    net::{Ipv4Addr, SocketAddrV4},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

struct Lease {
    _stage: File,
    _relay: PrivateStdioRelay,
    _state: File,
}
impl crate::auggie_linux_io::ProcessLease for Lease {}

fn relay(endpoint: &str) -> Result<SocketAddrV4, AcpError> {
    let value = endpoint
        .strip_prefix("http://127.0.0.1:")
        .map(|value| value.strip_suffix('/').unwrap_or(value))
        .and_then(|port| port.parse::<u16>().ok())
        .filter(|port| *port != 0)
        .ok_or_else(|| AcpError::Initialize("Invalid siGit private relay endpoint".into()))?;
    Ok(SocketAddrV4::new(Ipv4Addr::LOCALHOST, value))
}

fn private_stage(root: &Path) -> Result<File, AcpError> {
    if !root.is_absolute() || root.canonicalize().map_err(AcpError::Spawn)? != root {
        return Err(AcpError::Initialize("siGit stage must be canonical".into()));
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(root)
        .map_err(AcpError::Spawn)?;
    let metadata = file.metadata().map_err(AcpError::Spawn)?;
    if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o7777 != 0o700 {
        return Err(AcpError::Initialize("siGit stage must be private and owned".into()));
    }
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(AcpError::Spawn(std::io::Error::last_os_error()));
    }
    Ok(file)
}

fn verify_config(config: &Path) -> Result<(), AcpError> {
    use std::io::Read;
    let entries = fs::read_dir(config)
        .map_err(AcpError::Spawn)?
        .collect::<std::io::Result<Vec<_>>>()
        .map_err(AcpError::Spawn)?;
    if entries.len() != 1 || entries[0].file_name() != "sigit.json" {
        return Err(AcpError::Initialize("Unexpected siGit private configuration".into()));
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(config.join("sigit.json"))
        .map_err(AcpError::Spawn)?;
    let metadata = file.metadata().map_err(AcpError::Spawn)?;
    if !metadata.is_file()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o7777 != 0o600
        || metadata.nlink() != 1
        || metadata.len() > 4096
    {
        return Err(AcpError::Initialize("Invalid private siGit configuration".into()));
    }
    let mut bytes = Vec::new();
    file.take(4097).read_to_end(&mut bytes).map_err(AcpError::Spawn)?;
    let value: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| AcpError::Initialize("Invalid siGit model binding".into()))?;
    if !value.as_object().is_some_and(|object| object.len() == 2)
        || !value["model"].as_str().is_some_and(|model| {
            !model.is_empty() && model.len() <= 256 && !model.chars().any(char::is_control)
        })
        || !value["token"].as_str().is_some_and(|token| {
            (32..=512).contains(&token.len())
                && token.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        })
    {
        return Err(AcpError::Initialize("Invalid siGit model binding".into()));
    }
    Ok(())
}

pub(super) fn spawn(
    client: &AcpClient,
    directory: Option<&Path>,
) -> Result<ProcessHandles, AcpError> {
    if client.full_access
        || client.permission_mode != PermissionMode::ApproveReads
        || client.config.args != ["--acp"]
        || !client.mcp_servers.is_empty()
        || client.skill_mounts.is_some()
        || client.config.env.keys().any(|key| {
            !matches!(
                key.as_str(),
                "VW_ACP_LAUNCH_REFERENCE"
                    | "SHIJU_SIGIT_LINUX_ROOT"
                    | "SHIJU_SIGIT_RELAY"
                    | "SHIJU_SIGIT_STATE"
                    | "VW_ACP_CONNECTION_RELAY"
            )
        })
    {
        return Err(AcpError::Initialize(
            "siGit Linux supports only its fixed read-only chat launch".into(),
        ));
    }
    // Registry checks the active lease and compiled complete output hashes.
    acp_agent_registry::verify_reviewed_linux_host_entry(
        "sigit",
        &client.config.command,
        &client.config.args,
    )
    .map_err(AcpError::Initialize)?;
    if !acp_agent_registry::is_linux_session_runtime_entry(
        "sigit",
        Path::new(&client.config.command),
    ) {
        return Err(AcpError::Initialize("siGit requires its request-derived executable".into()));
    }
    let root = client
        .config
        .env
        .get("SHIJU_SIGIT_LINUX_ROOT")
        .map(PathBuf::from)
        .ok_or_else(|| AcpError::Initialize("Missing siGit private runtime root".into()))?;
    if Path::new(&client.config.command) != root.join("package/sigit")
        || directory.is_some_and(|path| root.starts_with(path))
    {
        return Err(AcpError::Initialize(
            "siGit executable or workspace overlaps its private stage".into(),
        ));
    }
    let stage = private_stage(&root)?;
    let workspace = root.join("workspace");
    if fs::read_dir(&workspace).map_err(AcpError::Spawn)?.next().is_some() {
        return Err(AcpError::Initialize(
            "siGit read-only chat requires an empty staged workspace".into(),
        ));
    }
    let config = root.join("config");
    verify_config(&config)?;
    let state = client
        .config
        .env
        .get("SHIJU_SIGIT_STATE")
        .map(PathBuf::from)
        .ok_or_else(|| AcpError::Initialize("Missing siGit session state".into()))?;
    let reference = client
        .config
        .env
        .get("VW_ACP_LAUNCH_REFERENCE")
        .and_then(|reference| reference.strip_prefix("vw-session-model:"))
        .filter(|reference| {
            !reference.is_empty() && reference.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .ok_or_else(|| AcpError::Initialize("Invalid siGit session reference".into()))?;
    if state.file_name().and_then(|name| name.to_str()) != Some(reference)
        || state.parent().and_then(Path::file_name).and_then(|name| name.to_str())
            != Some("acp-sigit-state")
    {
        return Err(AcpError::Initialize("siGit state belongs to another session binding".into()));
    }
    let state_lease = private_stage(&state)?;
    let libraries = root.join("libraries");
    let package = root.join("package");
    let loader =
        if cfg!(target_arch = "x86_64") { "ld-linux-x86-64.so.2" } else { "ld-linux-aarch64.so.1" };
    let endpoint = client
        .config
        .env
        .get("SHIJU_SIGIT_RELAY")
        .ok_or_else(|| AcpError::Initialize("Missing siGit private model relay".into()))?;
    let relay = PrivateStdioRelay::start(relay(endpoint)?).map_err(AcpError::Spawn)?;
    let paths = RestrictedStdioPaths {
        state: Some(&state),
        config: Some(&config),
        package: Some(&package),
        libraries: Some(&libraries),
        model_socket: Some(relay.socket_path()),
        threads_only: true,
        ..RestrictedStdioPaths::new(&workspace)
    };
    let mut command = prepare_restricted_stdio(
        &libraries.join(loader),
        &[
            "--inhibit-cache".into(),
            "--library-path".into(),
            "/app/libraries".into(),
            "/app/package/sigit".into(),
            "--acp".into(),
        ],
        paths,
    )
    .map_err(AcpError::Spawn)?;
    command
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let child = command.spawn().map_err(AcpError::Spawn)?;
    Ok(ProcessHandles {
        child: AgentChild::with_auggie(
            child,
            Lease { _stage: stage, _relay: relay, _state: state_lease },
        ),
        stderr_task: None,
    })
}

#[cfg(test)]
#[path = "sigit_linux_tests.rs"]
mod tests;
