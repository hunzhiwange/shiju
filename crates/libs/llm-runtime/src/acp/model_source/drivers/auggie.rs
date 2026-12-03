use super::AcpLaunchProfile;
use serde_json::json;
#[cfg(not(target_os = "linux"))]
use std::collections::HashMap;
use std::path::PathBuf;

#[cfg(all(test, target_os = "linux"))]
#[path = "auggie_linux_tests.rs"]
mod linux_tests;

#[cfg(all(test, windows))]
#[path = "auggie_windows_tests.rs"]
mod windows_tests;

#[cfg(target_os = "linux")]
pub(in crate::acp) fn managed_entry(
    config: &agent_config::schema::AcpAgentConfig,
) -> anyhow::Result<agent_config::schema::AcpAgentConfig> {
    anyhow::ensure!(
        std::path::Path::new(&config.command).is_absolute()
            && config.args == ["--acp"]
            && config
                .env
                .iter()
                .all(|(key, value)| { key == "AUGMENT_DISABLE_AUTO_UPDATE" && value == "1" }),
        "Auggie session_model requires fixed arguments without user overrides"
    );
    let (command, args) = acp_agent_registry::reviewed_agent_command("auggie")
        .map_err(anyhow::Error::msg)?
        .ok_or_else(|| anyhow::anyhow!("Auggie Linux is not installed"))?;
    let installed = std::path::Path::new(&command);
    let supplied = std::path::Path::new(&config.command);
    anyhow::ensure!(
        supplied.is_absolute()
            && config.args == args
            && (supplied.canonicalize()? == installed
                || supplied.canonicalize()? == installed.with_file_name("auggie")),
        "Auggie session_model requires the exact reviewed installation without user overrides"
    );
    if supplied.canonicalize()? == installed {
        acp_agent_registry::verify_reviewed_linux_host_entry("auggie", &command, &args)
            .map_err(anyhow::Error::msg)?;
    } else {
        acp_agent_registry::verify_fixed_linux_cli_launch("auggie", &config.command, &config.args)
            .map_err(anyhow::Error::msg)?;
    }
    let mut config = config.clone();
    config.command = command;
    config.args = args;
    // The fixed Node launcher sets this builtin itself inside the namespace.
    config.env.clear();
    Ok(config)
}

pub fn configure(profile: &mut AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
    validate_configuration(profile, endpoint)?;
    acp_agent_registry::verify_reviewed_agent_executable("auggie", &profile.config().command)
        .map_err(anyhow::Error::msg)?;
    write_configuration(profile, endpoint)
}

fn validate_configuration(profile: &AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
    let url = reqwest::Url::parse(endpoint)?;
    anyhow::ensure!(
        url.scheme() == "http"
            && url.host_str() == Some("127.0.0.1")
            && url.port().is_some()
            && url.path() == "/"
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "Auggie requires a loopback relay endpoint"
    );
    let config = profile.config();
    anyhow::ensure!(config.args == ["--acp"], "Auggie requires verified ACP arguments");
    anyhow::ensure!(
        !config.env.keys().any(|key| {
            let key = key.to_ascii_uppercase();
            (key.starts_with("AUGMENT_") && key != "AUGMENT_DISABLE_AUTO_UPDATE")
                || key.starts_with("SHIJU_AUGGIE_")
                || matches!(
                    key.as_str(),
                    "NODE_OPTIONS" | "NODE_PATH" | "HTTP_PROXY" | "HTTPS_PROXY" | "ALL_PROXY"
                )
        }),
        "conflicting Auggie model or authentication environment"
    );
    Ok(())
}

fn write_configuration(profile: &mut AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
    anyhow::ensure!(profile.model_supports_tool_call, "Auggie requires model tool support");
    let endpoint = if cfg!(target_os = "linux") { "http://127.0.0.1:1/" } else { endpoint };
    let model = profile.model_alias.clone();
    let content = json!({
        "model": model, "endpoint": endpoint, "token": profile.binding.bearer_token(),
        "outputLimit": profile.model_output_limit,
    });
    #[cfg(target_os = "linux")]
    let content = linux_model_config(profile, content)?;
    let content = serde_json::to_vec(&content)?;
    let session = serde_json::to_vec(&json!({
        "accessToken": profile.binding.bearer_token(), "tenantURL": endpoint, "scopes": ["email"]
    }))?;
    #[cfg(not(target_os = "linux"))]
    {
        // History survives a request lease; credentials never enter that directory.
        let history = history_directory(profile)?;
        let path = profile.directory().join("model.json");
        let auth = profile.directory().join("session.json");
        profile.overlay_environment(HashMap::from([
            ("SHIJU_AUGGIE_MODEL_CONFIG".into(), path.to_string_lossy().into_owned()),
            ("AUGMENT_SESSION_AUTH".into(), String::from_utf8(session.clone())?),
        ]))?;
        profile.append_arguments(&[
            "--model".into(),
            model,
            "--augment-cache-dir".into(),
            history.to_string_lossy().into(),
            "--augment-session-json".into(),
            auth.to_string_lossy().into(),
        ])?;
    }
    profile.write_config("model.json", &content)?;
    profile.write_config("session.json", &session)?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub(in crate::acp) fn configure_linux(
    profile: &mut AcpLaunchProfile,
    endpoint: &str,
    _directory: &str,
) -> anyhow::Result<()> {
    configure(profile, endpoint)?;
    configure_linux_layout(profile)
}

/// Only drivers::configure calls this immediately after LinuxDriver::verify on
/// this exact profile. Direct/native callers retain configure's complete check.
#[cfg(target_os = "linux")]
pub(super) fn configure_linux_verified(
    profile: &mut AcpLaunchProfile,
    endpoint: &str,
    _directory: &str,
) -> anyhow::Result<()> {
    validate_configuration(profile, endpoint)?;
    write_configuration(profile, endpoint)?;
    configure_linux_layout(profile)
}

#[cfg(target_os = "linux")]
fn configure_linux_layout(profile: &mut AcpLaunchProfile) -> anyhow::Result<()> {
    profile.bind_reviewed_linux_runtime("auggie")?;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let stage = profile.directory().join("linux");
    // Derivation copies only reviewed executable inputs. Mutable session views
    // are fresh and never adopted from the persistent installation.
    for name in ["config", "state", "state/history"] {
        std::fs::DirBuilder::new().mode(0o700).create(stage.join(name))?;
    }
    for path in [stage.join("package"), stage.join("libraries")] {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    let checkpoint = history_directory(profile)?;
    profile.write_config(
        "auggie-history.json",
        &serde_json::to_vec(&json!({
            "root": checkpoint,
            "reference": profile.config().env[super::super::profile::REFERENCE_ENV],
        }))?,
    )?;
    Ok(())
}

/// Freeze the host projection before the one allowed model.json publication.
#[cfg(target_os = "linux")]
fn current_linux_mcp(profile: &AcpLaunchProfile) -> anyhow::Result<serde_json::Value> {
    profile.validate_managed_mcp()?;
    let servers =
        profile.managed_mcp.as_ref().map(|(servers, _)| servers.as_slice()).unwrap_or_default();
    anyhow::ensure!(
        servers.is_empty() || profile.managed_mcp_current.is_some(),
        "Auggie Linux MCP requires a current host review"
    );
    // The launcher discovers the current tool aliases from the same host socket.
    let projection = linux_mcp_projection(servers, &[])?;
    profile.validate_managed_mcp()?;
    Ok(projection)
}

#[cfg(target_os = "linux")]
fn linux_model_config(
    profile: &AcpLaunchProfile,
    mut model: serde_json::Value,
) -> anyhow::Result<serde_json::Value> {
    let projection = current_linux_mcp(profile)?;
    let object =
        model.as_object_mut().ok_or_else(|| anyhow::anyhow!("Invalid Auggie model binding"))?;
    for key in ["mcpServers", "mcpTools"] {
        object.insert(key.into(), projection[key].clone());
    }
    Ok(model)
}

/// Mounting validates the frozen projection; it never rewrites a private config.
#[cfg(target_os = "linux")]
pub(in crate::acp) fn validate_linux_mcp(profile: &AcpLaunchProfile) -> anyhow::Result<()> {
    let expected = current_linux_mcp(profile)?;
    let model: serde_json::Value =
        serde_json::from_slice(&std::fs::read(profile.directory().join("model.json"))?)?;
    anyhow::ensure!(
        ["mcpServers", "mcpTools"].iter().all(|key| model.get(*key) == expected.get(*key)),
        "Auggie MCP binding changed after configuration"
    );
    profile.validate_managed_mcp()?;
    Ok(())
}

/// Serialize only the host's reviewed HTTP projection into the private model
/// file. The Linux supplier must never reopen project/native MCP settings.
#[cfg(target_os = "linux")]
pub(in crate::acp) fn linux_mcp_projection(
    servers: &[agent_client_protocol::McpServer],
    tools: &[String],
) -> anyhow::Result<serde_json::Value> {
    use std::collections::HashSet;
    let valid_name = |name: &str| {
        !name.is_empty()
            && name.len() <= 64
            && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
    };
    let mut aliases = HashSet::new();
    anyhow::ensure!(
        tools.len() <= 256 && tools.iter().all(|tool| valid_name(tool) && aliases.insert(tool)),
        "Invalid Auggie Linux MCP tool catalog"
    );
    anyhow::ensure!(
        servers.len() <= 16 && (tools.is_empty() || !servers.is_empty()),
        "Auggie Linux MCP tools require reviewed services"
    );
    let mut names = HashSet::new();
    for server in servers {
        let agent_client_protocol::McpServer::Http(server) = server else {
            anyhow::bail!("Auggie Linux MCP requires the host HTTP projection");
        };
        anyhow::ensure!(
            valid_name(&server.name)
                && names.insert(&server.name)
                && server.url == format!("http://127.0.0.1:1/shiju-vtcode-mcp/{}", server.name),
            "Auggie Linux MCP requires the logical Unix relay origin"
        );
        let headers = server.headers.as_slice();
        anyhow::ensure!(
            headers.len() == 1
                && headers[0].name.eq_ignore_ascii_case("authorization")
                && headers[0].value.strip_prefix("Bearer ").is_some_and(|token| {
                    !token.is_empty()
                        && !token.chars().any(|ch| ch.is_whitespace() || ch.is_control())
                }),
            "Auggie Linux MCP requires a private bearer binding"
        );
    }
    Ok(json!({"mcpServers": servers, "mcpTools": tools}))
}

pub(in crate::acp) fn history_directory(profile: &AcpLaunchProfile) -> anyhow::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    return profile.private_state_directory("acp-auggie-state");
    #[cfg(not(any(unix, windows)))]
    anyhow::bail!("Auggie history ACL verification unavailable");
    #[cfg(all(any(unix, windows), not(target_os = "linux")))]
    {
        let parent = profile
            .directory()
            .parent()
            .ok_or_else(|| anyhow::anyhow!("Auggie runtime parent missing"))?;
        let reference =
            profile.config().env.get(super::super::profile::REFERENCE_ENV).map(String::as_str);
        prepare_history_directory(parent, reference)
    }
}

#[cfg(all(any(unix, windows), not(target_os = "linux")))]
fn prepare_history_directory(
    parent: &std::path::Path,
    reference: Option<&str>,
) -> anyhow::Result<PathBuf> {
    let reference = reference
        .and_then(|value| value.strip_prefix("vw-session-model:"))
        .filter(|value| value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| anyhow::anyhow!("Auggie requires a session-owned history reference"))?;
    #[cfg(target_os = "linux")]
    super::super::profile::verify_linux_directory_tree(parent)?;
    let root = parent.join("shiju-acp-auggie-history");
    let history = root.join(reference);
    for path in [&root, &history] {
        #[cfg(windows)]
        super::super::windows_private_dir::create_or_verify(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
            let mode_mask = if cfg!(target_os = "linux") { 0o7777 } else { 0o777 };
            match std::fs::DirBuilder::new().mode(0o700).create(path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => anyhow::bail!("cannot create private Auggie history directory"),
            }
            let metadata = path.symlink_metadata()?;
            anyhow::ensure!(
                metadata.is_dir()
                    && metadata.uid() == unsafe { libc::geteuid() }
                    && metadata.permissions().mode() & mode_mask == 0o700,
                "insecure Auggie history directory"
            );
        }
    }
    Ok(history)
}
