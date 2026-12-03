use super::AcpLaunchProfile;
#[cfg(any(unix, windows))]
use std::collections::HashMap;

/// Grok Build's explicit environment overrides are read without changing CLI defaults.
#[cfg(any(unix, windows))]
pub fn configure(profile: &mut AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        profile.config().args == ["agent", "stdio"]
            || profile.config().args == ["-y", "@xai-official/grok@1.0.77", "agent", "stdio"],
        "Grok Build custom launch arguments are not verified"
    );
    #[cfg(unix)]
    let python = std::path::Path::new("/usr/bin/python3")
        .is_file()
        .then(|| std::path::PathBuf::from("/usr/bin/python3"));
    #[cfg(unix)]
    let projection = python.is_some();
    #[cfg(windows)]
    let projection = true;
    if projection {
        anyhow::ensure!(
            !profile.config().env.keys().any(|key| {
                matches!(key.to_ascii_uppercase().as_str(), "GROK_CONFIG" | "GROK_CONFIG_PATH")
            }),
            "Grok Build managed projection does not accept configuration overrides"
        );
    }
    #[cfg(windows)]
    windows::reject_inherited_configuration()?;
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
        "Grok Build requires a private loopback relay"
    );
    anyhow::ensure!(
        profile.model_supports_tool_call && !profile.model_alias.is_empty(),
        "Grok Build requires a selected tool-capable model"
    );
    #[cfg(windows)]
    let python = {
        acp_agent_registry::verify_windows_acp_installation(
            "grok",
            &profile.config().command,
            &profile.config().args,
        )
        .map_err(anyhow::Error::msg)?;
        Some(windows::prepare(profile)?)
    };

    let home = {
        #[cfg(unix)]
        use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
        let root = profile.state_root.as_deref().unwrap_or(profile.directory()).to_path_buf();
        anyhow::ensure!(root.is_absolute() && root.is_dir(), "invalid Grok Build state root");
        let reference = super::super::profile::launch_reference(profile.binding.identity())?;
        let reference = reference.strip_prefix("vw-session-model:").unwrap();
        let mut home = root.to_path_buf();
        for component in ["acp-grok-state", reference] {
            home.push(component);
            #[cfg(windows)]
            {
                let guard = windows::private_directory(&home)?;
                profile.hold_grok_windows_material(vec![guard], Vec::new());
            }
            #[cfg(unix)]
            {
                match std::fs::DirBuilder::new().mode(0o700).create(&home) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(e.into()),
                }
                let metadata = home.symlink_metadata()?;
                anyhow::ensure!(
                    metadata.is_dir()
                        && !metadata.file_type().is_symlink()
                        && metadata.permissions().mode() & 0o777 == 0o700
                        && metadata.uid() == unsafe { libc::geteuid() },
                    "insecure Grok Build state directory"
                );
            }
        }
        home
    };
    let model = toml::toml! {
        model = (profile.model_alias.clone())
        base_url = (format!("{}/v1", endpoint.trim_end_matches('/')))
        env_key = "SHIJU_GROK_RELAY_KEY"
        api_backend = "chat_completions"
        supports_reasoning_effort = (profile.model_supports_reasoning)
    };
    // Keep numbers native to TOML: serde_json's arbitrary_precision numbers
    // serialize as private maps when sent directly to a different format.
    let document = toml::toml! {
        [model]
        shiju-session = (model.clone())
        "grok-4.6" = (model.clone())
        "grok-4.5" = (model.clone())
        [models]
        default = "shiju-session"
        session_summary = "shiju-session"
        prompt_suggestion = "shiju-session"
        image_description = "shiju-session"
        web_search = "shiju-session"
        allowed_models = ["shiju-session"]
        max_retries = 0
        [subagents]
        enabled = false
        [cli]
        use_leader = false
        auto_update = false
    };
    let contents = toml::to_string(&document)?;
    let config = home.join("config.toml");
    #[cfg(windows)]
    let saved_contents =
        match config_runtime_paths::windows_private_dir::open_credential_file(&config, false) {
            Ok(mut file) => {
                use std::io::Read;
                let mut contents = String::new();
                file.read_to_string(&mut contents)?;
                Some(contents)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
    #[cfg(unix)]
    let saved_contents = if config.exists() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let metadata = config.symlink_metadata()?;
        anyhow::ensure!(
            metadata.is_file()
                && !metadata.file_type().is_symlink()
                && metadata.permissions().mode() & 0o777 == 0o600
                && metadata.uid() == unsafe { libc::geteuid() },
            "unsafe Grok config"
        );
        Some(std::fs::read_to_string(&config)?)
    } else {
        None
    };
    if let Some(saved_contents) = saved_contents {
        let saved: toml::Value = toml::from_str(&saved_contents)?;
        let saved_model = saved
            .get("model")
            .and_then(|value| value.get("shiju-session"))
            .ok_or_else(|| anyhow::anyhow!("invalid saved Grok model binding"))?;
        for key in ["model", "env_key", "api_backend"] {
            anyhow::ensure!(saved_model.get(key) == model.get(key), "Grok session binding changed");
        }
        let saved_url = saved_model
            .get("base_url")
            .and_then(toml::Value::as_str)
            .and_then(|value| reqwest::Url::parse(value).ok())
            .ok_or_else(|| anyhow::anyhow!("invalid saved Grok relay"))?;
        anyhow::ensure!(
            saved_url.scheme() == "http"
                && saved_url.host_str() == Some("127.0.0.1")
                && saved_url.port().is_some()
                && saved_url.path() == "/v1"
                && saved_url.username().is_empty()
                && saved_url.password().is_none()
                && saved_url.query().is_none()
                && saved_url.fragment().is_none(),
            "unsafe saved Grok relay"
        );
    }
    // Grok writes UI defaults on startup. Republish only our generated settings
    // on restore, retaining the session store and never accepting CLI-written permissions.
    if projection {
        // Pass the reviewed template to the launcher. It publishes the current
        // proxy port under the native state lock before starting Grok.
        let template = profile.write_config("grok-model.toml", contents.as_bytes())?;
        #[cfg(windows)]
        profile.write_config(
            "windows_io.py",
            include_bytes!("../../../../../../../patches/acp-model-source/grok/windows_io.py"),
        )?;
        let script = profile.write_config(
            "grok-projection.py",
            include_bytes!("../../../../../../../patches/acp-model-source/grok/projection.py"),
        )?;
        #[cfg(windows)]
        windows::pin_projection_files(profile, &[&script, &template])?;
        let python = python
            .as_ref()
            .unwrap()
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("Grok Python path requires UTF-8"))?;
        profile.wrap_command(
            python,
            vec![
                "-I".into(),
                script.to_string_lossy().into_owned(),
                template.to_string_lossy().into_owned(),
                url.port().unwrap().to_string(),
            ],
        )?;
    } else {
        use std::io::Write;
        let mut file = tempfile::NamedTempFile::new_in(&home)?;
        file.write_all(contents.as_bytes())?;
        file.persist(&config)?;
    }
    let mut env = HashMap::from([
        ("GROK_DEFAULT_MODEL".into(), "shiju-session".into()),
        ("GROK_HOME".into(), home.to_string_lossy().into_owned()),
        ("SHIJU_GROK_RELAY_KEY".into(), profile.binding.bearer_token().into()),
    ]);
    for key in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"]
    {
        env.insert(key.into(), String::new());
    }
    env.insert("NO_PROXY".into(), "127.0.0.1,localhost".into());
    env.insert("no_proxy".into(), "127.0.0.1,localhost".into());
    #[cfg(windows)]
    {
        use sha2::Digest;
        env.insert(
            "SHIJU_GROK_TEMPLATE_SHA256".into(),
            hex::encode(sha2::Sha256::digest(contents.as_bytes())),
        );
    }
    profile.overlay_environment(env)?;
    Ok(())
}

#[cfg(not(any(unix, windows)))]
pub fn configure(_profile: &mut AcpLaunchProfile, _endpoint: &str) -> anyhow::Result<()> {
    anyhow::bail!("Grok Build state ACL is not verified on this platform")
}

#[cfg(all(test, unix))]
#[path = "grok_tests.rs"]
mod tests;

#[cfg(all(test, target_os = "linux"))]
#[path = "grok_linux_tests.rs"]
mod linux_tests;

#[cfg(all(test, target_os = "macos"))]
#[path = "grok_macos_tests.rs"]
mod macos_tests;

#[cfg(all(test, windows))]
#[path = "grok_windows_tests.rs"]
mod windows_tests;

#[cfg(windows)]
#[path = "grok_windows.rs"]
pub(super) mod windows;
