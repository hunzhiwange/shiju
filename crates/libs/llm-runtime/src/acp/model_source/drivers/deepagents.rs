//! Reviewed DeepAgents 0.1.42 uses an explicit OpenAI Chat model and private relay.
use super::AcpLaunchProfile;
use std::collections::HashMap;

/// Production skill selection requires a reviewed session-model launch.
pub const fn supports_session_view_target() -> bool {
    cfg!(all(target_os = "macos", target_arch = "aarch64"))
}

pub fn configure(
    profile: &mut AcpLaunchProfile,
    endpoint: &str,
    directory: &str,
) -> anyhow::Result<()> {
    #[cfg(windows)]
    acp_agent_registry::verify_windows_acp_installation(
        "deepagents",
        &profile.config().command,
        &profile.config().args,
    )
    .map_err(anyhow::Error::msg)?;
    #[cfg(not(windows))]
    anyhow::ensure!(
        profile.config().args.is_empty(),
        "DeepAgents custom arguments are not verified"
    );
    anyhow::ensure!(
        profile.config().env.keys().all(|key| key == super::super::profile::REFERENCE_ENV),
        "DeepAgents custom environment is not verified"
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
        "DeepAgents requires a private loopback relay"
    );
    anyhow::ensure!(
        profile.model_supports_tool_call
            && !profile.model_alias.is_empty()
            && !profile.model_alias.chars().any(char::is_whitespace)
            && !profile.model_alias.contains('='),
        "DeepAgents requires a selected tool-capable model with a literal model ID"
    );
    #[cfg(windows)]
    let private_config = {
        let reference = &profile.config().env[super::super::profile::REFERENCE_ENV];
        let settings = windows_launch_settings(&profile.model_alias, reference, directory)?;
        profile.write_config("deepagents.json", &serde_json::to_vec(&settings)?)?
    };
    profile.overlay_environment(HashMap::from([
        ("OPENAI_BASE_URL".into(), format!("{}/v1", endpoint.trim_end_matches('/'))),
        ("OPENAI_API_KEY".into(), profile.binding.bearer_token().into()),
        ("LANGCHAIN_TRACING_V2".into(), "false".into()),
        ("LANGSMITH_TRACING".into(), "false".into()),
    ]))?;
    #[cfg(windows)]
    {
        // Keep the exact installed argv; bind model/workspace in a private file.
        return profile.overlay_environment(HashMap::from([(
            "SHIJU_DEEPAGENTS_CONFIG".into(),
            private_config.to_string_lossy().into_owned(),
        )]));
    }
    #[cfg(not(windows))]
    profile.append_arguments(&[
        "--model".into(),
        format!("openai:{}", profile.model_alias),
        "--workspace".into(),
        directory.into(),
    ])
}

#[cfg(windows)]
fn windows_launch_settings(
    model: &str,
    reference: &str,
    directory: &str,
) -> anyhow::Result<serde_json::Value> {
    let suffix = reference.strip_prefix("vw-session-model:").unwrap_or_default();
    anyhow::ensure!(
        !model.is_empty()
            && !model.chars().any(|c| c.is_whitespace() || c.is_control() || c == '=')
            && suffix.len() == 64
            && suffix.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "DeepAgents requires the current private model binding"
    );
    let workspace = std::path::Path::new(directory);
    anyhow::ensure!(
        workspace.is_absolute() && workspace.is_dir(),
        "DeepAgents workspace must be absolute"
    );
    Ok(
        serde_json::json!({"model": model, "reference": reference, "workspace": workspace.canonicalize()?}),
    )
}

#[cfg(test)]
#[path = "deepagents_linux_tests.rs"]
mod linux_tests;

#[cfg(all(test, windows))]
#[path = "deepagents_windows_tests.rs"]
mod windows_tests;
