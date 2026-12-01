//! Region-specific catalog and credentials for MiniMax Token Plan.
use std::collections::BTreeMap;

use agent_provider::model_catalog::{AuthorizedModels, ConnectionModel};
use model_types::ApiInfo;
use provider_model_cache::Provider;

pub(in crate::provider) const PROVIDERS: [&str; 2] =
    ["minimax-coding-plan", "minimax-cn-coding-plan"];

pub(in crate::provider) fn base(provider: &str) -> Option<&'static str> {
    match provider {
        "minimax-coding-plan" => Some("https://api.minimax.io/anthropic/v1"),
        "minimax-cn-coding-plan" => Some("https://api.minimax.cn/anthropic/v1"),
        _ => None,
    }
}

pub(super) fn environment_variable(provider: &str) -> Option<&'static str> {
    // Both upstream catalog entries declare MINIMAX_API_KEY. Require an explicit
    // deployment region before a gateway environment key can be sent upstream.
    match provider {
        "minimax-coding-plan" => Some("MINIMAX_TOKEN_PLAN_API_KEY"),
        "minimax-cn-coding-plan" => Some("MINIMAX_TOKEN_PLAN_CN_API_KEY"),
        _ => None,
    }
}

pub(super) fn is_subscription_key(key: &str) -> bool {
    let key = key.trim();
    key.strip_prefix("sk-cp-").is_some_and(|suffix| !suffix.is_empty())
        && key.bytes().all(|byte| byte.is_ascii_graphic())
}

pub(super) fn target(provider_id: &str, provider: &Provider) -> Option<ApiInfo> {
    let base = base(provider_id)?;
    if provider.id != provider_id
        || provider.api.as_deref()?.trim_end_matches('/') != base
        || provider.npm.as_deref()? != "@ai-sdk/anthropic"
    {
        return None;
    }
    Some(ApiInfo {
        id: String::new(),
        url: base.into(),
        adapter: "anthropic".into(),
        protocols: None,
    })
}

pub(in crate::provider) async fn discover(
    provider: &Provider,
    endpoint: &ApiInfo,
    key: &str,
) -> Option<AuthorizedModels> {
    if target(&provider.id, provider).as_ref() != Some(endpoint) || !is_subscription_key(key) {
        return None;
    }
    let published = super::manual_key::discover(endpoint, key).await?;
    let catalog = crate::provider::provider::from_models_dev_provider(provider.clone());
    let overrides: BTreeMap<_, _> = catalog
        .models
        .into_values()
        .filter(|model| model.limit.output > 0 && published.contains(&model.api.id))
        .map(|model| {
            (
                model.api.id,
                ConnectionModel {
                    endpoint: Some(endpoint.clone()),
                    tools: model.capabilities.toolcall,
                    vision: model.capabilities.input.image,
                    reasoning: model.capabilities.reasoning,
                    reasoning_options: None,
                    context_limit: Some(model.limit.context),
                    input_limit: model.limit.input,
                    output_limit: Some(model.limit.output),
                },
            )
        })
        .collect();
    Some(AuthorizedModels {
        model_ids: overrides.keys().cloned().collect(),
        endpoint: None,
        overrides,
    })
}
