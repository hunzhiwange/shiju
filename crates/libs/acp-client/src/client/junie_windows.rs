//! Full-access-only native Junie launch. Safe mode never falls back to the host.
use super::*;

pub(super) fn validate(client: &AcpClient) -> Result<(), AcpError> {
    acp_agent_registry::junie_windows::validate_access(
        client.full_access,
        client.permission_mode,
        client.desktop_workspace.is_some(),
        !client.mcp_servers.is_empty(),
        client.skill_mounts.is_some(),
    )
    .map_err(AcpError::Initialize)?;
    if client.agent_name != "junie"
        || client.config.args != ["--acp=true"]
        || client.config.env.len() != 2
        || !client.config.env.contains_key("VW_ACP_LAUNCH_REFERENCE")
        || !client.config.env.contains_key("SHIJU_JUNIE_CONFIG")
    {
        return Err(AcpError::Initialize(
            "Junie Windows requires a current workspace full access grant without MCP or skill mounts".into(),
        ));
    }
    Ok(())
}

pub(super) fn spawn(
    client: &AcpClient,
    directory: Option<&Path>,
) -> Result<ProcessHandles, AcpError> {
    validate(client)?;
    let lease = acp_agent_registry::junie_windows::verify(
        client.config.command.trim(),
        &client.config.args,
        &client.config.env,
    )
    .map_err(AcpError::Initialize)?;
    let actual = directory
        .ok_or_else(|| AcpError::Initialize("Missing Junie prompt workspace".into()))?
        .canonicalize()
        .map_err(AcpError::Spawn)?;
    let authorized =
        client.desktop_workspace.as_ref().unwrap().canonicalize().map_err(AcpError::Spawn)?;
    if actual != lease.workspace() || actual != authorized {
        return Err(AcpError::Initialize(
            "Junie prompt differs from its authorized workspace".into(),
        ));
    }
    let mut command =
        native_command(lease.command(), lease.arguments(), lease.workspace(), lease.state())?;
    let mut child = spawn_agent_process(&mut command).map_err(AcpError::Spawn)?;
    child.junie_launch = Some(lease);
    Ok(ProcessHandles { child, stderr_task: None })
}

fn native_command(
    executable: &Path,
    arguments: &[String],
    workspace: &Path,
    state: &Path,
) -> Result<tokio::process::Command, AcpError> {
    let system = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| AcpError::Initialize("Missing Windows system directory".into()))?;
    // No inherited Java agents, vendor keys, proxy settings or discovery roots.
    // Java properties, rather than HOME alone, control the bundled VM's home.
    let mut command = tokio::process::Command::new(executable);
    command
        .args(arguments)
        .current_dir(workspace)
        .env_clear()
        .env("SystemRoot", &system)
        .env("PATH", system.join("System32"))
        .env("HOME", state)
        .env("USERPROFILE", state)
        .env("LOCALAPPDATA", state)
        .env("APPDATA", state)
        .env("JUNIE_HOME", state.join("junie"))
        .env("TEMP", state)
        .env("TMP", state)
        .env("NO_PROXY", "127.0.0.1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    Ok(command)
}

#[cfg(test)]
#[path = "junie_windows_launch_tests.rs"]
mod tests;
