//! Regional Tencent Token Plan deployments from the public models.dev catalog.

use agent_provider::model_catalog::AuthorizedModels;
use model_transport::credential::{
    TENCENT_TOKEN_CHINA_BASE, TENCENT_TOKEN_INTL_BASE, valid_tencent_token_key,
};
use model_types::ApiInfo;
use provider_model_cache::Provider;

pub(in crate::provider) const PROVIDERS: [&str; 2] =
    ["tencent-token-plan", "tencent-token-plan-intl"];

pub(in crate::provider) fn base(provider_id: &str) -> Option<&'static str> {
    match provider_id {
        "tencent-token-plan" => Some(TENCENT_TOKEN_CHINA_BASE),
        "tencent-token-plan-intl" => Some(TENCENT_TOKEN_INTL_BASE),
        _ => None,
    }
}

pub(in crate::provider) fn accepts_key(provider_id: &str, key: &str) -> bool {
    let key = key.trim();
    match provider_id {
        "tencent-token-plan" | "tencent-token-plan-intl" => valid_tencent_token_key(key),
        "tencent-tokenhub" => !key.starts_with("sk-tp-"),
        _ => true,
    }
}

pub(super) fn target(provider_id: &str, provider: &Provider) -> Option<ApiInfo> {
    let base = base(provider_id)?;
    if provider.id != provider_id
        || provider.api.as_deref()?.trim_end_matches('/') != base
        || provider.npm.as_deref()? != "@ai-sdk/openai-compatible"
    {
        return None;
    }
    Some(ApiInfo {
        id: String::new(),
        url: base.into(),
        adapter: "openai-compatible".into(),
        protocols: None,
    })
}

pub(in crate::provider) fn catalog(
    provider: &Provider,
    endpoint: &ApiInfo,
) -> Option<AuthorizedModels> {
    if target(&provider.id, provider).as_ref() != Some(endpoint) {
        return None;
    }
    // Tencent publishes the model IDs and checks a subscriber's access during inference.
    let model_ids = provider
        .models
        .values()
        .filter(|model| {
            model.limit.output > 0
                && model.modalities.as_ref().is_some_and(|m| m.supports_pair("text", "text"))
        })
        .map(|model| model.id.clone())
        .collect();
    Some(AuthorizedModels::with_endpoint(model_ids, endpoint.clone()))
}
