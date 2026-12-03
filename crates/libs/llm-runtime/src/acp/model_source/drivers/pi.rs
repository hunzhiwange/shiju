use super::AcpLaunchProfile;
use model_protocols::ModelProtocol;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::Write, path::Path};

pub(super) fn source_protocol(api: &model_types::ApiInfo) -> ModelProtocol {
    if model_transport::routing_selection::configured_api_protocol(api) == Ok(ModelProtocol::Responses)
    {
        ModelProtocol::Responses
    } else {
        ModelProtocol::Chat
    }
}

pub fn configure(profile: &mut AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
    #[cfg(windows)]
    return configure_native(profile, endpoint);

    #[cfg(not(windows))]
    configure_script(profile, endpoint)
}

#[cfg(not(windows))]
fn configure_script(profile: &mut AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
    let command = Path::new(&profile.config().command);
    anyhow::ensure!(command.is_absolute(), "Pi requires the pinned patched adapter executable");
    acp_agent_registry::verify_reviewed_agent_executable("pi", &profile.config().command)
        .map_err(anyhow::Error::msg)?;
    let installed_engine = command
        .canonicalize()
        .ok()
        .and_then(|path| {
            path.parent()?
                .parent()?
                .parent()
                .map(|modules| modules.join("@mariozechner/pi-coding-agent/dist/cli.js"))
        })
        .filter(|path| path.is_file());
    let engine = if cfg!(target_os = "linux") {
        let engine = installed_engine
            .ok_or_else(|| anyhow::anyhow!("Linux Pi requires the co-installed native engine"))?;
        anyhow::ensure!(
            engine.canonicalize()? == engine,
            "Linux Pi native engine must be inside the reviewed runtime"
        );
        engine
    } else {
        let engine = installed_engine
            .or_else(|| {
                std::env::var_os("PATH").and_then(|paths| {
                    std::env::split_paths(&paths)
                        .map(|path| path.join("pi"))
                        .find(|path| path.is_file())
                })
            })
            .ok_or_else(|| anyhow::anyhow!("pinned native Pi executable is not installed"))?;
        engine.canonicalize()?
    };
    anyhow::ensure!(
        hex::encode(Sha256::digest(std::fs::read(&engine)?))
            == "e959f463b06ddd15ed882783ac02f39ecaeef950ef967da86380f39dda6595fa",
        "native Pi executable differs from reviewed 0.73.1 build"
    );
    configure_native(profile, endpoint)?;
    profile.overlay_environment(HashMap::from([(
        "PI_ACP_PI_COMMAND".into(),
        engine.to_string_lossy().into_owned(),
    )]))
}

/// Configuration boundary is exercised separately from supplier artifact identity.
#[doc(hidden)]
pub fn configure_native(profile: &mut AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
    #[cfg(windows)]
    verify_windows_entry(&profile.config().command, &profile.config().args)?;
    #[cfg(not(windows))]
    anyhow::ensure!(
        profile.config().args.is_empty(),
        "Pi adapter accepts no model-source arguments"
    );
    anyhow::ensure!(!profile.model_alias.is_empty(), "Pi requires a selected model");
    anyhow::ensure!(
        !profile.config().env.keys().any(|key| conflicting_environment(key)),
        "conflicting Pi model-source environment"
    );
    let url =
        reqwest::Url::parse(endpoint).map_err(|_| anyhow::anyhow!("invalid Pi relay endpoint"))?;
    anyhow::ensure!(
        url.scheme() == "http"
            && url.host_str() == Some("127.0.0.1")
            && url.port().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none(),
        "Pi requires an owned loopback relay"
    );
    let root = profile.state_root.as_deref().unwrap_or(profile.directory());
    anyhow::ensure!(root.is_absolute() && root.is_dir(), "invalid Pi state root");
    let identity = profile.binding.identity();
    // Model rotation retains native history, while other sources/sessions never share it.
    let reference = hex::encode(Sha256::digest(serde_json::to_vec(&json!({
        "tenant": identity.tenant, "project": identity.project, "session": identity.session,
    }))?));
    let parent = root.join("acp-pi-session-model");
    private_directory(&parent)?;
    let state = parent.join(reference);
    private_directory(&state)?;
    let native = profile.directory().join("native");
    let sessions = state.join("sessions");
    private_directory(&sessions)?;
    let acp = state.join("acp");
    private_directory(&native)?;
    private_directory(&acp)?;
    let mut environment = HashMap::from([
        ("PI_CODING_AGENT_DIR".into(), native.to_string_lossy().into_owned()),
        ("PI_ACP_STATE_DIR".into(), acp.to_string_lossy().into_owned()),
        ("VW_PI_RELAY_TOKEN".into(), profile.binding.bearer_token().to_owned()),
        ("NODE_OPTIONS".into(), String::new()),
        ("NODE_PATH".into(), String::new()),
        ("PI_PACKAGE_DIR".into(), String::new()),
        ("PI_OFFLINE".into(), "1".into()),
        ("PI_SKIP_VERSION_CHECK".into(), "1".into()),
        ("BUN_OPTIONS".into(), String::new()),
    ]);
    // Pi's built-in providers must not discover an ambient account alongside our model.
    for key in [
        "OPENAI_API_KEY",
        "AZURE_OPENAI_API_KEY",
        "GEMINI_API_KEY",
        "GROQ_API_KEY",
        "CEREBRAS_API_KEY",
        "XAI_API_KEY",
        "OPENROUTER_API_KEY",
        "AI_GATEWAY_API_KEY",
        "ZAI_API_KEY",
        "MISTRAL_API_KEY",
        "MINIMAX_API_KEY",
        "MINIMAX_CN_API_KEY",
        "HF_TOKEN",
        "OPENCODE_API_KEY",
        "KIMI_API_KEY",
        "COPILOT_GITHUB_TOKEN",
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "ANTHROPIC_OAUTH_TOKEN",
        "ANTHROPIC_API_KEY",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        environment.insert(key.into(), String::new());
    }
    environment.insert("NO_PROXY".into(), "127.0.0.1,localhost".into());
    environment.insert("no_proxy".into(), "127.0.0.1,localhost".into());
    #[cfg(windows)]
    environment.extend(windows_private_environment(&native)?);
    profile.overlay_environment(environment)?;
    #[cfg(windows)]
    profile.isolate_connection_environment();
    let api = if profile.model_api.as_ref().map(source_protocol) == Some(ModelProtocol::Responses) {
        "openai-responses"
    } else {
        "openai-completions"
    };
    publish(
        &native,
        "models.json",
        &json!({"providers": {"session-provider": {
            "baseUrl": format!("{endpoint}/v1"), "api": api,
            "apiKey": "VW_PI_RELAY_TOKEN", "models": [{
                "id": profile.model_alias, "reasoning": false,
                "input": profile.model_input_modalities(),
                "contextWindow": profile.model_context_limit.max(1),
                "maxTokens": profile.model_output_limit.max(1),
                "compat": {"supportsDeveloperRole": false, "supportsReasoningEffort": false}
            }]
        }}}),
    )?;
    publish(
        &native,
        "settings.json",
        &json!({
            "defaultProvider": "session-provider", "defaultModel": profile.model_alias,
            "quietStartup": true, "enableSkillCommands": false,
        "sessionDir": sessions,
        }),
    )?;
    profile.session_model_id = Some(format!("session-provider/{}", profile.model_alias));
    Ok(())
}

// This is the installation identity, independent of capability publication.
// Both model-source flags stay disabled until Windows isolation is accepted.
#[cfg(windows)]
fn verify_windows_entry(command: &str, args: &[String]) -> anyhow::Result<()> {
    acp_agent_registry::verify_windows_acp_installation("pi", command, args)
        .map_err(anyhow::Error::msg)?;
    let engine = windows_entry_paths(command, args)?;
    anyhow::ensure!(
        hex::encode(Sha256::digest(std::fs::read(engine)?))
            == "e959f463b06ddd15ed882783ac02f39ecaeef950ef967da86380f39dda6595fa",
        "Windows Pi engine differs from reviewed 0.73.1 build"
    );
    Ok(())
}

#[cfg(windows)]
fn windows_entry_paths(command: &str, args: &[String]) -> anyhow::Result<std::path::PathBuf> {
    let node = Path::new(command);
    anyhow::ensure!(
        node.is_absolute() && node.file_name() == Some(std::ffi::OsStr::new("node.exe")),
        "Windows Pi requires the reviewed native Node interpreter"
    );
    let root = node.parent().ok_or_else(|| anyhow::anyhow!("Invalid Windows Pi runtime root"))?;
    anyhow::ensure!(
        args.len() == 1 && Path::new(&args[0]) == root.join("node_modules/pi-acp/dist/index.js"),
        "Windows Pi requires the exact reviewed adapter arguments"
    );
    Ok(root.join("engine/node_modules/@mariozechner/pi-coding-agent/dist/cli.js"))
}

fn conflicting_environment(key: &str) -> bool {
    let key = key.to_ascii_uppercase();
    key.starts_with("PI_")
        || key.starts_with("VW_PI_")
        || matches!(
            key.as_str(),
            "HOME" | "USERPROFILE" | "PATH" | "NODE_PATH" | "NODE_OPTIONS" | "BUN_OPTIONS"
        )
        || (cfg!(windows)
            && (key.starts_with("XDG_")
                || matches!(key.as_str(), "APPDATA" | "LOCALAPPDATA" | "TEMP" | "TMP")))
}

// The Windows bundle binds HOME/USERPROFILE to native before opening state.
// Additional supplier lookup paths also stay in the request's private directory.
#[cfg(windows)]
fn windows_private_environment(native: &Path) -> anyhow::Result<HashMap<String, String>> {
    use config_runtime_paths::windows_private_dir::DirectoryGuard;

    anyhow::ensure!(native.is_absolute(), "invalid Pi private configuration directory");
    let _guard = DirectoryGuard::open(native)?;
    private_directory(native)?;
    let mut environment = HashMap::new();
    for (directory, keys) in [
        ("config", &["APPDATA", "XDG_CONFIG_HOME", "XDG_CONFIG_DIRS"][..]),
        ("data", &["LOCALAPPDATA", "XDG_DATA_HOME", "XDG_DATA_DIRS"][..]),
        ("state", &["XDG_STATE_HOME"][..]),
        ("cache", &["XDG_CACHE_HOME"][..]),
        ("runtime", &["XDG_RUNTIME_DIR"][..]),
        ("temp", &["TEMP", "TMP"][..]),
    ] {
        let path = native.join(directory);
        private_directory(&path)?;
        for key in keys {
            environment.insert((*key).to_owned(), path.to_string_lossy().into_owned());
        }
    }
    Ok(environment)
}

fn publish(directory: &Path, name: &str, value: &serde_json::Value) -> anyhow::Result<()> {
    #[cfg(windows)]
    let _guard = {
        use super::super::windows_private_dir::validate_file_name;
        use config_runtime_paths::windows_private_dir::DirectoryGuard;

        validate_file_name(std::ffi::OsStr::new(name))?;
        let guard = DirectoryGuard::open(directory)?;
        private_directory(directory)?;
        guard
    };
    let path = directory.join(name);
    #[cfg(not(windows))]
    if let Ok(metadata) = path.symlink_metadata() {
        anyhow::ensure!(
            metadata.is_file() && !metadata.file_type().is_symlink(),
            "unsafe Pi config file"
        );
    }
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    #[cfg(windows)]
    super::super::windows_private_dir::verify_credential_file(file.as_file())?;
    file.write_all(&serde_json::to_vec(value)?)?;
    file.as_file().sync_all()?;
    #[cfg(windows)]
    file.persist_noclobber(path).map_err(|_| anyhow::anyhow!("cannot publish Pi configuration"))?;
    #[cfg(not(windows))]
    file.persist(path).map_err(|_| anyhow::anyhow!("cannot publish Pi configuration"))?;
    Ok(())
}

fn private_directory(path: &Path) -> anyhow::Result<()> {
    #[cfg(unix)]
    {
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
            "insecure Pi state directory"
        );
        Ok(())
    }
    #[cfg(windows)]
    return super::super::windows_private_dir::create_or_verify(path);
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        anyhow::bail!("Pi private state ACL verification unavailable")
    }
}

#[cfg(all(test, windows))]
#[path = "pi_windows_tests.rs"]
mod windows_tests;

#[cfg(all(test, target_os = "macos"))]
#[path = "pi_macos_tests.rs"]
mod macos_tests;
