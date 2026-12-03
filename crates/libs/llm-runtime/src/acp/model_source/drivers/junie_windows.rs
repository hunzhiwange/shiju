//! Official custom-model configuration; no changes to the supplier's JAR.
use super::AcpLaunchProfile;
use std::{collections::HashMap, path::Path};

pub(super) fn configure(
    profile: &mut AcpLaunchProfile,
    endpoint: &str,
    directory: &str,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        profile.config().args == ["--acp=true"]
            && profile.config().env.len() == 1
            && profile.config().env.contains_key(super::super::super::profile::REFERENCE_ENV),
        "Junie requires its reviewed ACP arguments and host-owned environment"
    );
    // Installation identity is distinct from public model-source admission.
    // The gateway and actual spawn still enforce the source gate separately.
    acp_agent_registry::verify_windows_acp_installation(
        "junie",
        &profile.config().command,
        &profile.config().args,
    )
    .map_err(anyhow::Error::msg)?;
    stage(profile, endpoint, Path::new(directory))
}

fn stage(profile: &mut AcpLaunchProfile, endpoint: &str, workspace: &Path) -> anyhow::Result<()> {
    let endpoint = url::Url::parse(endpoint)?;
    anyhow::ensure!(
        endpoint.scheme() == "http"
            && endpoint.host_str() == Some("127.0.0.1")
            && endpoint.port().is_some_and(|port| port != 0)
            && endpoint.path() == "/"
            && endpoint.query().is_none()
            && endpoint.fragment().is_none()
            && endpoint.username().is_empty()
            && endpoint.password().is_none(),
        "Junie requires the request-owned loopback relay"
    );
    anyhow::ensure!(
        profile.model_supports_tool_call
            && !profile.model_alias.trim().is_empty()
            && profile.model_context_limit > 0
            && profile.managed_mcp.is_none(),
        "Junie Windows model-only launch requires a tool-capable model without MCP"
    );
    let workspace = workspace.canonicalize()?;
    anyhow::ensure!(workspace.is_dir() && workspace.parent().is_some(), "Invalid Junie workspace");
    let reference = super::super::super::profile::launch_reference(profile.binding.identity())?;
    anyhow::ensure!(
        profile.config().env.get(super::super::super::profile::REFERENCE_ENV) == Some(&reference)
            && profile.binding.identity().session.ends_with(":junie"),
        "Junie launch reference mismatch"
    );
    let endpoint = endpoint.as_str().trim_end_matches('/');
    let models = profile.directory().join("models");
    let state = profile.directory().join("state");
    super::super::super::windows_private_dir::create_or_verify(&models)?;
    super::super::super::windows_private_dir::create_or_verify(&state)?;
    let model = serde_json::to_vec(&serde_json::json!({
        "id": profile.model_alias, "baseUrl": format!("{endpoint}/v1/chat/completions"),
        "apiType": "OpenAICompletion", "apiKey": profile.binding.bearer_token(),
        "maxContextLength": profile.model_context_limit,
    }))?;
    let source = profile.write_config("shiju.json", &model)?;
    let destination = models.join("shiju.json");
    anyhow::ensure!(!destination.try_exists()?, "Junie model profile already exists");
    // Both directories are private and the target must be new. Never overwrite
    // existing profiles, including leftovers from a failed preparation.
    std::fs::hard_link(&source, &destination)?;
    std::fs::remove_file(&source)?;
    let content = serde_json::to_vec(&serde_json::json!({
        "reference": reference, "model": profile.model_alias, "endpoint": endpoint,
        "token": profile.binding.bearer_token(), "context": profile.model_context_limit,
        "workspace": workspace,
    }))?;
    let config = profile.write_config("junie.json", &content)?;
    profile.overlay_environment(HashMap::from([(
        acp_agent_registry::junie_windows::CONFIG_ENV.into(),
        config.to_string_lossy().into_owned(),
    )]))?;
    profile.session_model_id = Some("v1:6:custom:custom:shiju".into());
    Ok(())
}

#[cfg(test)]
#[path = "junie_windows_staging_tests.rs"]
mod tests;
