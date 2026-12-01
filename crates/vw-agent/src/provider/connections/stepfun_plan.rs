//! Regional Step Plan deployments and their ordinary chat model catalogs.

use agent_provider::model_catalog::AuthorizedModels;
use gateway_provider::ApiKeyTarget;
use model_types::ApiInfo;
use provider_model_cache::Provider;

pub(in crate::provider) const PROVIDERS: [&str; 2] = ["stepfun-step-plan", "stepfun-ai-step-plan"];

fn deployment(provider: &str) -> Option<(&'static str, &'static str)> {
    match provider {
        "stepfun-step-plan" => {
            Some(("https://api.stepfun.com/step_plan/v1", "STEPFUN_STEP_PLAN_CN_API_KEY"))
        }
        "stepfun-ai-step-plan" => {
            Some(("https://api.stepfun.ai/step_plan/v1", "STEPFUN_STEP_PLAN_API_KEY"))
        }
        _ => None,
    }
}

pub(super) fn environment_variable(provider: &str) -> Option<&'static str> {
    // models.dev advertises the same variable for standard API and both plan regions.
    deployment(provider).map(|(_, variable)| variable)
}

pub(super) fn target(provider: &str) -> Option<ApiInfo> {
    let (base, _) = deployment(provider)?;
    Some(ApiInfo {
        id: String::new(),
        url: base.into(),
        adapter: "openai-compatible".into(),
        protocols: None,
    })
}

pub(super) fn matches_target(endpoint: &ApiInfo, target: Option<&ApiKeyTarget>) -> bool {
    target.is_some_and(|target| target.url == endpoint.url && target.adapter == endpoint.adapter)
}

pub(in crate::provider) fn catalog(provider: &Provider, endpoint: ApiInfo) -> AuthorizedModels {
    // Step Plan advertises model IDs in its catalog. Inference checks account access.
    let provider = crate::provider::provider::from_models_dev_provider(provider.clone());
    let model_ids = provider
        .models
        .into_values()
        .filter(|model| model.capabilities.input.text && model.capabilities.output.text)
        .filter(|model| model.limit.output > 0)
        .map(|model| model.api.id)
        .collect();
    AuthorizedModels::with_endpoint(model_ids, endpoint)
}
