//! Catalog grants for the selected Xiaomi MiMo Token Plan region.
use agent_provider::model_catalog::AuthorizedModels;
use axum::http::{HeaderMap, HeaderValue};
use model_transport::xiaomi_token::{accepts_key, region};
use model_types::ApiInfo;
use provider_model_cache::Provider;

pub(in crate::provider) fn target(provider_id: &str, provider: &Provider) -> Option<ApiInfo> {
    let base = region(provider_id)?.base;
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

pub(in crate::provider) async fn discover(
    provider: &Provider,
    endpoint: &ApiInfo,
    key: &str,
) -> Option<AuthorizedModels> {
    if target(&provider.id, provider).as_ref() != Some(endpoint) || !accepts_key(&provider.id, key)
    {
        return None;
    }
    let url = reqwest::Url::parse(&format!("{}/models", endpoint.url)).ok()?;
    #[cfg(any(test, feature = "model-connection-test-support"))]
    let url = {
        let mut url = url;
        model_transport::xiaomi_token::use_loopback(&mut url);
        url
    };
    let mut value = HeaderValue::from_str(key).ok()?;
    value.set_sensitive(true);
    let mut headers = HeaderMap::new();
    headers.insert("api-key", value);
    let published =
        provider_model_discovery::discover_catalog_models(&[url], &headers).await.ok()?;
    let catalog = crate::provider::provider::from_models_dev_provider(provider.clone());
    let model_ids = published
        .into_iter()
        .filter_map(|model| {
            let metadata = catalog.models.get(&model.id)?;
            (metadata.api.url.trim_end_matches('/') == endpoint.url
                && metadata.api.adapter == endpoint.adapter
                && metadata.capabilities.input.text
                && metadata.capabilities.output.text)
                .then_some(model.id)
        })
        .collect();
    Some(AuthorizedModels::with_endpoint(model_ids, endpoint.clone()))
}
