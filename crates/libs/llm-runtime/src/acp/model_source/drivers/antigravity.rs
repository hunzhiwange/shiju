use super::AcpLaunchProfile;
use agent_config::schema::AcpAgentConfig;

#[cfg(not(windows))]
pub(super) fn available() -> bool {
    acp_agent_registry::reviewed_antigravity_executable("agy").is_ok()
}

pub(in crate::acp) fn verify_config(config: &AcpAgentConfig) -> anyhow::Result<String> {
    anyhow::ensure!(
        config.args == ["acp"],
        "Antigravity session model requires the native ACP entry"
    );
    anyhow::ensure!(
        config.env.is_empty(),
        "Antigravity session model requires a gateway-owned environment"
    );
    acp_agent_registry::reviewed_antigravity_executable(&config.command)
        .map_err(anyhow::Error::msg)?
        .into_os_string()
        .into_string()
        .map_err(|_| anyhow::anyhow!("Antigravity CLI path is not UTF-8"))
}

pub(super) fn configure(profile: &mut AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
    #[cfg(any(unix, windows))]
    {
        use std::collections::HashMap;

        let reference = super::super::profile::launch_reference(profile.binding.identity())?;
        anyhow::ensure!(
            profile.config().args == ["acp"]
                && profile.config().env.len() == 1
                && profile.config().env.get(super::super::profile::REFERENCE_ENV)
                    == Some(&reference),
            "Antigravity requires a gateway-owned ACP launch"
        );
        let url = reqwest::Url::parse(endpoint)
            .map_err(|_| anyhow::anyhow!("Invalid Antigravity relay"))?;
        anyhow::ensure!(
            url.scheme() == "http"
                && url.host_str() == Some("127.0.0.1")
                && url.port().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && url.path() == "/"
                && url.query().is_none()
                && url.fragment().is_none(),
            "Antigravity requires an owned loopback relay"
        );

        // agy stores the resumable ACP conversation under --gemini-dir. Only the
        // static provider selection persists there. The bearer belongs to this child.
        let state = configure_private_state(profile)?;
        let state =
            state.to_str().ok_or_else(|| anyhow::anyhow!("Antigravity state path is not UTF-8"))?;
        profile.overlay_environment(HashMap::from([
            ("GEMINI_API_KEY".into(), profile.binding.bearer_token().into()),
            ("GOOGLE_GEMINI_BASE_URL".into(), endpoint.into()),
        ]))?;
        profile.isolate_connection_environment();
        profile.append_arguments(&[
            "--gemini-dir".into(),
            state.into(),
            "--disable-telemetry".into(),
            "--process-per-session".into(),
        ])?;
        // The CLI rejects unlisted model IDs. The relay maps this native ID and
        // the fixed helper model to the single selected catalog model.
        profile.session_model_id = Some("gemini-3.1-pro".into());
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (profile, endpoint);
        anyhow::bail!("Antigravity session model has no reviewed executable for this platform");
    }
}

#[cfg(unix)]
fn configure_private_state(profile: &mut AcpLaunchProfile) -> anyhow::Result<std::path::PathBuf> {
    use std::{fs::DirBuilder, io, os::unix::fs::DirBuilderExt};

    let state = profile.private_state_directory("acp-antigravity-state")?;
    let directory = state.join("antigravity-cli");
    match DirBuilder::new().mode(0o700).create(&directory) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.into()),
    }
    super::super::profile::verify_private_directory(&directory)?;
    configure_settings(&directory)?;
    Ok(state)
}

#[cfg(windows)]
fn configure_private_state(profile: &mut AcpLaunchProfile) -> anyhow::Result<std::path::PathBuf> {
    use config_runtime_paths::windows_private_dir::DirectoryGuard;

    let root = profile.state_root.as_deref().unwrap_or_else(|| profile.directory());
    let reference = super::super::profile::launch_reference(profile.binding.identity())?;
    let reference = reference
        .strip_prefix("vw-session-model:")
        .ok_or_else(|| anyhow::anyhow!("invalid ACP state identity"))?;
    let namespace = root.join("acp-antigravity-state");
    let state = namespace.join(reference);
    let directory = state.join("antigravity-cli");
    let guards = vec![
        DirectoryGuard::open_private(&namespace, true)?,
        DirectoryGuard::open_private(&state, true)?,
        DirectoryGuard::open_private(&directory, true)?,
    ];
    configure_settings(&directory)?;
    profile.antigravity_windows_directories = guards;
    Ok(state)
}

#[cfg(any(unix, windows))]
fn configure_settings(directory: &std::path::Path) -> anyhow::Result<()> {
    use std::io::{self, Read, Write};

    const SETTINGS: &[u8] = br#"{"modelProvider":"gemini","auth":{"type":"gemini-api-key"}}"#;
    let path = directory.join("settings.json");
    if !path.try_exists()? {
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        #[cfg(windows)]
        super::super::windows_private_dir::verify_credential_file(file.as_file())?;
        file.write_all(SETTINGS)?;
        file.as_file().sync_all()?;
        match file.persist_noclobber(&path) {
            Ok(_) => {}
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.error.into()),
        }
    }
    let file = open_settings(&path)?;
    anyhow::ensure!(
        file.metadata()?.len() == SETTINGS.len() as u64,
        "Invalid Antigravity private settings"
    );
    let mut contents = Vec::new();
    file.take(SETTINGS.len() as u64 + 1).read_to_end(&mut contents)?;
    anyhow::ensure!(contents == SETTINGS, "Antigravity private model settings changed");
    Ok(())
}

#[cfg(unix)]
fn open_settings(path: &std::path::Path) -> anyhow::Result<std::fs::File> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let metadata = file.metadata()?;
    anyhow::ensure!(
        metadata.is_file()
            && metadata.uid() == unsafe { libc::geteuid() }
            && metadata.mode() & 0o777 == 0o600,
        "Invalid Antigravity private settings"
    );
    Ok(file)
}

#[cfg(windows)]
fn open_settings(path: &std::path::Path) -> anyhow::Result<std::fs::File> {
    Ok(config_runtime_paths::windows_private_dir::open_credential_file(path, false)?)
}

#[cfg(all(test, any(unix, windows)))]
#[path = "antigravity_tests.rs"]
mod tests;
