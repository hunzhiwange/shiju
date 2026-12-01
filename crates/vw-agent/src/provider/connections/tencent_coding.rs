//! Tencent Cloud's mainland China Coding Plan deployment.

use agent_provider::model_catalog::AuthorizedModels;
use model_transport::tencent_coding;
use model_types::ApiInfo;
use provider_model_cache::Provider;

pub(in crate::provider) const PROVIDER: &str = "tencent-coding-plan";
pub(super) const ENVIRONMENT_KEY: &str = "TENCENT_CODING_PLAN_API_KEY";

pub(super) fn target(provider: &Provider) -> Option<ApiInfo> {
    if provider.id != PROVIDER
        || provider.api.as_deref()?.trim_end_matches('/') != tencent_coding::BASE
        || provider.npm.as_deref()? != "@ai-sdk/openai-compatible"
    {
        return None;
    }
    Some(ApiInfo {
        id: String::new(),
        url: tencent_coding::BASE.into(),
        adapter: "openai-compatible".into(),
        protocols: None,
    })
}

pub(in crate::provider) fn accepts_key(provider: &str, key: &str) -> bool {
    let key = key.trim();
    match provider {
        PROVIDER => tencent_coding::valid_key(key),
        "tencent-token-plan" | "tencent-tokenhub" => !key.starts_with("sk-sp-"),
        _ => true,
    }
}

pub(in crate::provider) fn catalog(
    provider: &Provider,
    endpoint: &ApiInfo,
) -> Option<AuthorizedModels> {
    if target(provider).as_ref() != Some(endpoint) {
        return None;
    }
    // Use the published Coding Plan model snapshot. Tencent checks account
    // entitlement and quota on the generation endpoint.
    let public = crate::provider::provider::from_models_dev_provider(provider.clone());
    let model_ids = public
        .models
        .into_values()
        .filter(|model| model.limit.output > 0)
        .map(|model| model.api.id)
        .collect();
    Some(AuthorizedModels::with_endpoint(model_ids, endpoint.clone()))
}
