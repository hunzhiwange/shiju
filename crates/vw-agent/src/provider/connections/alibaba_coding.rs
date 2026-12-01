//! Alibaba Coding Plan deployments and their published text-model catalog.

use agent_provider::model_catalog::AuthorizedModels;
use model_types::ApiInfo;
use provider_model_cache::Provider;

pub(in crate::provider) const PROVIDERS: [&str; 2] =
    ["alibaba-coding-plan", "alibaba-coding-plan-cn"];

pub(super) fn base(provider_id: &str) -> Option<&'static str> {
    match provider_id {
        "alibaba-coding-plan" => Some("https://coding-intl.dashscope.aliyuncs.com/v1"),
        "alibaba-coding-plan-cn" => Some("https://coding.dashscope.aliyuncs.com/v1"),
        _ => None,
    }
}

pub(in crate::provider) fn accepts_key(provider_id: &str, key: &str) -> bool {
    let key = key.trim();
    if base(provider_id).is_some() {
        key.strip_prefix("sk-sp-").is_some_and(|suffix| !suffix.is_empty())
            && key.bytes().all(|byte| byte.is_ascii_graphic())
    } else {
        !matches!(provider_id, "alibaba" | "alibaba-cn") || !key.starts_with("sk-sp-")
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
    // Alibaba publishes a plan-wide list, but offers no account model-list API.
    // The dedicated upstream decides account eligibility when generation starts.
    let public = crate::provider::provider::from_models_dev_provider(provider.clone());
    Some(AuthorizedModels {
        model_ids: public
            .models
            .into_values()
            .filter(|model| model.capabilities.output.text && model.limit.output > 0)
            .map(|model| model.api.id)
            .collect(),
        endpoint: Some(endpoint.clone()),
        overrides: Default::default(),
    })
}
