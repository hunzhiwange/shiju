//! Region-bound Kimi Code subscription keys and account model discovery.

use super::{
    ApiError, HostFuture, Method, ProviderConnectRequest, ProviderConnectResult,
    ProviderConnectionKind, Registry, invalid_input, on_storage_thread, unsupported,
};
use agent_provider::model_catalog::{AuthorizedModels, ConnectionModel};
use gateway_provider::ApiKeyTarget;
use model_reasoning::ReasoningOption;
use model_types::ApiInfo;
use provider_model_cache::ModelsSnapshot;
use reqwest::{Url, header};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

pub(in crate::provider) const METHOD_ID: &str = "kimi-code-key";
const REGIONS: &[(&str, &str)] = &[
    ("kimi-code-plan-cn", "https://api.kimi.com/coding/v1"),
    ("kimi-code-plan-global", "https://api.kimi.ai/coding/v1"),
];

pub(super) const METHOD: Method = Method {
    id: METHOD_ID,
    label: "Kimi Code API key",
    kind: ProviderConnectionKind::ApiKey,
    trusted_login_hosts: &[],
    fields: &[("key", "API key", true)],
    capabilities: &[],
    available: |_| REGIONS.iter().map(|(id, _)| (*id).to_owned()).collect(),
    connect,
    flow: None,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyInput {
    key: String,
}

fn connect(
    registry: Registry,
    request: ProviderConnectRequest,
    select: bool,
) -> HostFuture<Result<ProviderConnectResult, ApiError>> {
    Box::pin(async move {
        let input: KeyInput = serde_json::from_value(request.input).map_err(|_| invalid_input())?;
        let key = input.key.trim();
        if !provider_model_discovery::is_real_bearer(key)
            || !key.bytes().all(|byte| byte.is_ascii_graphic())
        {
            return Err(ApiError::bad_request("invalid API key"));
        }
        let snapshot = provider_model_cache::snapshot().await;
        let api = endpoint(&snapshot, &request.provider_id).ok_or_else(unsupported)?;
        let target = ApiKeyTarget { url: api.url, adapter: api.adapter };
        on_storage_thread(move || {
            let connection = registry.store.save_api_key_for_target(
                &registry.owner(),
                &request.provider_id,
                METHOD_ID,
                input.key.trim(),
                Some(target),
                select,
            )?;
            Ok(ProviderConnectResult::Connected { connection })
        })
        .await
    })
}

pub(crate) fn is_region(id: &str) -> bool {
    catalog_base(id).is_some()
}

pub(in crate::provider) fn catalog_base(id: &str) -> Option<&'static str> {
    REGIONS.iter().find_map(|(provider, base)| (*provider == id).then_some(*base))
}

pub(in crate::provider) fn endpoint(snapshot: &ModelsSnapshot, id: &str) -> Option<ApiInfo> {
    let base = catalog_base(id)?;
    let provider = snapshot.providers.get(id)?;
    let adapter = match (provider.adapter.as_deref(), provider.npm.as_deref()) {
        (Some("anthropic"), _) | (None, Some("@ai-sdk/anthropic")) => "anthropic",
        (Some("openai-responses"), _) | (None, Some("@ai-sdk/openai")) => "openai-responses",
        (Some("openai-compatible" | "openai"), _) | (None, Some("@ai-sdk/openai-compatible")) => {
            "openai-compatible"
        }
        _ => return None,
    };
    let supplied = provider.api.as_deref()?.trim_end_matches('/');
    if supplied != base && !(adapter == "anthropic" && base.strip_suffix("/v1") == Some(supplied)) {
        return None;
    }
    // The Anthropic client convention adds /v1 to the published /coding base.
    Some(ApiInfo { id: String::new(), url: base.into(), adapter: adapter.into(), protocols: None })
}

#[derive(Deserialize)]
struct AccountCatalog {
    data: Vec<AccountModel>,
}

#[derive(Deserialize)]
struct AccountModel {
    id: String,
    limit: Option<AccountLimit>,
    protocol: Option<String>,
    reasoning: Option<AccountReasoning>,
    supports_tool_use: Option<bool>,
    modalities: Option<AccountModalities>,
}

#[derive(Deserialize)]
struct AccountLimit {
    context: u64,
}

#[derive(Deserialize)]
struct AccountModalities {
    input: Vec<String>,
}

#[derive(Deserialize)]
struct AccountReasoning {
    #[serde(rename = "type")]
    mode: String,
    effort: Option<AccountEffort>,
}

#[derive(Deserialize)]
struct AccountEffort {
    valid: Vec<String>,
}

#[cfg(any(test, feature = "model-connection-test-support"))]
tokio::task_local! {
    pub(super) static FIXTURE_ORIGIN: Url;
}

pub(in crate::provider) async fn discover(
    snapshot: &ModelsSnapshot,
    provider: &str,
    endpoint: &ApiInfo,
    key: &str,
) -> Option<AuthorizedModels> {
    let provider = snapshot.providers.get(provider)?;
    let url = Url::parse(&format!("{}/models", endpoint.url)).ok()?;
    #[cfg(any(test, feature = "model-connection-test-support"))]
    let url = FIXTURE_ORIGIN.try_with(Clone::clone).ok().map_or(url.clone(), |mut fixture| {
        fixture.set_path(url.path());
        fixture
    });
    let mut headers = header::HeaderMap::new();
    let mut authorization = header::HeaderValue::from_str(&format!("Bearer {key}")).ok()?;
    authorization.set_sensitive(true);
    headers.insert(header::AUTHORIZATION, authorization);
    headers.insert(header::ACCEPT, header::HeaderValue::from_static("application/json"));
    headers.insert(header::USER_AGENT, crate::installation::user_agent().parse().ok()?);
    let account: AccountCatalog =
        provider_model_discovery::discover_catalog_document(&url, &headers).await.ok()?;

    let mut overrides = BTreeMap::new();
    let mut duplicates = BTreeSet::new();
    for model in account.data {
        let Some(public) = provider.models.get(&model.id) else { continue };
        let Some(limit) = model.limit.filter(|limit| limit.context > 0) else {
            continue;
        };
        let context = if public.limit.context > 0 {
            public.limit.context.min(limit.context)
        } else {
            limit.context
        };
        let mut api = endpoint.clone();
        api.adapter = match model.protocol.as_deref() {
            Some("anthropic") => "anthropic",
            Some("response") => "openai-responses",
            Some("kimi") => "openai-compatible",
            None => endpoint.adapter.as_str(),
            Some(_) => continue,
        }
        .into();
        let reasoning = model.reasoning.as_ref().map(|reasoning| reasoning.mode.as_str());
        let reasoning_options = match reasoning {
            Some("only" | "both") => {
                let mut values = model
                    .reasoning
                    .as_ref()
                    .and_then(|reasoning| reasoning.effort.as_ref())
                    .map(|effort| effort.valid.as_slice())
                    .or_else(|| {
                        public.reasoning_options.as_deref()?.iter().find_map(
                            |option| match option {
                                ReasoningOption::Effort { values } => Some(values.as_slice()),
                                _ => None,
                            },
                        )
                    })
                    .unwrap_or_default()
                    .iter()
                    .filter(|value| matches!(value.as_str(), "low" | "high" | "max"))
                    .cloned()
                    .collect::<Vec<_>>();
                if reasoning == Some("both") {
                    values.insert(0, "none".into());
                }
                Some(vec![ReasoningOption::Effort { values }])
            }
            Some("none") => Some(Vec::new()),
            _ => None,
        };
        let info =
            ConnectionModel {
                endpoint: Some(api),
                tools: public.tool_call == Some(true) && model.supports_tool_use != Some(false),
                vision: public.modalities.as_ref().is_some_and(|modalities| {
                    modalities.input.iter().any(|input| input == "image")
                }) && model
                    .modalities
                    .is_none_or(|modalities| modalities.input.iter().any(|input| input == "image")),
                reasoning: reasoning
                    .map_or(public.reasoning == Some(true), |mode| matches!(mode, "only" | "both")),
                reasoning_options: reasoning_options.or_else(|| public.reasoning_options.clone()),
                context_limit: Some(context),
                input_limit: Some(public.limit.input.unwrap_or(context).min(context)),
                output_limit: (public.limit.output > 0).then_some(public.limit.output.min(context)),
            };
        if overrides.insert(model.id.clone(), info).is_some() {
            duplicates.insert(model.id);
        }
    }
    overrides.retain(|id, _| !duplicates.contains(id));
    Some(AuthorizedModels {
        model_ids: overrides.keys().cloned().collect(),
        endpoint: None,
        overrides,
    })
}
