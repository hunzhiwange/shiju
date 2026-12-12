use std::{fmt::Write, path::Path};
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelRouteSelection {
    pub provider: String,
    pub model: String,
    pub reasoning_effort: Option<String>,
    pub task_mode_enabled: bool,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
struct ModelCacheState {
    pub entries: Vec<ModelCacheEntry>,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
struct ModelCacheEntry {
    pub provider: String,
    pub models: Vec<String>,
}


pub const MODEL_CACHE_FILE: &str = "models_cache.json";

pub const MODEL_CACHE_PREVIEW_LIMIT: usize = 10;

pub fn load_cached_model_preview(workspace_dir: &Path, provider_name: &str) -> Vec<String> {
    let cache_path = workspace_dir.join("state").join(MODEL_CACHE_FILE);
    let Ok(raw) = std::fs::read_to_string(cache_path) else {
        return Vec::new();
    };
    let Ok(state) = serde_json::from_str::<ModelCacheState>(&raw) else {
        return Vec::new();
    };

    state
        .entries
        .into_iter()
        .find(|entry| entry.provider == provider_name)
        .map(|entry| entry.models.into_iter().take(MODEL_CACHE_PREVIEW_LIMIT).collect::<Vec<_>>())
        .unwrap_or_default()
}

pub fn build_models_help_response(
    current: &ChannelRouteSelection,
    workspace_dir: &Path,
) -> String {
    let mut response = String::new();
    let _ = writeln!(
        response,
        "Current provider: `{}`\nCurrent model: `{}`",
        current.provider, current.model
    );
    response.push_str("\nSwitch model with `/model <model-id>`.\n");
    response.push_str("Request supervised tool approval with `/approve-request <tool-name>`.\n");
    response.push_str("Request one-time all-tools approval with `/approve-all-once`.\n");
    response.push_str("Confirm approval with `/approve-confirm <request-id>`.\n");
    response.push_str("Deny approval with `/approve-deny <request-id>`.\n");
    response.push_str("List pending requests with `/approve-pending`.\n");
    response.push_str("Approve supervised tools with `/approve <tool-name>`.\n");
    response.push_str("Revoke approval with `/unapprove <tool-name>`.\n");
    response.push_str("List approval state with `/approvals`.\n");
    let cached_models = load_cached_model_preview(workspace_dir, &current.provider);
    if cached_models.is_empty() {
        let _ = writeln!(
            response,
            "\nNo cached model list found for `{}`. Ask the operator to run `shiju models refresh --provider {}`.",
            current.provider, current.provider
        );
    } else {
        let _ = writeln!(response, "\nCached model IDs (top {}):", cached_models.len());
        for model in cached_models {
            let _ = writeln!(response, "- `{model}`");
        }
    }

    response
}

pub fn default_route_selection(defaults: crate::config::ChannelRuntimeDefaults) -> ChannelRouteSelection {

    ChannelRouteSelection {
        provider: defaults.default_provider,
        model: defaults.model,
        reasoning_effort: None,
        task_mode_enabled: false,
    }
}

pub fn classify_message_route(
    query_classification: &config_routing::QueryClassificationConfig,
    model_routes: &[config_routing::ModelRouteConfig],
    message: &str,
) -> Option<ChannelRouteSelection> {
    let decision = model_selection::classifier::classify_with_decision(
        query_classification,
        message,
    )?;

    let route = model_routes.iter().find(|r| r.hint == decision.hint)?;

    tracing::info!(
        target: "query_classification",
        hint = %decision.hint,
        model = %route.model,
        rule_priority = decision.priority,
        message_length = message.len(),
        "Classified message route"
    );

    Some(ChannelRouteSelection {
        provider: route.provider.clone(),
        model: route.model.clone(),
        reasoning_effort: None,
        task_mode_enabled: false,
    })
}

pub fn set_route_selection(
    route_overrides: &std::sync::Mutex<std::collections::HashMap<String, ChannelRouteSelection>>,
    default_route: ChannelRouteSelection,
    sender_key: &str,
    next: ChannelRouteSelection,
) {

    let mut routes = route_overrides.lock().unwrap_or_else(|e| e.into_inner());
    if next == default_route {
        routes.remove(sender_key);
    } else {
        routes.insert(sender_key.to_string(), next);
    }
}

use agent_provider::provider;
#[cfg(not(target_arch = "wasm32"))]
pub async fn available_provider_ids() -> Result<Vec<String>, provider::CatalogError> {
    let providers = provider::list().await?;
    let mut ids = providers.into_keys().collect::<Vec<_>>();
    ids.sort();
    Ok(ids)
}
#[cfg(target_arch = "wasm32")]
pub async fn available_provider_ids() -> Result<Vec<String>, provider::CatalogError> {
    Ok(Vec::new())
}
pub async fn resolve_provider_alias(name: &str) -> Result<Option<String>, provider::CatalogError> {
    let candidate = name.trim();
    if candidate.is_empty() {
        return Ok(None);
    }

    for id in available_provider_ids().await? {
        if id.eq_ignore_ascii_case(candidate) {
            return Ok(Some(id));
        }
    }

    Ok(None)
}

use crate::runtime_state::ChannelRuntimeContext;
pub fn get_route_selection(
    ctx: &ChannelRuntimeContext,
    sender_key: &str,
) -> ChannelRouteSelection {
    ctx.route_overrides
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(sender_key)
        .cloned()
        .unwrap_or_else(|| default_route_selection(crate::config::runtime_defaults_snapshot(ctx)))
}
