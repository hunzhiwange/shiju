use super::AcpLaunchProfile;
use serde_json::json;
use std::collections::HashMap;

pub fn configure(profile: &mut AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
    let url = reqwest::Url::parse(endpoint)?;
    anyhow::ensure!(
        url.scheme() == "http"
            && url.host_str() == Some("127.0.0.1")
            && url.port().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none(),
        "Qwen requires an owned loopback relay"
    );
    #[cfg(windows)]
    verify_windows_arguments(&profile.config().command, &profile.config().args)?;
    #[cfg(not(windows))]
    anyhow::ensure!(
        (profile.config().args == ["--acp"]
            || profile.config().args == ["--acp", "--experimental-skills"]
            || profile.config().args
                == ["--acp", "--experimental-skills", "--approval-mode", "yolo"]),
        "Qwen requires the pinned ACP arguments"
    );
    configure_private(profile, endpoint, administrator_settings_path())
}

fn configure_private(
    profile: &mut AcpLaunchProfile,
    endpoint: &str,
    system: &std::path::Path,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        !profile.config().env.keys().any(|key| {
            let key = key.to_ascii_uppercase();
            ["QWEN_", "OPENAI_", "NODE_", "SHIJU_QWEN_"]
                .iter()
                .any(|prefix| key.starts_with(prefix))
        }),
        "conflicting Qwen model environment"
    );
    #[cfg(not(windows))]
    let reference = profile.config().env[super::super::profile::REFERENCE_ENV]
        .strip_prefix("vw-session-model:")
        .ok_or_else(|| anyhow::anyhow!("missing Qwen session identity"))?;
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|_| anyhow::anyhow!("Qwen alias entropy unavailable"))?;
    let alias = format!("shiju-{}", hex::encode(nonce));
    let home = profile.directory().to_string_lossy().into_owned();
    #[cfg(windows)]
    let runtime = windows_history_directory(profile)?;
    #[cfg(not(windows))]
    let runtime = profile
        .directory()
        .parent()
        .ok_or_else(|| anyhow::anyhow!("missing Qwen runtime parent"))?
        .join("shiju-acp-qwen-history")
        .join(reference);
    prepare_runtime_directory(&runtime)?;
    let defaults = system.with_file_name("system-defaults.json");
    let mut administrator = json!({});
    for path in [&defaults, &system.to_path_buf()] {
        match std::fs::read(path) {
            Ok(bytes) => {
                let value: serde_json::Value = serde_json::from_slice(&bytes)
                    .map_err(|_| anyhow::anyhow!("invalid Qwen administrator settings"))?;
                anyhow::ensure!(
                    value.is_object()
                        && value.get("model").is_none()
                        && value.get("modelProviders").is_none()
                        && value.get("modelFallbacks").is_none()
                        && value.pointer("/security/auth").is_none(),
                    "Qwen administrator routing conflicts with session_model"
                );
                if path == system {
                    administrator = value;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => anyhow::bail!("Qwen administrator settings unavailable"),
        }
    }
    let generation = json!({"model":alias,"contextWindowSize":profile.model_context_limit,
        "samplingParams":{"max_tokens":profile.model_output_limit},
        "extra_body":{"model":profile.model_alias}});
    let managed = json!({
        "security":{"auth":{"selectedType":"openai"}},
        "model":{"name":alias,"enableOpenAILogging":false},
        "modelProviders":{"openai":[{"id":alias,"baseUrl":format!("{}/v1",endpoint.trim_end_matches('/')),
            "envKey":"OPENAI_API_KEY","generationConfig":{
                "contextWindowSize":profile.model_context_limit,
                "samplingParams":{"max_tokens":profile.model_output_limit},
                "extra_body":{"model":profile.model_alias}
            }}]},
        "general":{"enableAutoUpdate":false},
        "telemetry":{"enabled":false},
        "advanced":{"runtimeOutputDir":runtime}
    });
    for (key, value) in managed.as_object().unwrap() {
        if matches!(key.as_str(), "security" | "general" | "advanced" | "tools") {
            let section = administrator.as_object_mut().unwrap().entry(key).or_insert(json!({}));
            anyhow::ensure!(section.is_object(), "invalid Qwen administrator section");
            section.as_object_mut().unwrap().extend(value.as_object().unwrap().clone());
        } else {
            administrator[key] = value.clone();
        }
    }
    let settings = administrator;
    let path = profile.write_config("settings.json", &serde_json::to_vec(&settings)?)?;
    let mut environment = HashMap::from([
        ("QWEN_HOME".into(), home),
        ("QWEN_CODE_SYSTEM_DEFAULTS_PATH".into(), defaults.to_string_lossy().into_owned()),
        ("QWEN_RUNTIME_DIR".into(), runtime.to_string_lossy().into_owned()),
        ("QWEN_CODE_SYSTEM_SETTINGS_PATH".into(), path.to_string_lossy().into_owned()),
        ("OPENAI_API_KEY".into(), profile.binding.bearer_token().into()),
        ("OPENAI_BASE_URL".into(), format!("{}/v1", endpoint.trim_end_matches('/'))),
        ("OPENAI_MODEL".into(), alias.clone()),
        ("SHIJU_QWEN_MODEL_LOCK".into(), profile.model_alias.clone()),
        ("SHIJU_QWEN_GENERATION_CONFIG".into(), serde_json::to_string(&generation)?),
    ]);
    for key in [
        "QWEN_CODE_RELAUNCH_ARGS",
        "NODE_OPTIONS",
        "NODE_PATH",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "NO_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
        "no_proxy",
    ] {
        environment.insert(key.into(), String::new());
    }
    profile.overlay_environment(environment)?;
    #[cfg(windows)]
    profile.isolate_connection_environment();
    profile.append_arguments(&[
        "--shiju-model-source".into(),
        "--auth-type".into(),
        "openai".into(),
        "--model".into(),
        alias,
        "--openai-base-url".into(),
        format!("{}/v1", endpoint.trim_end_matches('/')),
    ])?;
    Ok(())
}

/// Installation identity includes the Node executable, absolute JS entry and
/// fixed base arguments. Never infer it from node.exe or a script basename.
#[cfg(windows)]
fn verify_windows_arguments(command: &str, args: &[String]) -> anyhow::Result<()> {
    acp_agent_registry::verify_windows_acp_installation("qwen", command, args)
        .map_err(anyhow::Error::msg)?;
    anyhow::ensure!(
        args.len() == 3 && args[1..] == ["--acp", "--experimental-skills"],
        "Qwen requires the reviewed Windows Node/JS arguments"
    );
    Ok(())
}

#[cfg(windows)]
fn windows_history_directory(profile: &AcpLaunchProfile) -> anyhow::Result<std::path::PathBuf> {
    use sha2::{Digest, Sha256};
    let root = profile.state_root.as_deref()
        .ok_or_else(|| anyhow::anyhow!("missing Qwen persistent state root"))?;
    let _guard = config_runtime_paths::windows_private_dir::DirectoryGuard::open(root)?;
    let identity = profile.binding.identity();
    // Relay/model rotation must not discard history, nor share it across tenants.
    let session = hex::encode(Sha256::digest(serde_json::to_vec(&json!({
        "tenant": identity.tenant, "user": identity.tenant.user_id(),
        "project": identity.project, "session": identity.session,
    }))?));
    let runtime = root.join("shiju-acp-qwen-history").join(session);
    prepare_runtime_directory(&runtime)?;
    Ok(runtime)
}

#[cfg(all(test, not(windows)))]
#[path = "qwen_tests.rs"]
mod tests;

#[cfg(all(test, target_os = "linux"))]
#[path = "qwen_linux_tests.rs"]
mod linux_tests;

fn prepare_runtime_directory(runtime: &std::path::Path) -> anyhow::Result<()> {
    anyhow::ensure!(runtime.is_absolute() && runtime.parent().is_some(), "invalid Qwen runtime path");
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
        for path in [runtime.parent().unwrap(), runtime] {
            match std::fs::DirBuilder::new().mode(0o700).create(path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error.into()),
            }
            let metadata = path.symlink_metadata()?;
            anyhow::ensure!(
                metadata.is_dir()
                    && !metadata.file_type().is_symlink()
                    && metadata.uid() == unsafe { libc::geteuid() }
                    && metadata.permissions().mode() & 0o777 == 0o700,
                "insecure Qwen runtime"
            );
        }
    }
    #[cfg(windows)]
    for path in [runtime.parent().unwrap(), runtime] {
        super::super::windows_private_dir::create_or_verify(path)?;
    }
    #[cfg(not(any(unix, windows)))]
    anyhow::bail!("Qwen runtime ACL verification unavailable");
    Ok(())
}

fn administrator_settings_path() -> &'static std::path::Path {
    #[cfg(target_os = "macos")]
    let path = "/Library/Application Support/QwenCode/settings.json";
    // Qwen 0.26.7 uses this literal path, independently of ProgramData overrides.
    #[cfg(windows)]
    let path = r"C:\ProgramData\qwen-code\settings.json";
    #[cfg(not(any(target_os = "macos", windows)))]
    let path = "/etc/qwen-code/settings.json";
    std::path::Path::new(path)
}

#[cfg(all(test, windows))]
#[path = "qwen_windows_tests.rs"]
mod windows_tests;
