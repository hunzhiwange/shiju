//! Request-owned siGit chat under the existing restricted GNU supervisor.
use super::{AcpClient, AcpError, AgentChild, PermissionMode, ProcessHandles};
use acp_host_io::isolated_stdio::{
    PrivateStdioRelay, RestrictedStdioPaths, prepare_restricted_stdio,
};
use agent_client_protocol::McpServer;
use std::{
    fs::{self, File, OpenOptions},
    net::{Ipv4Addr, SocketAddrV4},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

const MCP_SOCKET_ENV: &str = "SHIJU_SIGIT_MCP_SOCKET";

struct Lease {
    _stage: File,
    _relay: PrivateStdioRelay,
    _state: File,
    _skills: Option<std::sync::Arc<dyn crate::SigitSkillSnapshot>>,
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

fn valid_mcp_projection(servers: &[McpServer], token: &str) -> bool {
    let authorization = format!("Bearer {token}");
    let mut names = std::collections::HashSet::new();
    servers.len() <= 16
        && servers.iter().all(|server| {
            let McpServer::Http(server) = server else { return false };
            let [header] = server.headers.as_slice() else { return false };
            !server.name.is_empty()
                && server.name.len() <= 64
                && server
                    .name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                && names.insert(server.name.as_str())
                && server.url == format!("http://127.0.0.1:1/shiju-vtcode-mcp/{}", server.name)
                && header.name.eq_ignore_ascii_case("Authorization")
                && header.value == authorization
        })
}

fn verify_config(config: &Path, servers: &[McpServer], skills: &[PathBuf]) -> Result<(), AcpError> {
    use std::io::Read;
    if !servers.is_empty() && !skills.is_empty() {
        return Err(AcpError::Initialize(
            "siGit Linux Skill snapshot and Unix MCP require separate reviewed launches".into(),
        ));
    }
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
    let expected_fields = 2 + (!servers.is_empty() as usize) + (!skills.is_empty() as usize);
    if !value.as_object().is_some_and(|object| object.len() == expected_fields)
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
    if !servers.is_empty()
        && !value["mcp_token"].as_str().is_some_and(|token| {
            value["token"].as_str() != Some(token)
                && token.len() == 64
                && token.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
                && valid_mcp_projection(servers, token)
        })
    {
        return Err(AcpError::Initialize("Invalid siGit private MCP projection".into()));
    }
    if !skills.is_empty() {
        let selection = serde_json::to_value(skills)
            .map_err(|_| AcpError::Initialize("Invalid siGit private Skill selection".into()))?;
        if value.get("skill_directories") != Some(&selection) {
            return Err(AcpError::Initialize("Invalid siGit private Skill selection".into()));
        }
    }
    Ok(())
}

fn selected_skills(client: &AcpClient) -> Result<Vec<PathBuf>, AcpError> {
    let Some(access) = &client.sigit_skill else { return Ok(Vec::new()) };
    let directories = access.snapshot.selected_sandbox_directories().map_err(AcpError::Spawn)?;
    let root = Path::new(acp_host_io::isolated_stdio::RESTRICTED_STDIO_SKILLS);
    let mut names = std::collections::HashSet::new();
    if directories.is_empty()
        || directories.len() > 100
        || !directories.iter().all(|path| {
            path.file_name().and_then(|name| name.to_str()).is_some_and(|name| {
                super::super::sigit_skill::valid_name(name)
                    && path.as_os_str() == root.join(name).as_os_str()
                    && names.insert(name)
            })
        })
    {
        return Err(AcpError::Initialize("Invalid siGit selected Skill directories".into()));
    }
    Ok(directories)
}

fn launch_root(client: &AcpClient) -> Result<&Path, AcpError> {
    client
        .config
        .env
        .get("SHIJU_SIGIT_LINUX_ROOT")
        .map(Path::new)
        .ok_or_else(|| AcpError::Initialize("Missing siGit private runtime root".into()))
}

fn mcp_projection_socket(client: &AcpClient) -> Result<Option<&Path>, AcpError> {
    let socket = client.config.env.get(MCP_SOCKET_ENV).map(Path::new);
    if client.mcp_servers.is_empty() && socket.is_none() {
        return Ok(None);
    }
    if client.mcp_servers.is_empty()
        || client.config.args != ["--acp"]
        || client.full_access
        || client.permission_mode != PermissionMode::ApproveReads
        || client.skill_mounts.is_some()
        || client.permission_confirmation.is_none()
        || client.non_interactive_permissions.is_some()
        || client.managed_mcp_approval.is_none()
        || socket.is_none_or(|path| !path.is_absolute())
    {
        return Err(AcpError::Initialize(
            "siGit Linux does not support MCP without a reviewed private Unix projection and interactive approval".into(),
        ));
    }
    Ok(socket)
}

pub(in crate::client) fn validate_session_mcp(client: &AcpClient) -> Result<(), AcpError> {
    if !acp_agent_registry::sigit_linux_unix_mcp_reviewed() {
        return Err(AcpError::Initialize(
            "siGit Linux does not support MCP without its independently reviewed runtime".into(),
        ));
    }
    mcp_projection_socket(client)?;
    verify_config(
        &launch_root(client)?.join("config"),
        &client.mcp_servers,
        &selected_skills(client)?,
    )
}

pub(super) fn spawn(
    client: &AcpClient,
    directory: Option<&Path>,
) -> Result<ProcessHandles, AcpError> {
    if client.full_access
        || client.permission_mode != PermissionMode::ApproveReads
        || client.config.args != ["--acp"]
        || client.skill_mounts.is_some()
        || (client.sigit_skill.is_some()
            && (client.permission_confirmation.is_none()
                || client.non_interactive_permissions.is_some()))
        || client.config.env.keys().any(|key| {
            !matches!(
                key.as_str(),
                "VW_ACP_LAUNCH_REFERENCE"
                    | "SHIJU_SIGIT_LINUX_ROOT"
                    | "SHIJU_SIGIT_RELAY"
                    | "SHIJU_SIGIT_STATE"
                    | "VW_ACP_CONNECTION_RELAY"
                    | MCP_SOCKET_ENV
            )
        })
    {
        return Err(AcpError::Initialize(
            "siGit Linux supports only its fixed read-only chat launch".into(),
        ));
    }
    let mcp_socket = mcp_projection_socket(client)?;
    let root = launch_root(client)?;
    let command = Path::new(&client.config.command);
    if command != root.join("package/sigit") || directory.is_some_and(|path| root.starts_with(path))
    {
        return Err(AcpError::Initialize(
            "siGit executable or workspace overlaps its private stage".into(),
        ));
    }
    let args = &client.config.args;
    if client.sigit_skill.is_some() {
        acp_agent_registry::verify_sigit_linux_skill_snapshot_launch(command, args)
    } else if mcp_socket.is_some() {
        acp_agent_registry::verify_sigit_linux_unix_mcp_launch(command, args)
    } else {
        acp_agent_registry::agent_registry::verify_active_linux_session_runtime(
            "sigit", command, args,
        )
    }
    .map_err(AcpError::Initialize)?;
    let stage = private_stage(root)?;
    let workspace = root.join("workspace");
    if fs::read_dir(&workspace).map_err(AcpError::Spawn)?.next().is_some() {
        return Err(AcpError::Initialize(
            "siGit read-only chat requires an empty staged workspace".into(),
        ));
    }
    let config = root.join("config");
    verify_config(&config, &client.mcp_servers, &selected_skills(client)?)?;
    let skills = client
        .sigit_skill
        .as_ref()
        .map(|access| access.snapshot.mount_source())
        .transpose()
        .map_err(AcpError::Spawn)?;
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
        skills,
        config: Some(&config),
        package: Some(&package),
        libraries: Some(&libraries),
        model_socket: Some(relay.socket_path()),
        // The request's launch profile owns and revokes the MCP listener.
        mcp_socket,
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
            Lease {
                _stage: stage,
                _relay: relay,
                _state: state_lease,
                _skills: client.sigit_skill.as_ref().map(|access| access.snapshot.clone()),
            },
        ),
        stderr_task: None,
    })
}

#[cfg(test)]
#[path = "sigit_linux_tests.rs"]
mod tests;
