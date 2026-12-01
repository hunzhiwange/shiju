//! Alibaba Token Plan deployments and account-scoped model discovery.

use std::collections::BTreeSet;

use model_types::ApiInfo;
use provider_model_cache::Provider;

pub(in crate::provider) const PROVIDERS: [&str; 2] =
    ["alibaba-token-plan", "alibaba-token-plan-cn"];

pub(in crate::provider) fn base(provider_id: &str) -> Option<&'static str> {
    match provider_id {
        "alibaba-token-plan" => {
            Some("https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1")
        }
        "alibaba-token-plan-cn" => {
            Some("https://token-plan.cn-beijing.maas.aliyuncs.com/compatible-mode/v1")
        }
        _ => None,
    }
}

pub(super) fn accepts_key(provider_id: &str, key: &str) -> bool {
    let key = key.trim();
    base(provider_id).is_none()
        || (key.strip_prefix("sk-sp-").is_some_and(|suffix| !suffix.is_empty())
            && key.bytes().all(|byte| byte.is_ascii_graphic()))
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

pub(in crate::provider) async fn discover(
    provider: &Provider,
    endpoint: &ApiInfo,
    key: &str,
) -> Option<BTreeSet<String>> {
    if target(&provider.id, provider).as_ref() != Some(endpoint) || !accepts_key(&provider.id, key)
    {
        return None;
    }
    let mut models = super::manual_key::discover(endpoint, key).await?;
    models.retain(|id| {
        provider.models.get(id).is_some_and(|model| {
            model.limit.output > 0
                && model.modalities.as_ref().is_some_and(|m| m.supports_pair("text", "text"))
        })
    });
    Some(models)
}
