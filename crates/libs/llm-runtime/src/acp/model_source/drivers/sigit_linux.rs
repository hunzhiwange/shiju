//! Read-only Linux route, reachable only after independent per-target approval.
use super::AcpLaunchProfile;
use agent_client_protocol::McpServer;
use std::{
    collections::HashMap,
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
};

pub(super) fn driver() -> Option<super::super::LinuxDriver> {
    if !super::super::super::LINUX_GNU
        || !acp_agent_registry::builtin_agent_install_supported("sigit")
    {
        return None;
    }
    Some(super::super::LinuxDriver {
        protocol: model_protocols::ModelProtocol::Chat,
        verify_host: |config| {
            anyhow::ensure!(
                config.args == ["--acp"]
                    && config
                        .env
                        .keys()
                        .all(|key| key == super::super::super::profile::REFERENCE_ENV),
                "siGit requires a fixed Linux read-only model launch"
            );
            acp_agent_registry::verify_reviewed_linux_host_entry(
                "sigit",
                &config.command,
                &config.args,
            )
            .map_err(anyhow::Error::msg)
        },
        configure: |profile, endpoint, _| configure(profile, endpoint),
    })
}

fn current_mcp_binding(profile: &AcpLaunchProfile) -> anyhow::Result<Option<(&Path, &str)>> {
    let socket = profile.sigit_mcp_unix_socket();
    let Some((servers, _)) =
        profile.managed_mcp.as_ref().filter(|(servers, _)| !servers.is_empty())
    else {
        anyhow::ensure!(socket.is_none(), "siGit MCP socket has no reviewed selection");
        return Ok(None);
    };
    anyhow::ensure!(
        acp_agent_registry::sigit_linux_unix_mcp_reviewed()
            && profile.managed_mcp_current.is_some(),
        "siGit Linux MCP requires a current reviewed selection"
    );
    profile.validate_managed_mcp()?;
    let socket = socket
        .filter(|path| path.is_absolute())
        .ok_or_else(|| anyhow::anyhow!("Missing siGit private Unix MCP socket"))?;
    let [McpServer::Http(service), ..] = servers.as_slice() else {
        anyhow::bail!("siGit Linux MCP requires the host HTTP projection");
    };
    let [header] = service.headers.as_slice() else {
        anyhow::bail!("Invalid siGit Linux MCP authentication");
    };
    let bearer = header
        .value
        .strip_prefix("Bearer ")
        .filter(|bearer| {
            header.name.eq_ignore_ascii_case("Authorization")
                && bearer.len() == 64
                && bearer.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
                && *bearer != profile.binding.bearer_token()
        })
        .ok_or_else(|| anyhow::anyhow!("Invalid siGit Linux MCP authentication"))?;
    Ok(Some((socket, bearer)))
}

pub(super) fn configure(profile: &mut AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
    let url = reqwest::Url::parse(endpoint)?;
    anyhow::ensure!(
        url.scheme() == "http"
            && url.host_str() == Some("127.0.0.1")
            && url.port().is_some_and(|port| port > 0)
            && url.path() == "/"
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "Invalid siGit private relay"
    );
    anyhow::ensure!(
        !profile.model_alias.is_empty() && profile.model_supports_tool_call,
        "siGit requires its selected model binding"
    );
    profile.bind_reviewed_linux_runtime("sigit")?;
    let launch = profile.directory().canonicalize()?;
    let root = launch.join("linux");
    anyhow::ensure!(
        Path::new(&profile.config().command) == root.join("package/sigit"),
        "siGit entry does not match its derived runtime directory"
    );
    for name in ["workspace", "config"] {
        fs::DirBuilder::new().mode(0o700).create(root.join(name))?;
    }
    let state_parent = if let Some(path) = profile.state_root.as_deref() {
        path.canonicalize()?
    } else {
        let path = launch.join("state");
        fs::DirBuilder::new().mode(0o700).create(&path)?;
        path
    };
    let reference = profile
        .config()
        .env
        .get(super::super::super::profile::REFERENCE_ENV)
        .and_then(|reference| reference.strip_prefix("vw-session-model:"))
        .filter(|reference| {
            !reference.is_empty() && reference.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .ok_or_else(|| anyhow::anyhow!("Invalid siGit state binding"))?;
    let parent = state_parent.join("acp-sigit-state");
    super::ensure_private_directory(&parent)?;
    let state = parent.join(reference);
    super::ensure_private_directory(&state)?;
    let mut model_config = serde_json::json!({
        "model": profile.model_alias,
        "token": profile.binding.bearer_token(),
    });
    let mut environment = HashMap::from([
        (
            "SHIJU_SIGIT_LINUX_ROOT".into(),
            root.to_str().ok_or_else(|| anyhow::anyhow!("Invalid siGit runtime root"))?.into(),
        ),
        ("SHIJU_SIGIT_RELAY".into(), endpoint.into()),
        (
            "SHIJU_SIGIT_STATE".into(),
            state.to_str().ok_or_else(|| anyhow::anyhow!("Invalid siGit state path"))?.into(),
        ),
    ]);
    if let Some((socket, bearer)) = current_mcp_binding(profile)? {
        model_config["mcp_token"] = bearer.into();
        environment.insert(
            "SHIJU_SIGIT_MCP_SOCKET".into(),
            socket.to_str().ok_or_else(|| anyhow::anyhow!("Invalid siGit MCP socket path"))?.into(),
        );
    }
    let bytes = serde_json::to_vec(&model_config)?;
    anyhow::ensure!(bytes.len() <= 4096, "siGit model binding exceeds its private config limit");
    let mut config = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(root.join("config/sigit.json"))?;
    config.write_all(&bytes)?;
    profile.overlay_environment(environment)?;
    Ok(())
}
