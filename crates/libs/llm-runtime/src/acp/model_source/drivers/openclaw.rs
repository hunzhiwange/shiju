use super::AcpLaunchProfile;
use acp_types::PermissionMode;
use agent_client_protocol::{McpServer, McpServerStdio};
use serde_json::{Map, Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use vw_api_acp_model::acp_model_source::AcpModelSource;

pub(crate) const RESTRICTED_ENV: &str = "SHIJU_OPENCLAW_RESTRICTED";
const NATIVE_SKILL_WORKSPACE_ENV: &str = "SHIJU_OPENCLAW_NATIVE_SKILL_WORKSPACE";
const LINUX_GNU: bool = cfg!(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
));

/// OpenClaw 2026.10.10 ACP is only a bridge. Put the provider on an owned
/// foreground Gateway, and bind the bridge explicitly to its fresh loopback port.
pub fn configure(
    profile: &mut AcpLaunchProfile,
    endpoint: &str,
    workspace: &str,
) -> anyhow::Result<()> {
    configure_with_mcp(profile, endpoint, workspace, &Map::new())
}

pub(crate) fn configure_with_mcp(
    profile: &mut AcpLaunchProfile,
    endpoint: &str,
    workspace: &str,
    mcp: &Map<String, Value>,
) -> anyhow::Result<()> {
    if !mcp.is_empty() {
        acp_agent_registry::verify_openclaw_mcp_executable(&profile.config().command)
            .map_err(anyhow::Error::msg)?;
    }
    anyhow::ensure!(
        profile.config().args == ["acp"],
        "OpenClaw requires native ACP without Gateway overrides"
    );
    anyhow::ensure!(
        Path::new(&profile.config().command).file_name().is_some_and(|name| name == "openclaw"),
        "OpenClaw requires the installed native executable"
    );
    anyhow::ensure!(
        !profile.config().env.keys().any(|key| key.to_ascii_uppercase().starts_with("OPENCLAW_")
            || key == "NODE_OPTIONS"
            || key.starts_with("VW_OPENCLAW_")),
        "conflicting OpenClaw configuration"
    );
    let url = reqwest::Url::parse(endpoint)
        .map_err(|_| anyhow::anyhow!("invalid OpenClaw model relay"))?;
    anyhow::ensure!(
        url.scheme() == "http"
            && url.host_str() == Some("127.0.0.1")
            && url.port().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none(),
        "OpenClaw requires an owned loopback relay"
    );
    anyhow::ensure!(
        !profile.model_alias.is_empty() && !profile.model_alias.contains(['\0', '$', '{', '}']),
        "OpenClaw requires a literal selected model"
    );
    let restricted = profile.config().env.get(RESTRICTED_ENV).is_some_and(|value| value == "1");
    if restricted {
        anyhow::ensure!(
            cfg!(all(target_os = "macos", target_arch = "aarch64"))
                && mcp.is_empty()
                && profile.config().env.keys().all(|key| matches!(
                    key.as_str(), RESTRICTED_ENV | "VW_ACP_LAUNCH_REFERENCE" | "SHIJU_OPENCLAW_SKILL_ROOT"
                )),
            "Invalid restricted OpenClaw configuration"
        );
        acp_agent_registry::verify_openclaw_restricted_executable(&profile.config().command)
            .map_err(anyhow::Error::msg)?;
    }
    // The v3 scanner can combine the session projection with a physical
    // workspace skills root. Older scanners keep their original behavior.
    let native_skill_workspace = if LINUX_GNU
        && !mcp.is_empty()
        && profile.config().env.contains_key("SHIJU_OPENCLAW_SKILL_ROOT")
        && acp_agent_registry::verify_openclaw_restricted_executable(&profile.config().command).is_ok()
    {
        let workspace = Path::new(workspace);
        anyhow::ensure!(
            workspace.is_absolute() && workspace.is_dir(),
            "Invalid OpenClaw workspace"
        );
        Some(
            workspace
                .canonicalize()?
                .into_os_string()
                .into_string()
                .map_err(|_| anyhow::anyhow!("Invalid OpenClaw workspace encoding"))?,
        )
    } else {
        None
    };
    let state = if restricted { profile.directory().join("native") } else { state_directory(profile)? };
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| anyhow::anyhow!("OpenClaw Gateway token entropy unavailable"))?;
    let gateway_token = hex::encode(bytes);
    let token_file = profile.write_config("gateway-token", gateway_token.as_bytes())?;
    let mut config = json!({
        "gateway": {"mode":"local", "bind":"loopback", "port":address.port(),
            "auth":{"mode":"token","token":"${VW_OPENCLAW_GATEWAY_TOKEN}"},
            "controlUi":{"enabled":false}},
        "session":{"store":state.join("{agentId}/sessions.json")},
        "discovery":{"mdns":{"mode":"off"}}, "browser":{"enabled":false},
        "plugins":{"enabled":false},
        "agents":{"defaults":{"workspace": native_skill_workspace.as_deref().unwrap_or(workspace),
            "model":{"primary":format!("session-provider/{}",profile.model_alias),"fallbacks":[]},
            "imageModel":{"primary":format!("session-provider/{}",profile.model_alias),"fallbacks":[]},
            "subagents":{"model":format!("session-provider/{}",profile.model_alias)},
            "heartbeat":{"every":"0m"}, "skipBootstrap":true}},
        "models":{"mode":"replace","providers":{"session-provider":{
            "baseUrl":format!("{endpoint}/v1"), "apiKey":"${VW_OPENCLAW_RELAY_TOKEN}",
            "api":"openai-completions", "models":[{"id":profile.model_alias,"name":"Session model",
                "contextWindow":profile.model_context_limit.max(16000), "maxTokens":profile.model_output_limit.max(1),
                "reasoning":false,"input":profile.model_input_modalities()}]
        }}}
    });
    if restricted {
        config["skills"] = json!({"load": {"watch": false}});
        profile.write_config("openclaw-draft.json", &serde_json::to_vec(&config)?)?;
        return profile.overlay_environment(HashMap::from([(
            "VW_OPENCLAW_RELAY_TOKEN".into(), profile.binding.bearer_token().to_owned(),
        )]));
    }
    if !mcp.is_empty() {
        config["mcp"] = json!({"servers": mcp});
        config["tools"] = json!({"toolSearch": false});
    }
    let config_file = profile.write_config("openclaw.json", &serde_json::to_vec(&config)?)?;
    profile.overlay_environment(HashMap::from([
        ("OPENCLAW_STATE_DIR".into(), profile.directory().to_string_lossy().into_owned()),
        ("OPENCLAW_CONFIG_PATH".into(), config_file.to_string_lossy().into_owned()),
        ("OPENCLAW_SKIP_CHANNELS".into(), "1".into()),
        ("OPENCLAW_SKIP_CANVAS_HOST".into(), "1".into()),
        ("NODE_OPTIONS".into(), String::new()),
        ("VW_OPENCLAW_GATEWAY_TOKEN".into(), gateway_token),
        ("VW_OPENCLAW_RELAY_TOKEN".into(), profile.binding.bearer_token().to_owned()),
    ]))?;
    profile.append_arguments(&[
        "--url".into(),
        format!("ws://{address}"),
        "--token-file".into(),
        token_file.to_string_lossy().into_owned(),
        "--no-prefix-cwd".into(),
        "--session".into(),
        format!("agent:main:acp-{}", state.file_name().unwrap().to_string_lossy()),
    ])?;
    let mut command = shell_command::std_command(&profile.config().command);
    command.args(["gateway", "run", "--port", &address.port().to_string(), "--bind", "loopback"]);
    command.env_clear();
    for key in ["PATH", "HOME", "TMPDIR", "SystemRoot"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    // The Gateway uses the same runtime PATH as the ACP bridge, including
    // interpreters required by native CLI launch scripts in desktop sessions.
    shell_command::apply_augmented_path_std_command(&mut command);
    command.envs(profile.config().env.iter().filter(|(key, _)| {
        key.starts_with("OPENCLAW_")
            || key.starts_with("VW_OPENCLAW_")
            || key.as_str() == "SHIJU_OPENCLAW_SKILL_ROOT"
            || key.as_str() == "NODE_OPTIONS"
    }));
    if let Some(workspace) = native_skill_workspace {
        command.env(NATIVE_SKILL_WORKSPACE_ENV, workspace);
    }
    drop(listener); // OpenClaw does not accept an inherited listening socket.
    profile.gateway = Some(super::super::gateway::OwnedGateway::new(command, address));
    Ok(())
}

fn state_directory(profile: &AcpLaunchProfile) -> anyhow::Result<PathBuf> {
    let root = profile.state_root.as_deref().unwrap_or(profile.directory());
    state_directory_for_identity(root, profile.binding.identity())
}

fn state_directory_for_identity(
    root: &Path,
    identity: &model_transport::RelayIdentity,
) -> anyhow::Result<PathBuf> {
    anyhow::ensure!(root.is_absolute() && root.is_dir(), "invalid OpenClaw state root");
    // Hold the verified root and each private child while creating the next one.
    // Existing directories are checked without repairing their permissions.
    #[cfg(windows)]
    let mut guards = vec![
        config_runtime_paths::windows_private_dir::DirectoryGuard::open_private(root, false)?,
    ];
    use sha2::Digest;
    let reference = hex::encode(sha2::Sha256::digest(serde_json::to_vec(&json!({
        "tenant":identity.tenant,"project":identity.project,"session":identity.session,"source":"session_model"
    }))?));
    let mut path = root.to_path_buf();
    for part in ["acp-openclaw-state", &reference] {
        path.push(part);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
            match std::fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error.into()),
            }
            let metadata = path.symlink_metadata()?;
            anyhow::ensure!(
                metadata.is_dir()
                    && !metadata.file_type().is_symlink()
                    && metadata.permissions().mode() & 0o777 == 0o700
                    && metadata.uid() == unsafe { libc::geteuid() },
                "insecure OpenClaw state directory"
            );
        }
        #[cfg(windows)]
        guards.push(config_runtime_paths::windows_private_dir::DirectoryGuard::open_private(
            &path, true,
        )?);
        #[cfg(not(any(unix, windows)))]
        anyhow::bail!("OpenClaw private state ACL verification unavailable");
    }
    Ok(path)
}

/// The private Gateway executes native MCP tools without ACP permission callbacks.
/// Only an already unrestricted host request can move its selected servers there.
/// ACP's session tool inventory is sent as Claude metadata. OpenClaw's service
/// selection comes from the host-resolved MCP defaults.
pub(crate) fn project_mcp<S>(
    options: &crate::acp::options::ParsedAcpOptions<S>,
    source: AcpModelSource,
) -> anyhow::Result<Map<String, Value>> {
    let mut servers = Map::new();
    if options.mcp_servers.is_empty() {
        return Ok(servers);
    }
    anyhow::ensure!(
        source == AcpModelSource::SessionModel,
        "OpenClaw MCP requires an owned session-model Gateway"
    );
    anyhow::ensure!(
        options.full_access
            && matches!(options.permission_mode, None | Some(PermissionMode::ApproveAll))
            && options.non_interactive_permissions.is_none(),
        "OpenClaw native MCP requires full access without non-interactive approval restrictions"
    );
    anyhow::ensure!(
        !(LINUX_GNU || cfg!(windows))
            || !options
                .session_options
                .as_ref()
                .is_some_and(|options| options.allowed_tools.is_some()),
        "OpenClaw native MCP cannot enforce the session tool allowlist"
    );
    for server in &options.mcp_servers {
        let McpServer::Stdio(server) = server else {
            anyhow::bail!("OpenClaw managed MCP supports only stdio");
        };
        let command = server.command.to_str().filter(|command| literal_mcp_value(command));
        anyhow::ensure!(
            command.is_some()
                && server.command.is_absolute()
                && server.args.iter().all(|arg| literal_mcp_value(arg)),
            "OpenClaw managed stdio MCP requires a literal absolute command and arguments"
        );
        anyhow::ensure!(
            !server.name.is_empty()
                && server
                    .name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')),
            "OpenClaw managed MCP server name is invalid"
        );
        let mut entry = json!({"transport":"stdio", "command":command, "args":server.args});
        if !server.env.is_empty() {
            let browse_root = std::env::home_dir()
                .map(|home| config_runtime_paths::home_config_dir(home).join("bin/browse"));
            anyhow::ensure!(
                browse_root.as_deref().is_some_and(|root| preserves_managed_browse_update_guard(server, root)),
                "OpenClaw managed stdio MCP rejects environment overrides outside the managed Browse update guard"
            );
            entry["env"] = json!({"OPENCODE_BROWSER_AUTO_UPDATE":"off"});
        }
        anyhow::ensure!(
            servers.insert(server.name.clone(), entry).is_none(),
            "OpenClaw managed MCP server names must be unique"
        );
    }
    Ok(servers)
}

fn preserves_managed_browse_update_guard(server: &McpServerStdio, root: &Path) -> bool {
    let [guard] = server.env.as_slice() else { return false };
    let Ok(relative) = server.command.strip_prefix(root) else { return false };
    let mut components = relative.components();
    let (Some(std::path::Component::Normal(version)), Some(std::path::Component::Normal(binary)), None) =
        (components.next(), components.next(), components.next())
    else { return false };
    cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && server.name == "browse"
        && server.args == ["mcp"]
        && binary == "browse"
        && version.to_str().is_some_and(|version| {
            version.strip_prefix('v').is_some_and(|version| {
                version.split('.').count() == 3
                    && version.split('.').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            })
        })
        && guard.name == "OPENCODE_BROWSER_AUTO_UPDATE"
        && guard.value == "off"
        && server.command.canonicalize().is_ok_and(|command| command == server.command)
}

fn literal_mcp_value(value: &str) -> bool {
    !value.contains('\0') && !value.contains("${")
}

#[cfg(all(
    test,
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[path = "openclaw_tests.rs"]
mod tests;

#[cfg(all(test, windows))]
#[path = "openclaw_windows_tests.rs"]
mod windows_tests;

#[cfg(all(test, target_os = "linux"))]
#[path = "openclaw_linux_tests.rs"]
mod linux_tests;

#[cfg(all(test, target_os = "macos"))]
#[path = "openclaw_macos_tests.rs"]
mod macos_tests;
