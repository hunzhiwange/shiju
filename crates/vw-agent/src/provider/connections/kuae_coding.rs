//! KUAE Cloud Coding Plan deployment and public model catalog.

use agent_provider::model_catalog::AuthorizedModels;
use model_transport::credential::KUAE_CODING_BASE;
use model_types::ApiInfo;
use provider_model_cache::Provider;

pub(in crate::provider) const PROVIDER: &str = "kuae-cloud-coding-plan";

pub(super) fn target(provider: &Provider) -> Option<ApiInfo> {
    if provider.id != PROVIDER
        || provider.api.as_deref()?.trim_end_matches('/') != KUAE_CODING_BASE
        || provider.npm.as_deref()? != "@ai-sdk/openai-compatible"
        || provider.env != ["KUAE_API_KEY"]
    {
        return None;
    }
    Some(ApiInfo {
        id: String::new(),
        url: KUAE_CODING_BASE.into(),
        adapter: "openai-compatible".into(),
        protocols: None,
    })
}

pub(in crate::provider) fn catalog(
    provider: &Provider,
    endpoint: &ApiInfo,
) -> Option<AuthorizedModels> {
    if target(provider).as_ref() != Some(endpoint) {
        return None;
    }
    // The tool configuration publishes model IDs. The generation endpoint checks account access.
    let public = crate::provider::provider::from_models_dev_provider(provider.clone());
    let model_ids = public
        .models
        .into_values()
        .filter(|model| model.capabilities.input.text && model.capabilities.output.text)
        .filter(|model| model.limit.output > 0)
        .map(|model| model.api.id)
        .collect();
    Some(AuthorizedModels::with_endpoint(model_ids, endpoint.clone()))
}
