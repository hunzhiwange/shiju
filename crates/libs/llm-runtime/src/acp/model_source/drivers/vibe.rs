use super::AcpLaunchProfile;
use model_protocols::ModelProtocol;

pub(super) fn source_protocol(api: &model_types::ApiInfo) -> anyhow::Result<ModelProtocol> {
    Ok(match api.adapter.trim() {
        "openai" | "openai-compatible" => {
            let endpoint = reqwest::Url::parse(api.url.trim())
                .map_err(|_| anyhow::anyhow!("Vibe selected model endpoint is invalid"))?;
            if endpoint.path().trim_end_matches('/').ends_with("/responses") {
                ModelProtocol::Responses
            } else {
                ModelProtocol::Chat
            }
        }
        "openai-responses" => ModelProtocol::Responses,
        "anthropic" => ModelProtocol::Messages,
        // Vibe has no native Gemini adapter.
        "google" => ModelProtocol::Chat,
        _ => anyhow::bail!("Vibe selected model protocol is unsupported"),
    })
}

/// Requires the reviewed Mistral Vibe 3.0.4 session-binding patch. The explicit
/// flag makes an unpatched binary reject startup instead of ignoring isolation.
pub fn configure(profile: &mut AcpLaunchProfile, endpoint: &str) -> anyhow::Result<()> {
    #[cfg(windows)]
    acp_agent_registry::verify_windows_acp_launch(
        "vibe",
        &profile.config().command,
        &profile.config().args,
        true,
    )
    .map_err(anyhow::Error::msg)?;
    let api = profile
        .model_api
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("Vibe requires selected model transport metadata"))?;
    let protocol = source_protocol(api)?;
    let style = match protocol {
        ModelProtocol::Chat => "openai",
        ModelProtocol::Responses => "openai-responses",
        ModelProtocol::Messages => "anthropic",
        ModelProtocol::Gemini => anyhow::bail!("Vibe selected model protocol is unsupported"),
    };
    anyhow::ensure!(
        protocol == ModelProtocol::Responses || profile.model_supports_temperature,
        "Vibe requires a model supporting temperature"
    );
    anyhow::ensure!(
        profile.config().args.is_empty(),
        "Vibe session model rejects native launch flags"
    );
    let relay = reqwest::Url::parse(endpoint)
        .map_err(|_| anyhow::anyhow!("Vibe relay endpoint is invalid"))?;
    anyhow::ensure!(
        relay.scheme() == "http"
            && relay.host_str() == Some("127.0.0.1")
            && relay.port().is_some()
            && relay.username().is_empty()
            && relay.password().is_none()
            && relay.path() == "/"
            && relay.query().is_none()
            && relay.fragment().is_none(),
        "Vibe requires a loopback relay root"
    );
    let model = serde_json::json!({
        "name": profile.model_alias,
        "alias": "session-selected",
        "provider": "session-provider",
        "supports_images": profile.model_supports_image_input,
        "max_context_length": if profile.model_context_limit == 0 {
            model_state::DEFAULT_MODEL_CONTEXT_LIMIT
        } else {
            profile.model_context_limit
        },
        "max_output_tokens": if profile.model_output_limit == 0 {
            model_state::DEFAULT_MODEL_OUTPUT_LIMIT
        } else {
            profile.model_output_limit
        },
    });
    let settings = serde_json::json!({
        "active_model": "session-selected",
        "allowed_models": [profile.model_alias],
        "providers": [{
            "name": "session-provider",
            "api_base": if style == "anthropic" { endpoint.to_owned() } else { format!("{endpoint}/v1") },
            "api_key_env_var": "VW_VIBE_RELAY_TOKEN",
            "api_style": style,
            "backend": "generic",
        }],
        "models": [model.clone()],
        "compaction_model": model,
        "utility_models": {"title": "session-selected", "smart_approve": "session-selected"},
    });
    // Decode numbers before TOML serialization: arbitrary_precision JSON numbers
    // otherwise serialize as serde_json private structures instead of integers.
    let settings: toml::Value = serde_json::from_value(settings)?;
    let bytes = toml::to_string(&settings)?.into_bytes();
    profile.overlay_environment(std::collections::HashMap::from([
        ("VIBE_HOME".into(), profile.directory().to_string_lossy().into_owned()),
        ("VW_VIBE_RELAY_TOKEN".into(), profile.binding.bearer_token().to_owned()),
    ]))?;
    let path = profile.write_config("session-model.toml", &bytes)?;
    #[cfg(windows)]
    windows::bind_history(profile)?;
    profile.append_arguments(&[
        "--session-model-config".into(),
        path.to_string_lossy().into_owned(),
    ])?;
    Ok(())
}

#[cfg(windows)]
#[path = "vibe_windows.rs"]
mod windows;

#[cfg(test)]
#[path = "vibe_tests.rs"]
mod tests;

#[cfg(all(test, target_os = "linux"))]
#[path = "vibe_linux_tests.rs"]
mod linux_tests;
