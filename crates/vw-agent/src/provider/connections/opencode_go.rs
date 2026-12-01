//! OpenCode Go catalog and endpoint selection on the gateway.
use std::collections::BTreeMap;

use agent_provider::model_catalog::{AuthorizedModels, ConnectionModel};
use model_types::ApiInfo;
use provider_model_cache::Provider;

pub(in crate::provider) const PROVIDER: &str = "opencode-go";
const OPENAI_BASE: &str = "https://opencode.ai/inference/go/openai/v1";
const ANTHROPIC_BASE: &str = "https://opencode.ai/inference/go/anthropic/v1";
const GOOGLE_BASE: &str = "https://opencode.ai/inference/go/google/v1beta";
const MODELS_URL: &str = "https://opencode.ai/inference/go/v1/models";

pub(super) fn default_target(provider: &Provider) -> Option<ApiInfo> {
    if provider.id != PROVIDER
        || provider.api.as_deref()?.trim_end_matches('/') != OPENAI_BASE
        || provider.npm.as_deref()? != "@ai-sdk/openai-compatible"
    {
        return None;
    }
    Some(ApiInfo {
        id: String::new(),
        url: OPENAI_BASE.into(),
        adapter: "openai-compatible".into(),
        protocols: None,
    })
}

pub(in crate::provider) async fn discover(provider: &Provider) -> Option<AuthorizedModels> {
    default_target(provider)?;
    let url = reqwest::Url::parse(MODELS_URL).ok()?;
    #[cfg(any(test, feature = "model-connection-test-support"))]
    let url = {
        let mut url = url;
        model_transport::provider_transport::use_loopback_opencode_go(&mut url);
        url
    };
    // The Go endpoint publishes its model list without credentials. Workspace
    // entitlement and allowance are enforced by Go on the inference request.
    let published = provider_model_discovery::discover_catalog_models(&[url], &Default::default())
        .await
        .ok()?;
    let metadata = crate::provider::provider::from_models_dev_provider(provider.clone());
    let overrides: BTreeMap<_, _> = published
        .into_iter()
        .filter_map(|entry| {
            let model = metadata.models.get(&entry.id)?;
            let api = &model.api;
            let official_base = match api.adapter.as_str() {
                "openai-compatible" | "openai-responses" => OPENAI_BASE,
                "anthropic" => ANTHROPIC_BASE,
                "google" => GOOGLE_BASE,
                _ => return None,
            };
            if api.url.trim_end_matches('/') != official_base
                || !model.capabilities.input.text
                || !model.capabilities.output.text
                || model.limit.output == 0
            {
                return None;
            }
            let endpoint = ApiInfo {
                id: api.id.clone(),
                url: official_base.into(),
                adapter: api.adapter.clone(),
                protocols: None,
            };
            Some((
                entry.id,
                ConnectionModel {
                    endpoint: Some(endpoint),
                    tools: model.capabilities.toolcall,
                    vision: model.capabilities.input.image,
                    reasoning: model.capabilities.reasoning,
                    reasoning_options: None,
                    context_limit: Some(model.limit.context),
                    input_limit: model.limit.input,
                    output_limit: Some(model.limit.output),
                },
            ))
        })
        .collect();
    Some(AuthorizedModels {
        model_ids: overrides.keys().cloned().collect(),
        endpoint: None,
        overrides,
    })
}
