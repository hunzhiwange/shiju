//! Windows binding for the pinned Gemini bundle. Capability publication remains
//! controlled by the installation contract, independently of this driver.
use super::AcpLaunchProfile;
use config_runtime_paths::windows_private_dir::DirectoryGuard;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

pub(crate) struct State {
    // Keep history and administrator directories pinned through the child lease.
    _guards: Vec<DirectoryGuard>,
}

pub(super) fn configure(profile: &mut AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        cfg!(target_arch = "x86_64"),
        "Gemini Windows ARM64 binding awaits native acceptance"
    );
    verify_arguments(&profile.config().command, &profile.config().args)?;
    configure_private(profile, endpoint, Path::new(r"C:\ProgramData\gemini-cli"))
}

fn verify_arguments(command: &str, args: &[String]) -> anyhow::Result<()> {
    // Installation verification includes every Node, JS and native helper file.
    acp_agent_registry::verify_windows_acp_installation("gemini", command, args)
        .map_err(anyhow::Error::msg)?;
    anyhow::ensure!(
        args.len() == 2 && args[1] == "--experimental-acp",
        "Gemini requires the reviewed Windows Node/JS arguments"
    );
    Ok(())
}

fn merge(target: &mut Value, source: Value) -> anyhow::Result<()> {
    anyhow::ensure!(source.is_object(), "invalid Gemini administrator settings");
    for (key, value) in source.as_object().unwrap() {
        if value.is_object() && target.get(key).is_some_and(Value::is_object) {
            merge(&mut target[key], value.clone())?;
        } else {
            target[key] = value.clone();
        }
    }
    Ok(())
}

fn administrator_settings(directory: &Path) -> anyhow::Result<(Value, Vec<DirectoryGuard>)> {
    let mut settings = json!({});
    let guard = match DirectoryGuard::open(directory) {
        Ok(guard) => guard,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok((settings, vec![]));
        }
        Err(error) => return Err(error.into()),
    };
    for name in ["system-defaults.json", "settings.json"] {
        let mut file = match fs::OpenOptions::new()
            .read(true)
            .custom_flags(0x00200000) // FILE_FLAG_OPEN_REPARSE_POINT
            .open(directory.join(name))
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        let metadata = file.metadata()?;
        anyhow::ensure!(
            metadata.is_file() && metadata.file_attributes() & 0x400 == 0,
            "Gemini administrator settings must be ordinary files"
        );
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let value: Value = serde_json::from_slice(&bytes)
            .map_err(|_| anyhow::anyhow!("invalid Gemini administrator settings"))?;
        anyhow::ensure!(
            value.is_object()
                && value.get("model").is_none()
                && value.get("modelConfigs").is_none()
                && value.pointer("/security/auth").is_none(),
            "Gemini administrator routing policy conflicts with session_model"
        );
        merge(&mut settings, value)?;
    }
    Ok((settings, vec![guard]))
}

fn history(profile: &AcpLaunchProfile) -> anyhow::Result<(PathBuf, Vec<DirectoryGuard>)> {
    let root = profile
        .state_root
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("missing Gemini persistent state root"))?;
    let reference = super::super::super::profile::launch_reference(profile.binding.identity())?;
    let reference = reference.strip_prefix("vw-session-model:").unwrap();
    let mut guards = vec![DirectoryGuard::open(root)?];
    let namespace = root.join("shiju-acp-gemini-history");
    guards.push(DirectoryGuard::open_private(&namespace, true)?);
    let directory = namespace.join(reference);
    guards.push(DirectoryGuard::open_private(&directory, true)?);
    Ok((directory, guards))
}

fn configure_private(
    profile: &mut AcpLaunchProfile,
    endpoint: &str,
    system: &Path,
) -> anyhow::Result<()> {
    anyhow::ensure!(profile.gemini_windows_state.is_none(), "Gemini profile is already configured");
    anyhow::ensure!(
        profile.config().env.len() == 1
            && profile.config().env.get(super::super::super::profile::REFERENCE_ENV)
                == Some(&super::super::super::profile::launch_reference(
                    profile.binding.identity()
                )?),
        "Windows Gemini requires a gateway-owned launch environment"
    );
    let (mut settings, mut guards) = administrator_settings(system)?;
    // Preserve all administrator policy siblings, including directory trust and
    // tool restrictions. Routing conflicts above fail before private state exists.
    for section in ["security", "advanced"] {
        let value = settings.as_object_mut().unwrap().entry(section).or_insert(json!({}));
        anyhow::ensure!(value.is_object(), "invalid Gemini administrator section");
    }
    settings["security"]["auth"] = json!({"selectedType":"gateway"});
    settings["advanced"]["ignoreLocalEnv"] = true.into();
    settings["model"] = json!({"name":profile.model_alias});
    settings["modelConfigs"] = json!({"aliases":{},"customAliases":{},"overrides":[{
        "match":{},"modelConfig":{"model":profile.model_alias}}],"customOverrides":[]});
    let (history, history_guards) = history(profile)?;
    guards.extend(history_guards);
    let path = profile.write_config("managed-settings.json", &serde_json::to_vec(&settings)?)?;
    // Snapshot both administrator layers. Never inherit an environment path
    // override or let the child re-read defaults after this policy check.
    let defaults = profile.write_config("system-defaults.json", b"{}")?;
    let mut env = HashMap::from([
        ("SHIJU_GEMINI_HISTORY_ROOT".into(), history.to_string_lossy().into_owned()),
        ("GEMINI_CLI_HOME".into(), profile.directory().to_string_lossy().into_owned()),
        ("GEMINI_CLI_SYSTEM_SETTINGS_PATH".into(), path.to_string_lossy().into_owned()),
        ("GEMINI_CLI_SYSTEM_DEFAULTS_PATH".into(), defaults.to_string_lossy().into_owned()),
        ("GOOGLE_GEMINI_BASE_URL".into(), endpoint.trim_end_matches('/').into()),
        ("GEMINI_API_KEY".into(), profile.binding.bearer_token().into()),
        ("GEMINI_MODEL".into(), profile.model_alias.clone()),
    ]);
    for key in [
        "GOOGLE_GENAI_USE_GCA",
        "GOOGLE_GENAI_USE_VERTEXAI",
        "GEMINI_CLI_USE_COMPUTE_ADC",
        "CLOUD_SHELL",
    ] {
        env.insert(key.into(), "false".into());
    }
    for key in [
        "GOOGLE_API_KEY",
        "GOOGLE_APPLICATION_CREDENTIALS",
        "GOOGLE_VERTEX_BASE_URL",
        "GEMINI_CLI_AUTH_OVERRIDE",
        "GEMINI_CLI_CUSTOM_HEADERS",
        "GEMINI_API_KEY_AUTH_MECHANISM",
        "GOOGLE_GENAI_API_VERSION",
        "DEBUG",
        "DEBUG_MODE",
        "NODE_OPTIONS",
        "NODE_PATH",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "NO_PROXY",
    ] {
        env.insert(key.into(), String::new());
    }
    profile.overlay_environment(env)?;
    profile.isolate_connection_environment();
    profile.append_arguments(&["--shiju-model-source".into()])?;
    profile.gemini_windows_state = Some(State { _guards: guards });
    Ok(())
}

#[cfg(test)]
#[path = "gemini_windows_binding_tests.rs"]
mod tests;
