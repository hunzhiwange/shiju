//! Environment keys belong to the local gateway and the bundled deployment that declares them.

use std::{collections::HashMap, sync::LazyLock};

use gateway_provider::SelectedConnection;
use model_types::ApiInfo;
use sha2::{Digest, Sha256};
use uuid::Uuid;
use vw_api_transport::TenantScope;

use super::{
    ApiError, ConnectionOwner, HostFuture, ProviderConnectRequest, ProviderConnectResult, Registry,
    invalid_input, on_storage_thread,
};

pub(in crate::provider) const METHOD_ID: &str = "environment-key";

struct Deployment {
    variables: Vec<String>,
    endpoint: ApiInfo,
}

static DEPLOYMENTS: LazyLock<HashMap<String, Deployment>> = LazyLock::new(|| {
    provider_model_cache::bundled_models("environment_key")
        .into_iter()
        .filter_map(|(id, raw)| {
            if matches!(
                id.as_str(),
                super::vertex_express_key::PROVIDER | super::vertex_express_key::ANTHROPIC_PROVIDER
            ) {
                return None;
            }
            if id == super::azure_key::PROVIDER {
                return None;
            }
            if let Some(variable) = super::stepfun_plan::environment_variable(&id) {
                let endpoint = super::stepfun_plan::target(&id)?;
                return Some((id, Deployment { variables: vec![variable.into()], endpoint }));
            }
            if let Some(region) = model_transport::xiaomi_token::region(&id) {
                let endpoint = super::xiaomi_token::target(&id, &raw)?;
                let variables = vec![region.environment_key.into()];
                return Some((id, Deployment { variables, endpoint }));
            }
            if let Some(variable) = super::minimax_token::environment_variable(&id) {
                let endpoint = super::minimax_token::target(&id, &raw)?;
                return Some((id, Deployment { variables: vec![variable.into()], endpoint }));
            }
            if id == super::tencent_coding::PROVIDER {
                let endpoint = super::tencent_coding::target(&raw)?;
                let variables = vec![super::tencent_coding::ENVIRONMENT_KEY.into()];
                return Some((id, Deployment { variables, endpoint }));
            }
            let variables =
                raw.env.iter().filter(|name| is_api_key(name)).cloned().collect::<Vec<_>>();
            if id == super::scnet_token::PROVIDER {
                let endpoint = super::scnet_token::target(&raw)?;
                return Some((id, Deployment { variables, endpoint }));
            }
            if variables.is_empty() {
                return None;
            }
            if id == super::kuae_coding::PROVIDER {
                let endpoint = super::kuae_coding::target(&raw)?;
                return Some((id, Deployment { variables, endpoint }));
            }
            if super::alibaba_token::base(&id).is_some() {
                let endpoint = super::alibaba_token::target(&id, &raw)?;
                return Some((id, Deployment { variables, endpoint }));
            }
            if id == super::volcengine_coding::PROVIDER {
                let endpoint = super::volcengine_coding::target(&raw)?;
                return Some((id, Deployment { variables, endpoint }));
            }
            if super::alibaba_coding::base(&id).is_some() {
                let endpoint = super::alibaba_coding::target(&id, &raw)?;
                return Some((id, Deployment { variables, endpoint }));
            }
            if super::tencent_token::base(&id).is_some() {
                let endpoint = super::tencent_token::target(&id, &raw)?;
                return Some((id, Deployment { variables, endpoint }));
            }
            let base = raw.api.clone()?;
            let url = reqwest::Url::parse(&base).ok()?;
            if url.scheme() != "https"
                || url.host_str().is_none()
                || url.port().is_some()
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
                || base.contains('$')
            {
                return None;
            }
            if id == super::opencode_go::PROVIDER {
                let endpoint = super::opencode_go::default_target(&raw)?;
                return Some((id, Deployment { variables, endpoint }));
            }
            let provider = crate::provider::provider::from_models_dev_provider(raw);
            let mut adapters = provider.models.values().map(|model| &model.api.adapter);
            let adapter = adapters.next()?;
            if !matches!(adapter.as_str(), "openai-compatible" | "openai-responses")
                || adapters.any(|other| other != adapter)
            {
                return None;
            }
            let endpoint = ApiInfo {
                id: String::new(),
                url: base.trim_end_matches('/').to_owned(),
                adapter: adapter.clone(),
                protocols: None,
            };
            Some((id, Deployment { variables, endpoint }))
        })
        .chain([(
            super::vertex_express_key::PROVIDER.into(),
            Deployment {
                variables: vec![super::vertex_express_key::ENVIRONMENT_KEY.into()],
                endpoint: super::vertex_express_key::endpoint(),
            },
        )])
        .collect()
});

fn is_api_key(name: &str) -> bool {
    name.ends_with("_API_KEY")
        || name.ends_with("_API_TOKEN")
        || matches!(name, "DIGITALOCEAN_ACCESS_TOKEN" | "FRIENDLI_TOKEN" | "HF_TOKEN")
}

fn allowed(owner: &ConnectionOwner<'_>) -> bool {
    owner.host == super::LOCAL_HOST_ID && *owner.tenant == TenantScope::default()
}

pub(super) fn key(owner: &ConnectionOwner<'_>, provider: &str) -> Result<String, ApiError> {
    if !allowed(owner) {
        return Err(ApiError::not_found("gateway environment connection unavailable"));
    }
    if provider == super::bedrock_key::PROVIDER {
        return agent_env::get(super::bedrock_key::ENVIRONMENT_KEY)
            .map(|value| value.trim().to_owned())
            .filter(|value| super::bedrock_key::valid_key(value))
            .ok_or_else(|| ApiError::not_found("gateway environment connection unavailable"));
    }
    if provider == super::azure_key::PROVIDER {
        return agent_env::get(super::azure_key::ENVIRONMENT_KEY)
            .map(|value| value.trim().to_owned())
            .filter(|value| {
                provider_model_discovery::is_real_bearer(value)
                    && value.len() <= 8192
                    && axum::http::HeaderValue::from_str(value).is_ok()
            })
            .ok_or_else(|| ApiError::not_found("gateway environment connection unavailable"));
    }
    DEPLOYMENTS
        .get(provider)
        .into_iter()
        .flat_map(|deployment| &deployment.variables)
        .filter_map(|name| agent_env::get(name))
        .map(|value| value.trim().to_owned())
        .find(|value| {
            provider_model_discovery::is_real_bearer(value)
                && model_transport::xiaomi_token::accepts_key(provider, value)
                && super::scnet_token::accepts_key(provider, value)
                && super::tencent_coding::accepts_key(provider, value)
                && super::alibaba_token::accepts_key(provider, value)
                && super::alibaba_coding::accepts_key(provider, value)
                && (super::minimax_token::base(provider).is_none()
                    || super::minimax_token::is_subscription_key(value))
                && super::tencent_token::accepts_key(provider, value)
                && value.len() <= 8192
                && axum::http::HeaderValue::from_str(value).is_ok()
        })
        .ok_or_else(|| ApiError::not_found("gateway environment connection unavailable"))
}

pub(super) fn available(registry: &Registry) -> Vec<String> {
    let owner = registry.owner();
    let mut providers: Vec<_> = DEPLOYMENTS
        .keys()
        .map(String::as_str)
        .chain([super::bedrock_key::PROVIDER])
        .filter(|provider| authorize(&owner, provider).is_ok())
        .map(str::to_owned)
        .collect();
    if key(&owner, super::azure_key::PROVIDER).is_ok() {
        providers.push(super::azure_key::PROVIDER.into());
    }
    providers.sort_unstable();
    providers
}

pub(super) fn connect(
    registry: Registry,
    request: ProviderConnectRequest,
    select: bool,
) -> HostFuture<Result<ProviderConnectResult, ApiError>> {
    Box::pin(async move {
        if request.provider_id == super::vertex_express_key::PROVIDER {
            let scope = &registry.context;
            let config = super::manual_key::read_config(&scope.tenant, &scope.directory).await?;
            super::vertex_express_key::target(config.providers.get(&request.provider_id))?;
        }
        if request.provider_id == super::azure_key::PROVIDER {
            let scope = &registry.context;
            let config = super::manual_key::read_config(&scope.tenant, &scope.directory).await?;
            super::azure_key::target(&config)?;
        }
        on_storage_thread(move || {
            if !request.input.is_null()
                && !request.input.as_object().is_some_and(|map| map.is_empty())
            {
                return Err(invalid_input());
            }
            let owner = registry.owner();
            authorize(&owner, &request.provider_id)?;
            let connection =
                registry.store.save_environment(&owner, &request.provider_id, METHOD_ID, select)?;
            Ok(ProviderConnectResult::Connected { connection })
        })
        .await
    })
}

pub(super) fn authorize(owner: &ConnectionOwner<'_>, provider: &str) -> Result<(), ApiError> {
    key(owner, provider)?;
    if provider == super::bedrock_key::PROVIDER {
        super::bedrock_key::target(None)?;
    }
    Ok(())
}

/// The store revision covers the selection. A process-private salt also binds
/// execution to the current key without storing the key or publishing its digest.
pub(super) fn revision(selection: &str, key: &str, endpoint: Option<&str>) -> String {
    static SALT: LazyLock<Uuid> = LazyLock::new(Uuid::new_v4);
    let mut hash = Sha256::new();
    hash.update(SALT.as_bytes());
    hash.update(selection.as_bytes());
    hash.update([0]);
    hash.update(key.as_bytes());
    if let Some(endpoint) = endpoint {
        hash.update([0]);
        hash.update(endpoint.as_bytes());
    }
    hex::encode(hash.finalize())
}

pub(in crate::provider) fn catalog(
    owner: &ConnectionOwner<'_>,
    selection: &SelectedConnection,
) -> Result<(String, ApiInfo, String), ApiError> {
    let provider = &selection.summary.provider_id;
    let key = key(owner, provider)?;
    let endpoint = if provider == super::bedrock_key::PROVIDER {
        super::bedrock_key::target(None)?
    } else {
        DEPLOYMENTS
            .get(provider)
            .ok_or_else(|| ApiError::not_found("gateway environment connection unavailable"))?
            .endpoint
            .clone()
    };
    let region_base = (provider == super::bedrock_key::PROVIDER).then_some(endpoint.url.as_str());
    Ok((revision(&selection.revision, &key, region_base), endpoint, key))
}

pub(super) fn relay_key(
    owner: &ConnectionOwner<'_>,
    selection: &SelectedConnection,
    expected_revision: &str,
) -> Result<String, ApiError> {
    let (current_revision, _, key) = catalog(owner, selection)?;
    if current_revision != expected_revision {
        return Err(ApiError::conflict("model connection changed or was removed"));
    }
    Ok(key)
}
