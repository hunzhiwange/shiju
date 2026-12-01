//! Bind the SCNet Token Plan connection to the models.dev Chat deployment.

use agent_provider::model_catalog::AuthorizedModels;
use model_transport::credential::{SCNET_TOKEN_BASE, is_scnet_token_key};
use model_types::ApiInfo;
use provider_model_cache::Provider;
use vw_api_transport::TenantScope;

pub(in crate::provider) const PROVIDER: &str = "scnet-token-plan";

pub(in crate::provider) fn available(provider: &str, tenant: &TenantScope) -> bool {
    provider != PROVIDER || *tenant == TenantScope::default()
}

pub(super) fn target(provider: &Provider) -> Option<ApiInfo> {
    if provider.id != PROVIDER
        || provider.api.as_deref()?.trim_end_matches('/') != SCNET_TOKEN_BASE
        || provider.npm.as_deref()? != "@ai-sdk/openai-compatible"
        || provider.env != ["SCNET_API_KEY"]
    {
        return None;
    }
    Some(ApiInfo {
        id: String::new(),
        url: SCNET_TOKEN_BASE.into(),
        adapter: "openai-compatible".into(),
        protocols: None,
    })
}

pub(in crate::provider) fn accepts_key(provider: &str, key: &str) -> bool {
    provider != PROVIDER || is_scnet_token_key(key.trim())
}

pub(in crate::provider) async fn discover(
    provider: &Provider,
    endpoint: &ApiInfo,
    key: &str,
) -> Option<AuthorizedModels> {
    if target(provider).as_ref() != Some(endpoint) || !accepts_key(PROVIDER, key) {
        return None;
    }
    // SCNet shares its model listing with pay-as-you-go. Keep the model IDs
    // that also appear in the current Token Plan catalog.
    let mut model_ids = super::manual_key::discover(endpoint, key).await?;
    model_ids.retain(|id| provider.models.contains_key(id));
    Some(AuthorizedModels::with_endpoint(model_ids, endpoint.clone()))
}
