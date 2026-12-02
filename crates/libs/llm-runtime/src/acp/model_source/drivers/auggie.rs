use super::AcpLaunchProfile;
use serde_json::json;
use std::{collections::HashMap, path::PathBuf};

#[cfg(all(test, target_os = "linux"))]
#[path = "auggie_linux_tests.rs"]
mod linux_tests;

#[cfg(all(test, windows))]
#[path = "auggie_windows_tests.rs"]
mod windows_tests;

pub fn configure(profile: &mut AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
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
    acp_agent_registry::verify_reviewed_agent_executable("auggie", &config.command)
        .map_err(anyhow::Error::msg)?;
    anyhow::ensure!(profile.model_supports_tool_call, "Auggie requires model tool support");
    let model = profile.model_alias.clone();
    let content = serde_json::to_vec(&json!({
        "model": model, "endpoint": endpoint, "token": profile.binding.bearer_token(),
        "outputLimit": profile.model_output_limit,
    }))?;
    let session = serde_json::to_vec(&json!({
        "accessToken": profile.binding.bearer_token(), "tenantURL": endpoint, "scopes": ["email"]
    }))?;
    // History survives a request lease; endpoint credentials never enter that directory.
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
    profile.write_config("model.json", &content)?;
    profile.write_config("session.json", &session)?;
    Ok(())
}

pub(in crate::acp) fn history_directory(profile: &AcpLaunchProfile) -> anyhow::Result<PathBuf> {
    #[cfg(not(any(unix, windows)))]
    anyhow::bail!("Auggie history ACL verification unavailable");
    #[cfg(any(unix, windows))]
    {
        let parent = profile
            .directory()
            .parent()
            .ok_or_else(|| anyhow::anyhow!("Auggie runtime parent missing"))?;
        let reference = profile
            .config()
            .env
            .get(super::super::profile::REFERENCE_ENV)
            .map(String::as_str);
        prepare_history_directory(parent, reference)
    }
}

#[cfg(any(unix, windows))]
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
