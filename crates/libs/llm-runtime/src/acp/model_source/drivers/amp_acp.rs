use super::AcpLaunchProfile;
#[cfg(unix)]
use std::collections::HashMap;

/// Bind the reviewed local Amp ThreadWorker to the selected session model.
#[cfg(unix)]
pub fn configure(profile: &mut AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        profile.config().args.is_empty(),
        "Amp custom launch arguments are not verified"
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
        "Amp requires a private loopback relay"
    );
    anyhow::ensure!(
        profile.model_supports_tool_call && !profile.model_alias.is_empty(),
        "Amp requires a selected tool-capable model"
    );
    let home = {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
        let root = profile.state_root.as_deref().unwrap_or(profile.directory());
        #[cfg(target_os = "linux")]
        super::super::profile::verify_linux_directory_tree(root)?;
        #[cfg(not(target_os = "linux"))]
        anyhow::ensure!(root.is_absolute() && root.is_dir(), "invalid Amp state root");
        let reference = super::super::profile::launch_reference(profile.binding.identity())?;
        let reference = reference.strip_prefix("vw-session-model:").unwrap();
        let mode_mask = if cfg!(target_os = "linux") { 0o7777 } else { 0o777 };
        let mut home = root.to_path_buf();
        for component in ["acp-amp-state", reference] {
            home.push(component);
            match std::fs::DirBuilder::new().mode(0o700).create(&home) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
            let metadata = home.symlink_metadata()?;
            anyhow::ensure!(
                metadata.is_dir()
                    && !metadata.file_type().is_symlink()
                    && metadata.permissions().mode() & mode_mask == 0o700
                    && metadata.uid() == unsafe { libc::geteuid() },
                "insecure Amp state directory"
            );
        }
        home
    };
    let mut env = HashMap::from([
        (
            "SHIJU_AMP_BINDING".into(),
            super::super::profile::launch_reference(profile.binding.identity())?,
        ),
        ("SHIJU_AMP_MODEL".into(), profile.model_alias.clone()),
        ("SHIJU_AMP_OUTPUT_LIMIT".into(), profile.model_output_limit.to_string()),
        ("SHIJU_AMP_TEMPERATURE".into(), profile.model_supports_temperature.to_string()),
        ("SHIJU_AMP_REASONING".into(), profile.model_supports_reasoning.to_string()),
        ("AMP_ACP_CONTEXT_WINDOW_SIZE".into(), profile.model_context_limit.to_string()),
        ("SHIJU_AMP_RELAY_URL".into(), endpoint.into()),
        ("SHIJU_AMP_RELAY_TOKEN".into(), profile.binding.bearer_token().into()),
        ("AMP_ACP_STATE_DIR".into(), home.to_string_lossy().into_owned()),
    ]);
    for key in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"]
    {
        env.insert(key.into(), String::new());
    }
    env.insert("NO_PROXY".into(), "127.0.0.1,localhost".into());
    env.insert("no_proxy".into(), "127.0.0.1,localhost".into());
    profile.overlay_environment(env)?;
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
#[path = "amp_acp_linux_tests.rs"]
mod linux_tests;

#[cfg(all(test, target_os = "macos"))]
#[path = "amp_acp_macos_tests.rs"]
mod macos_tests;

#[cfg(all(test, windows))]
#[path = "amp_acp_windows_tests.rs"]
mod windows_tests;

#[cfg(windows)]
pub fn configure(_profile: &mut AcpLaunchProfile, _endpoint: &str) -> anyhow::Result<()> {
    anyhow::bail!("Amp session_model requires a reviewed Windows Worker and private state boundary")
}

#[cfg(not(any(unix, windows)))]
pub fn configure(_profile: &mut AcpLaunchProfile, _endpoint: &str) -> anyhow::Result<()> {
    anyhow::bail!("Amp state ACL is not verified on this platform")
}
