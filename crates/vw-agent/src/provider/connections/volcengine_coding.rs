//! Trusted models.dev deployment for Ark Coding Plan.

use model_transport::credential::VOLCENGINE_CODING_BASE;
use model_types::ApiInfo;
use provider_model_cache::Provider;

pub(in crate::provider) const PROVIDER: &str = "volcengine-coding-plan";

pub(super) fn target(provider: &Provider) -> Option<ApiInfo> {
    if provider.id != PROVIDER
        || provider.api.as_deref()?.trim_end_matches('/') != VOLCENGINE_CODING_BASE
        || provider.npm.as_deref()? != "@ai-sdk/openai-compatible"
        || provider.env != ["ARK_CODING_PLAN_API_KEY"]
    {
        return None;
    }
    Some(ApiInfo {
        id: String::new(),
        url: VOLCENGINE_CODING_BASE.into(),
        adapter: "openai-compatible".into(),
        protocols: None,
    })
}
