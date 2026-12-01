//! Manual API-key connections on the gateway execution host.

use super::{
    ApiError, HostFuture, ProviderConnectRequest, ProviderConnectResult, Registry, StatusCode,
    invalid_input, on_storage_thread, valid_id,
};
use crate::config::{self, Config};
use gateway_provider::ApiKeyTarget;
use model_protocol::generation::GenerationTransport;
use model_protocols::ModelProtocol;
use model_transport::routing_selection::configured_api_protocol;
use model_types::ApiInfo;
use provider_model_cache::{ModelsSnapshot, Provider};
use reqwest::Url;
use serde::Deserialize;
use std::{collections::BTreeSet, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyInput {
    key: String,
}

pub(super) fn connect(
    registry: Registry,
    request: ProviderConnectRequest,
    select: bool,
) -> HostFuture<Result<ProviderConnectResult, ApiError>> {
    Box::pin(async move {
        if request.provider_id == super::snowflake_pat::PROVIDER {
            return Err(super::unsupported());
        }
        let input: KeyInput = serde_json::from_value(request.input).map_err(|_| invalid_input())?;
        let scope = &registry.context;
        if !super::scnet_token::available(&request.provider_id, &scope.tenant) {
            return Err(super::unsupported());
        }
        let config = read_config(&scope.tenant, &scope.directory).await?;
        let catalog = provider_model_cache::snapshot().await;
        let target = target(&config, &catalog, &request.provider_id);
        // The legacy PUT route also accepts keys before a provider has been configured.
        // Those credentials cannot be used by this relay until there is a valid target.
        let target = match target {
            Ok(target) => Some(ApiKeyTarget { url: target.url, adapter: target.adapter }),
            Err(error) if select
                && error.status != StatusCode::BAD_REQUEST
                && super::minimax_token::base(&request.provider_id).is_none() => None,
            Err(error) => return Err(error),
        };
        if !provider_model_discovery::is_real_bearer(&input.key)
            || (request.provider_id == super::bedrock_key::PROVIDER
                && !super::bedrock_key::valid_key(&input.key))
            || !super::scnet_token::accepts_key(&request.provider_id, &input.key)
            || !super::tencent_coding::accepts_key(&request.provider_id, &input.key)
            || !super::tencent_token::accepts_key(&request.provider_id, &input.key)
            || axum::http::HeaderValue::from_str(input.key.trim()).is_err()
            || !model_transport::xiaomi_token::accepts_key(&request.provider_id, &input.key)
            || !super::alibaba_token::accepts_key(&request.provider_id, &input.key)
            || !super::alibaba_coding::accepts_key(&request.provider_id, &input.key)
        {
            return Err(ApiError::bad_request("invalid API key"));
        }
        if super::minimax_token::base(&request.provider_id).is_some()
            && !super::minimax_token::is_subscription_key(&input.key)
        {
            return Err(ApiError::bad_request("invalid MiniMax subscription key"));
        }
        on_storage_thread(move || {
            let connection = registry.store.save_api_key_for_target(
                &registry.owner(),
                &request.provider_id,
                &request.method_id,
                &input.key,
                target,
                select,
            )?;
            Ok(ProviderConnectResult::Connected { connection })
        })
        .await
    })
}

pub(super) async fn providers(
    tenant: &vw_api_transport::TenantScope,
    directory: &str,
) -> Result<Vec<String>, ApiError> {
    let config = read_config(tenant, directory).await?;
    let catalog = provider_model_cache::snapshot().await;
    let ids: BTreeSet<_> = catalog
        .providers
        .keys()
        .chain(config.providers.keys())
        .map(String::as_str)
        .chain([super::bedrock_key::PROVIDER])
        .collect();
    Ok(ids
        .into_iter()
        .filter(|id| valid_id(id) && target(&config, &catalog, id).is_ok())
        .filter(|id| super::scnet_token::available(id, tenant))
        .map(str::to_owned)
        .collect())
}

pub(super) async fn read_config(
    tenant: &vw_api_transport::TenantScope,
    directory: &str,
) -> Result<Config, ApiError> {
    let result = if directory.is_empty() {
        config::get_global_for_tenant(tenant).await
    } else {
        config::get_project_for_tenant(tenant, Path::new(directory)).await
    };
    result.map_err(|_| ApiError::internal("model provider configuration unavailable"))
}

pub(in crate::provider) fn target(
    config: &Config,
    catalog: &ModelsSnapshot,
    provider_id: &str,
) -> Result<ApiInfo, ApiError> {
    if provider_id == super::snowflake_pat::PROVIDER {
        return Err(super::unsupported());
    }
    if let Some(endpoint) = super::stepfun_plan::target(provider_id) {
        return Ok(endpoint);
    }
    if provider_id == super::vertex_express_key::PROVIDER {
        return super::vertex_express_key::target(config.providers.get(provider_id));
    }
    if provider_id == super::vertex_express_key::ANTHROPIC_PROVIDER {
        return Err(ApiError::bad_request("Vertex Express requires the Google publisher"));
    }
    if provider_id == super::azure_key::PROVIDER {
        return super::azure_key::api_target(config);
    }
    if provider_id == super::bedrock_key::PROVIDER {
        return super::bedrock_key::target(config.providers.get(provider_id));
    }
    let provider = catalog.providers.get(provider_id);
    if provider_id == super::kuae_coding::PROVIDER {
        return provider
            .and_then(super::kuae_coding::target)
            .ok_or_else(|| ApiError::bad_request("invalid KUAE Cloud Coding Plan deployment"));
    }
    if super::tencent_token::base(provider_id).is_some() {
        return provider
            .and_then(|provider| super::tencent_token::target(provider_id, provider))
            .ok_or_else(|| ApiError::bad_request("invalid Tencent Token Plan deployment"));
    }
    if provider_id == super::scnet_token::PROVIDER {
        return provider
            .and_then(super::scnet_token::target)
            .ok_or_else(|| ApiError::bad_request("invalid SCNet Token Plan deployment"));
    }
    if provider_id == super::tencent_coding::PROVIDER {
        return provider
            .and_then(super::tencent_coding::target)
            .ok_or_else(|| ApiError::bad_request("invalid Tencent Coding Plan deployment"));
    }
    if super::alibaba_token::base(provider_id).is_some() {
        return provider
            .and_then(|provider| super::alibaba_token::target(provider_id, provider))
            .ok_or_else(|| ApiError::bad_request("invalid Alibaba Token Plan deployment"));
    }
    if super::alibaba_coding::base(provider_id).is_some() {
        return provider
            .and_then(|provider| super::alibaba_coding::target(provider_id, provider))
            .ok_or_else(|| ApiError::bad_request("invalid Alibaba Coding Plan deployment"));
    }
    if provider_id == super::volcengine_coding::PROVIDER {
        return provider
            .and_then(super::volcengine_coding::target)
            .ok_or_else(|| ApiError::bad_request("invalid Volcengine Coding Plan deployment"));
    }
    if model_transport::xiaomi_token::region(provider_id).is_some() {
        return provider
            .and_then(|provider| super::xiaomi_token::target(provider_id, provider))
            .ok_or_else(|| ApiError::bad_request("invalid Xiaomi Token Plan deployment"));
    }
    if super::minimax_token::base(provider_id).is_some() {
        return provider
            .and_then(|provider| super::minimax_token::target(provider_id, provider))
            .ok_or_else(super::unsupported);
    }
    if provider_id == super::opencode_go::PROVIDER {
        return provider.and_then(super::opencode_go::default_target)
            .ok_or_else(super::unsupported);
    }
    let config = config.providers.get(provider_id).filter(|value| value.is_object());
    if provider.is_none() && config.is_none() {
        return Err(ApiError::not_found("model provider not found"));
    }
    if config.is_some_and(|value| value.get("model_catalog").is_some_and(|value| !value.is_null()))
    {
        return Err(super::unsupported());
    }
    let invalid = || ApiError::bad_request("invalid model provider API target");
    let configured_api = config.and_then(|value| value.get("api")).filter(|value| !value.is_null());
    let configured_adapter =
        config.and_then(|value| value.get("adapter")).filter(|value| !value.is_null());
    let raw_adapter = match configured_adapter {
        Some(value) => {
            Some(value.as_str().filter(|value| !value.trim().is_empty()).ok_or_else(invalid)?)
        }
        None => provider.and_then(metadata_adapter),
    };
    let adapter = match raw_adapter {
        Some(value)
            if matches!(
                value.trim(),
                "openai" | "openai-compatible" | "openai-responses" | "anthropic" | "google"
            ) =>
        {
            value.trim().to_owned()
        }
        None if provider.is_none() && configured_api.is_some() => model_types::default_adapter(),
        _ => return Err(super::unsupported()),
    };
    let inferred_base;
    let raw_base = match configured_api {
        Some(value) => value.as_str().ok_or_else(invalid)?,
        None => {
            let provider = provider.ok_or_else(super::unsupported)?;
            if let Some(base) = provider.api.as_deref() {
                base
            } else {
                // Preserve catalog providers that declare one compatible base on their models.
                let provider = super::super::provider::from_models_dev_provider(provider.clone());
                if provider.models.values().any(|model| model.api.adapter != adapter) {
                    return Err(super::unsupported());
                }
                inferred_base = provider_model_discovery::resolve_api_base(&provider, None)
                    .ok_or_else(super::unsupported)?;
                &inferred_base
            }
        }
    };
    if configured_api.is_none() && raw_base.contains(['$', '{', '}']) {
        return Err(super::unsupported());
    }
    let base = raw_base.trim().trim_end_matches('/');
    vw_agent_apps::providers::validation::endpoint(base).map_err(|_| invalid())?;
    let canonical = Url::parse(base).map_err(|_| invalid())?;
    let endpoint = ApiInfo {
        id: String::new(),
        url: canonical.as_str().trim_end_matches('/').to_owned(),
        adapter,
        protocols: None,
    };
    // Validate the generation operation as well as the account's catalog operation.
    let (protocol, _) = catalog_operation(&endpoint).ok_or_else(invalid)?;
    if provider_id == super::openrouter_key::PROVIDER && protocol != ModelProtocol::Chat {
        return Err(invalid());
    }
    Ok(endpoint)
}

fn metadata_adapter(provider: &Provider) -> Option<&str> {
    provider.adapter.as_deref().filter(|adapter| !adapter.trim().is_empty()).or_else(|| {
        match provider.npm.as_deref()? {
            "@ai-sdk/openai" => Some("openai-responses"),
            "@ai-sdk/openai-compatible" => Some("openai-compatible"),
            "@openrouter/ai-sdk-provider" if provider.id == super::openrouter_key::PROVIDER => {
                Some("openai-compatible")
            }
            "@ai-sdk/anthropic" => Some("anthropic"),
            "@ai-sdk/google" => Some("google"),
            "@ai-sdk/xai" if provider.id == "xai" => Some("openai-compatible"),
            _ => None,
        }
    })
}

fn catalog_operation(endpoint: &ApiInfo) -> Option<(ModelProtocol, Url)> {
    let protocol = configured_api_protocol(endpoint).ok()?;
    let mut url = protocol.url(&endpoint.url, "model", false).ok()?;
    let api_prefix = match protocol {
        ModelProtocol::Chat => url.path().strip_suffix("/chat/completions"),
        ModelProtocol::Responses => url.path().strip_suffix("/responses"),
        ModelProtocol::Messages => url.path().strip_suffix("/messages"),
        ModelProtocol::Gemini => url.path().strip_suffix("/models/model:generateContent"),
    }?;
    let catalog_path = format!("{api_prefix}/models");
    url.set_path(&catalog_path);
    match protocol {
        ModelProtocol::Messages => {
            url.query_pairs_mut().append_pair("limit", "1000");
        }
        ModelProtocol::Gemini => {
            url.query_pairs_mut().append_pair("pageSize", "1000");
        }
        _ => {}
    }
    Some((protocol, url))
}

pub(in crate::provider) async fn discover(
    endpoint: &ApiInfo,
    key: &str,
) -> Option<BTreeSet<String>> {
    let (protocol, models_url) = catalog_operation(endpoint)?;
    #[cfg(any(test, feature = "model-connection-test-support"))]
    let models_url = {
        let mut url = models_url;
        model_transport::provider_transport::use_loopback_volcengine_coding(&mut url);
        model_transport::provider_transport::use_loopback_scnet_token(&mut url);
        model_transport::provider_transport::use_loopback_stepfun(&mut url);
        model_transport::provider_transport::use_loopback_minimax_token(&mut url);
        model_transport::provider_transport::use_loopback_alibaba_token(&mut url);
        url
    };
    let headers = protocol.headers(key, false)?;
    let models = if protocol == ModelProtocol::Gemini {
        provider_model_discovery::discover_gemini_generation_models(&models_url, &headers).await
    } else {
        provider_model_discovery::discover_catalog_models(&[models_url], &headers).await
    }
    .ok()?;
    Some(
        models
            .into_iter()
            .filter_map(|model| {
                // Gemini accepts an unqualified model name containing only these characters.
                (protocol != ModelProtocol::Gemini
                    || model
                        .id
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte)))
                .then_some(model.id)
            })
            .collect(),
    )
}
