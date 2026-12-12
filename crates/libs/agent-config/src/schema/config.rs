use std::path::PathBuf;
pub use config_aggregate::*;

pub fn apply_named_model_provider_profile(config: &mut Config, read_codex_openai_api_key: fn() -> Option<String>, normalize_wire_api: fn(&str) -> Option<&'static str>) {
    let Some(current_provider) = config.default_provider.clone() else {
        return;
    };

    let Some((profile_key, profile)) = config.lookup_model_provider_profile(&current_provider)
    else {
        return;
    };

    let base_url = profile
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string);

    if config.api_url.as_deref().map(str::trim).is_none_or(|value| value.is_empty())
        && let Some(base_url) = base_url.as_ref()
    {
        config.api_url = Some(base_url.clone());
    }

    if profile.requires_openai_auth
        && config.api_key.as_deref().map(str::trim).is_none_or(|value| value.is_empty())
    {
        let codex_key = std::env::var("OPENAI_API_KEY")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .or_else(read_codex_openai_api_key);
        if let Some(codex_key) = codex_key {
            config.api_key = Some(codex_key);
        }
    }

    let normalized_wire_api = profile.wire_api.as_deref().and_then(normalize_wire_api);
    let profile_name = profile.name.as_deref().map(str::trim).filter(|value| !value.is_empty());

    if normalized_wire_api == Some("responses") {
        config.default_provider = Some("openai-codex".to_string());
        return;
    }

    if let Some(profile_name) = profile_name
        && !profile_name.eq_ignore_ascii_case(&profile_key)
    {
        config.default_provider = Some(profile_name.to_string());
        return;
    }

    if let Some(base_url) = base_url {
        config.default_provider = Some(format!("custom:{base_url}"));
    }
}

pub fn apply_workspace_override(config: &mut Config, workspace: &str, resolve_config_dir_for_workspace: fn(&std::path::Path) -> (PathBuf, PathBuf)) {
    if workspace.trim().is_empty() {
        return;
    }

    let (_, workspace_dir) = resolve_config_dir_for_workspace(&PathBuf::from(workspace));
    config.workspace_dir = workspace_dir;
}
