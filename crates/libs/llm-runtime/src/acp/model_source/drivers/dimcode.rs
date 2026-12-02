//! DimCode 0.5.28 imports a request-private provider into its private SQLite store.
use super::AcpLaunchProfile;
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;

pub fn configure(
    profile: &mut AcpLaunchProfile,
    endpoint: &str,
    directory: &str,
) -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        anyhow::ensure!(
            profile.config().args == ["acp"],
            "DimCode requires the fixed Windows ACP entry"
        );
        acp_agent_registry::verify_reviewed_agent_executable("dimcode", &profile.config().command)
            .map_err(anyhow::Error::msg)?;
    }
    #[cfg(not(windows))]
    anyhow::ensure!(
        profile.config().args == ["acp"]
            || profile.config().args == ["-y", "dimcode@0.5.28", "acp"],
        "DimCode custom arguments are not verified"
    );
    anyhow::ensure!(
        profile.config().env.keys().all(|key| key == super::super::profile::REFERENCE_ENV),
        "DimCode custom environment is not verified"
    );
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
        "DimCode requires a private loopback relay"
    );
    anyhow::ensure!(
        profile.model_supports_tool_call && !profile.model_alias.is_empty(),
        "DimCode requires a selected tool-capable model"
    );
    let workspace = Path::new(directory);
    match workspace.join(".dimcode/providers.json").symlink_metadata() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        _ => anyhow::bail!("DimCode project provider overrides are not verified"),
    }
    // ACP reloads its own service list and cannot safely retain project MCP.
    #[cfg(any(all(target_os = "linux", target_env = "gnu"), windows))]
    match workspace.join(".mcp.json").symlink_metadata() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Ok(_) => anyhow::bail!(
            "DimCode project MCP is unsupported in {} session_model; use host-selected MCP services",
            if cfg!(windows) { "Windows" } else { "Linux" }
        ),
        Err(error) => anyhow::bail!("Cannot check DimCode project MCP configuration: {error}"),
    }
    // Preserve HOME. Only the supplier's application state is request-owned.
    let home = profile.directory().join("v2");
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(&home)?;
    }
    #[cfg(windows)]
    super::super::windows_private_dir::create_or_verify(&home)?;
    #[cfg(not(any(unix, windows)))]
    anyhow::bail!("DimCode private state ACL is not verified on this platform");
    let selected = json!({"providerId":"session-selected", "modelId":profile.model_alias});
    let config = json!({"defaultProvider":"session-selected", "defaultModel":profile.model_alias,
        "subagentModel":selected, "assistantModel":selected,
        "metadata":{"subagentDefaultMigratedV1":true}});
    let providers = json!({"providers":[{"providerId":"session-selected", "enabled":true,
        "apiKey":profile.binding.bearer_token(),
        "baseUrl":format!("{}/v1", endpoint.trim_end_matches('/')),
        "metadata":{"adapter":"openai-compatible", "activeModelId":profile.model_alias,
            "models":[{"id":profile.model_alias}]}}]});
    for (name, value) in [("config.json", config), ("providers.json", providers)] {
        write_private_config(&home, name, &serde_json::to_vec(&value)?)?;
    }
    profile.overlay_environment(HashMap::from([(
        "DIMCODE_HOME".into(),
        home.to_string_lossy().into_owned(),
    )]))?;
    // Apply the exact native model before prompt; never rely on workspace defaults.
    profile.session_model_id = Some(format!("session-selected/{}", profile.model_alias));
    Ok(())
}

fn write_private_config(home: &Path, name: &str, contents: &[u8]) -> anyhow::Result<()> {
    use std::io::Write;
    let mut file = tempfile::NamedTempFile::new_in(home)?;
    #[cfg(windows)]
    super::super::windows_private_dir::verify_credential_file(file.as_file())?;
    file.write_all(contents)?;
    file.as_file().sync_all()?;
    file.persist_noclobber(home.join(name))?;
    Ok(())
}

#[cfg(all(test, windows))]
#[path = "dimcode_windows_tests.rs"]
mod windows_tests;
