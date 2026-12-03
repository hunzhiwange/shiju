//! Read-only Linux route, reachable only after independent per-target approval.
use super::AcpLaunchProfile;
use std::{
    collections::HashMap,
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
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
    let root = profile.directory().canonicalize()?;
    for name in ["workspace", "config"] {
        fs::DirBuilder::new().mode(0o700).create(root.join(name))?;
    }
    let state_parent = if let Some(path) = profile.state_root.as_deref() {
        path.canonicalize()?
    } else {
        let path = root.join("state");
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
    let mut config = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(root.join("config/sigit.json"))?;
    let bytes = serde_json::to_vec(&serde_json::json!({
        "model": profile.model_alias,
        "token": profile.binding.bearer_token(),
    }))?;
    anyhow::ensure!(bytes.len() <= 4096, "siGit model binding exceeds its private config limit");
    config.write_all(&bytes)?;
    profile.overlay_environment(HashMap::from([
        (
            "SHIJU_SIGIT_LINUX_ROOT".into(),
            root.to_str().ok_or_else(|| anyhow::anyhow!("Invalid siGit runtime root"))?.into(),
        ),
        ("SHIJU_SIGIT_RELAY".into(), endpoint.into()),
        (
            "SHIJU_SIGIT_STATE".into(),
            state.to_str().ok_or_else(|| anyhow::anyhow!("Invalid siGit state path"))?.into(),
        ),
    ]))?;
    Ok(())
}
