use super::AcpLaunchProfile;
use std::collections::HashMap;

#[cfg(all(test, target_os = "macos"))]
#[path = "claude_macos_tests.rs"]
mod claude_macos_tests;

#[cfg(all(test, target_os = "linux"))]
#[path = "claude_linux_tests.rs"]
mod claude_linux_tests;

#[cfg(all(test, target_os = "windows"))]
#[path = "claude_windows_tests.rs"]
mod claude_windows_tests;

pub(crate) fn is_openai_responses_bridge(route: &provider_protocol_routes::ProtocolRoute) -> bool {
    use model_protocols::{ModelProtocol, ProtocolAuthentication};
    route.binding.provider == "openai"
        && route.source == ModelProtocol::Messages
        && route.target == ModelProtocol::Responses
        && matches!(
            route.endpoint.url.as_str(),
            "https://api.openai.com/v1/responses"
                | model_transport::provider_transport::CODEX_OAUTH_RESPONSES_URL
        )
        && matches!(
            route.endpoint.authentication,
            ProtocolAuthentication::Bearer {} | ProtocolAuthentication::OAuthBearer {}
        )
}

pub fn configure(profile: &mut AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
    let url = reqwest::Url::parse(endpoint)
        .map_err(|_| anyhow::anyhow!("Claude relay endpoint is invalid"))?;
    anyhow::ensure!(
        url.scheme() == "http"
            && url.host_str() == Some("127.0.0.1")
            && url.port().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && url.path() == "/",
        "Claude requires a loopback relay endpoint"
    );
    let config = profile.config();
    let program =
        std::path::Path::new(config.command.trim()).file_name().and_then(|name| name.to_str());
    anyhow::ensure!(
        program == Some("claude-agent-acp") && config.args.is_empty(),
        "Claude managed launch requires verified ACP adapter arguments"
    );
    let route = super::launch_route("claude", profile)?;
    let native_messages = !route.conversion_required;
    let bound_responses = profile.model_has_connection && is_openai_responses_bridge(&route);
    anyhow::ensure!(
        (profile.model_supports_temperature || bound_responses) && profile.model_supports_tool_call,
        "Claude requires a selected model supporting temperature and tools"
    );
    let model = profile.model_alias.clone();
    let mut env = HashMap::from([
        // The reviewed SDKs filter provider/model settings overrides while preserving
        // project permissions and instructions when the host owns the provider.
        ("CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST".into(), "1".into()),
        ("ANTHROPIC_BASE_URL".into(), endpoint.trim_end_matches('/').into()),
        ("ANTHROPIC_AUTH_TOKEN".into(), profile.binding.bearer_token().into()),
        ("ANTHROPIC_API_KEY".into(), String::new()),
        ("ANTHROPIC_CUSTOM_HEADERS".into(), String::new()),
        ("CLAUDE_CODE_OAUTH_TOKEN".into(), String::new()),
        ("CLAUDE_CODE_OAUTH_TOKEN_FILE_DESCRIPTOR".into(), String::new()),
        ("CLAUDE_CODE_API_KEY_FILE_DESCRIPTOR".into(), String::new()),
        ("CLAUDE_CODE_EXECUTABLE".into(), String::new()),
        ("CLAUDE_CODE_USE_BEDROCK".into(), "0".into()),
        ("CLAUDE_CODE_USE_VERTEX".into(), "0".into()),
        ("CLAUDE_CODE_USE_FOUNDRY".into(), "0".into()),
        ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC".into(), "1".into()),
        ("DISABLE_AUTOUPDATER".into(), "1".into()),
    ]);
    if !native_messages {
        // Claude emits native context edits with adaptive thinking. The relay
        // can convert thinking and tool turns without that Messages extension.
        env.insert("CLAUDE_CODE_DISABLE_EXPERIMENTAL_BETAS".into(), "1".into());
    }
    env.insert(
        "CLAUDE_CODE_MAX_OUTPUT_TOKENS".into(),
        if profile.model_output_limit == 0 {
            model_state::DEFAULT_MODEL_OUTPUT_LIMIT.to_string()
        } else {
            profile.model_output_limit.to_string()
        },
    );
    let converted_thinking = profile.model_api.as_ref().is_some_and(|api| {
        model_protocol::messages_thinking::supports(api, &profile.binding.identity().provider)
    });
    if !profile.model_supports_reasoning || !native_messages && !converted_thinking {
        // SDK 0.2.96 honors zero by omitting adaptive thinking/context edits.
        // Enable thinking only for native or explicitly expressible converted models.
        env.insert("MAX_THINKING_TOKENS".into(), "0".into());
    }
    for key in [
        "ANTHROPIC_MODEL",
        "ANTHROPIC_SMALL_FAST_MODEL",
        "ANTHROPIC_DEFAULT_OPUS_MODEL",
        "ANTHROPIC_DEFAULT_SONNET_MODEL",
        "ANTHROPIC_DEFAULT_HAIKU_MODEL",
        "CLAUDE_CODE_SUBAGENT_MODEL",
    ] {
        env.insert(key.into(), model.clone());
    }
    // Enterprise policy remains authoritative. Refuse routing overrides instead of
    // silently sending the session to an enterprise account/backend.
    #[cfg(target_os = "linux")]
    validate_linux_managed_settings(std::path::Path::new("/etc/claude-code"))?;
    #[cfg(target_os = "macos")]
    let managed =
        std::path::Path::new("/Library/Application Support/ClaudeCode/managed-settings.json");
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let managed = std::path::Path::new("/etc/claude-code/managed-settings.json");
    #[cfg(not(target_os = "linux"))]
    match std::fs::read(managed) {
        Ok(bytes) => validate_managed_settings(&bytes)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => anyhow::bail!("Claude managed settings cannot be verified"),
    }
    anyhow::ensure!(
        !profile.config().env.keys().any(|key| {
            let key = key.to_ascii_uppercase();
            [
                "ANTHROPIC_",
                "CLAUDE_",
                "AWS_",
                "GOOGLE_",
                "AZURE_",
                "NODE_",
                "DYLD_",
                "LD_",
                "HTTP_PROXY",
                "HTTPS_PROXY",
                "ALL_PROXY",
                "NO_PROXY",
            ]
            .into_iter()
            .any(|prefix| key.starts_with(prefix))
                || key == "PATH"
        }),
        "conflicting Claude model or authentication environment"
    );
    let settings =
        serde_json::to_vec(&serde_json::json!({"model": model, "env": env, "apiKeyHelper": ""}))?;
    env.insert(
        "CLAUDE_CONFIG_DIR".into(),
        profile.claude_state_directory()?.to_string_lossy().into_owned(),
    );
    env.insert(
        "VW_ACP_CLAUDE_SETTINGS".into(),
        profile.directory().join("settings.json").to_string_lossy().into_owned(),
    );
    env.insert(
        "VW_ACP_CLAUDE_NATIVE_MESSAGES".into(),
        if native_messages { "1" } else { "0" }.into(),
    );
    // Validate all explicit overrides before publishing private launch material.
    profile.overlay_environment(env)?;
    profile.write_config("settings.json", &settings)?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub(crate) fn validate_linux_managed_settings(root: &std::path::Path) -> anyhow::Result<()> {
    use std::{fs, io::ErrorKind};

    fn validate_file(path: &std::path::Path) -> anyhow::Result<()> {
        let cannot_verify = |_| anyhow::anyhow!("Claude managed settings cannot be verified");
        let metadata = fs::metadata(path).map_err(cannot_verify)?;
        anyhow::ensure!(metadata.is_file(), "Claude managed settings cannot be verified");
        validate_managed_settings(&fs::read(path).map_err(cannot_verify)?)
    }

    let base = root.join("managed-settings.json");
    match fs::symlink_metadata(&base) {
        Ok(_) => validate_file(&base)?,
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(_) => anyhow::bail!("Claude managed settings cannot be verified"),
    }
    let directory = root.join("managed-settings.d");
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            anyhow::ensure!(
                matches!(fs::symlink_metadata(&directory), Err(error) if error.kind() == ErrorKind::NotFound),
                "Claude managed settings cannot be verified"
            );
            return Ok(());
        }
        Err(_) => anyhow::bail!("Claude managed settings cannot be verified"),
    };
    for entry in entries {
        let entry = entry.map_err(|_| anyhow::anyhow!("Claude managed settings cannot be verified"))?;
        let kind =
            entry.file_type().map_err(|_| anyhow::anyhow!("Claude managed settings cannot be verified"))?;
        let name = entry.file_name();
        let name = name.as_encoded_bytes();
        if (kind.is_file() || kind.is_symlink()) && !name.starts_with(b".") && name.ends_with(b".json") {
            validate_file(&entry.path())?;
        }
    }
    Ok(())
}

pub fn validate_managed_settings(bytes: &[u8]) -> anyhow::Result<()> {
    let settings: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|_| anyhow::anyhow!("Claude managed settings cannot be verified"))?;
    anyhow::ensure!(settings.is_object(), "Claude managed settings cannot be verified");
    anyhow::ensure!(
        settings.get("env").is_none_or(serde_json::Value::is_object),
        "Claude managed settings cannot be verified"
    );
    let routing = settings.get("model").is_some()
        || settings.get("apiKeyHelper").is_some()
        || settings.get("env").and_then(serde_json::Value::as_object).is_some_and(|env| {
            env.keys().any(|key| {
                let key = key.to_ascii_uppercase();
                [
                    "ANTHROPIC_",
                    "CLAUDE_",
                    "AWS_",
                    "GOOGLE_",
                    "AZURE_",
                    "NODE_",
                    "HTTP_PROXY",
                    "HTTPS_PROXY",
                    "ALL_PROXY",
                    "NO_PROXY",
                ]
                .into_iter()
                .any(|prefix| key.starts_with(prefix))
            })
        });
    anyhow::ensure!(
        !routing,
        "Claude enterprise model or authentication policy conflicts with session_model"
    );
    Ok(())
}
