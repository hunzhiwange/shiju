use super::AcpLaunchProfile;
#[cfg(any(unix, windows))]
use std::{collections::HashMap, path::Path};

pub const MANAGED_MCP_TOKEN_ENV: &str = "SIGIT_MANAGED_MCP_TOKEN";

/// siGit Code's explicit environment overrides are read without changing CLI defaults.
#[cfg(any(unix, windows))]
pub fn configure(profile: &mut AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        profile.config().args == ["--acp"],
        "siGit Code custom launch arguments are not verified"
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
        "siGit Code requires a private loopback relay"
    );
    anyhow::ensure!(
        profile.model_supports_tool_call && !profile.model_alias.is_empty(),
        "siGit Code requires a selected tool-capable model"
    );
    #[cfg(windows)]
    acp_agent_registry::verify_windows_acp_launch(
        "sigit",
        &profile.config().command,
        &profile.config().args,
        true,
    )
    .map_err(anyhow::Error::msg)?;

    let home = {
        let root = profile.state_root.as_deref().unwrap_or(profile.directory());
        anyhow::ensure!(root.is_absolute() && root.is_dir(), "invalid siGit Code state root");
        let reference = super::super::profile::launch_reference(profile.binding.identity())?;
        let reference = reference.strip_prefix("vw-session-model:").unwrap();
        let mut home = root.to_path_buf();
        for component in ["acp-sigit-state", reference] {
            home.push(component);
            ensure_private_directory(&home)?;
        }
        home
    };
    #[cfg(windows)]
    let home = home
        .into_os_string()
        .into_string()
        .map_err(|_| anyhow::anyhow!("siGit Code state path is not valid Unicode"))?;
    #[cfg(unix)]
    let home = home.to_string_lossy().into_owned();
    let mut env = HashMap::from([
        ("SIGIT_MODEL".into(), profile.model_alias.clone()),
        ("OPENAI_BASE_URL".into(), format!("{}/v1", endpoint.trim_end_matches('/'))),
        ("OPENAI_API_KEY".into(), profile.binding.bearer_token().into()),
        ("SIGIT_CONFIG_DIR".into(), home),
        ("SIGIT_MCP".into(), "off".into()),
    ]);
    #[cfg(any(target_os = "linux", windows))]
    env.insert(MANAGED_MCP_TOKEN_ENV.into(), String::new());
    for key in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
        env.insert(key.into(), String::new());
    }
    env.insert("NO_PROXY".into(), "127.0.0.1,localhost".into());
    #[cfg(unix)]
    {
        for key in ["http_proxy", "https_proxy", "all_proxy"] {
            env.insert(key.into(), String::new());
        }
        env.insert("no_proxy".into(), "127.0.0.1,localhost".into());
    }
    profile.overlay_environment(env)?;
    Ok(())
}

#[cfg(unix)]
fn ensure_private_directory(path: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};

    match std::fs::DirBuilder::new().mode(0o700).create(path) {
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
        "insecure siGit Code state directory"
    );
    Ok(())
}

#[cfg(windows)]
fn ensure_private_directory(path: &Path) -> anyhow::Result<()> {
    super::super::windows_private_dir::create_or_verify(path)
}

#[cfg(not(any(unix, windows)))]
pub fn configure(_profile: &mut AcpLaunchProfile, _endpoint: &str) -> anyhow::Result<()> {
    anyhow::bail!("siGit Code state ACL is not verified on this platform")
}

#[cfg(all(test, unix))]
#[path = "sigit_tests.rs"]
mod tests;

#[cfg(all(test, target_os = "macos"))]
#[path = "sigit_macos_tests.rs"]
mod macos_tests;

#[cfg(all(test, windows))]
#[path = "sigit_windows_tests.rs"]
mod windows_tests;

#[cfg(all(test, target_os = "linux"))]
#[path = "sigit_linux_tests.rs"]
mod linux_tests;

#[cfg(target_os = "linux")]
#[path = "sigit_linux.rs"]
mod linux;

pub(super) fn linux_driver() -> Option<super::LinuxDriver> {
    #[cfg(target_os = "linux")]
    return linux::driver();
    #[cfg(not(target_os = "linux"))]
    None
}
