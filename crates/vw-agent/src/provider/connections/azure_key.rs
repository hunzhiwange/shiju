//! Resource-bound gateway API keys for Azure OpenAI and Microsoft Foundry.

use std::collections::{BTreeSet, HashMap};

use model_protocols::{
    ModelProtocol, ProtocolEndpoint, ProtocolEvidence, ProtocolEvidenceKind, ProtocolModelScope,
};
use model_transport::credential::azure_key::{AzureKeyTarget, valid_deployment, valid_resource};
use model_types::ApiInfo;
use provider_model_cache::{ModelsSnapshot, Provider};
use reqwest::{
    Url,
    header::{HeaderMap, HeaderValue},
};
use serde::Deserialize;
use serde_json::Value;

use super::{ApiError, ConnectionOwner, environment_key};
use crate::config::Config;
use crate::provider::model_catalog::{AuthorizedModels, ConnectionModel};

pub(in crate::provider) const PROVIDER: &str = "azure";
pub(super) const ENVIRONMENT_KEY: &str = "AZURE_OPENAI_API_KEY";
const ADAPTER: &str = "openai-compatible";

pub(super) fn api_target(config: &Config) -> Result<ApiInfo, ApiError> {
    let target = target(config)?;
    Ok(ApiInfo {
        id: String::new(),
        url: target.as_str().into(),
        adapter: ADAPTER.into(),
        protocols: None,
    })
}

pub(in crate::provider) fn target(config: &Config) -> Result<AzureKeyTarget, ApiError> {
    let entry = config.providers.get(PROVIDER);
    let invalid = || ApiError::bad_request("invalid Azure resource or API version");
    let options = entry.and_then(|entry| entry.get("options"));
    if options
        .and_then(|options| options.get("deployment_id"))
        .is_some_and(|id| !id.as_str().is_some_and(valid_deployment))
    {
        return Err(ApiError::bad_request("invalid Azure deployment ID"));
    }
    let configured_version = options.and_then(|options| options.get("api_version"));
    let environment_version = agent_env::get("AZURE_OPENAI_API_VERSION");
    let version = match configured_version {
        Some(version) => version.as_str().ok_or_else(invalid)?,
        None => environment_version.as_deref().unwrap_or("v1"),
    };
    let resource = options
        .and_then(|options| options.get("resource_name"))
        .map(|name| name.as_str().filter(|name| valid_resource(name)).ok_or_else(invalid))
        .transpose()?;
    let origin = match entry.and_then(|entry| entry.get("api")).filter(|value| !value.is_null()) {
        Some(value) => Url::parse(value.as_str().ok_or_else(invalid)?).map_err(|_| invalid())?,
        None => {
            let name = resource
                .map(str::to_owned)
                .or_else(|| agent_env::get("AZURE_RESOURCE_NAME"))
                .or_else(|| agent_env::get("AZURE_COGNITIVE_SERVICES_RESOURCE_NAME"))
                .filter(|name| valid_resource(name))
                .ok_or_else(invalid)?;
            Url::parse(&format!("https://{name}.openai.azure.com")).map_err(|_| invalid())?
        }
    };
    if let Some(resource) = resource
        && !origin
            .host_str()
            .and_then(|host| host.split_once('.'))
            .is_some_and(|(name, _)| name.eq_ignore_ascii_case(resource))
    {
        return Err(invalid());
    }
    AzureKeyTarget::new(origin, version).ok_or_else(invalid)
}

pub(in crate::provider) fn environment(
    owner: &ConnectionOwner<'_>,
    revision: &str,
    target: &AzureKeyTarget,
) -> Result<(String, String), ApiError> {
    let key = environment_key::key(owner, PROVIDER)?;
    let revision = environment_key::revision(revision, &key, Some(target.as_str()));
    Ok((revision, key))
}

#[derive(Deserialize)]
struct Inventory {
    data: Vec<Value>,
    #[serde(rename = "nextLink", alias = "next_link")]
    next_link: Option<String>,
}

#[derive(Deserialize)]
struct Deployment {
    id: String,
    model: String,
    status: String,
}

async fn deployments(target: &AzureKeyTarget, key: &str) -> Option<Vec<Deployment>> {
    let mut header = HeaderValue::from_str(key).ok()?;
    header.set_sensitive(true);
    let mut headers = HeaderMap::new();
    headers.insert("api-key", header);
    let mut next = target.inventory();
    let mut visited = BTreeSet::new();
    let mut deployed = Vec::new();
    while visited.len() < 32 && visited.insert(next.clone()) {
        let url = &next;
        #[cfg(any(test, feature = "model-connection-test-support"))]
        let fixture = {
            let mut url = url.clone();
            model_transport::credential::azure_key::use_loopback(&mut url);
            url
        };
        #[cfg(any(test, feature = "model-connection-test-support"))]
        let url = &fixture;
        let page: Inventory =
            provider_model_discovery::discover_catalog_document(url, &headers).await.ok()?;
        deployed.extend(page.data.into_iter().filter_map(|item| {
            let deployment = serde_json::from_value::<Deployment>(item).ok()?;
            (deployment.status == "succeeded" && valid_deployment(&deployment.id))
                .then_some(deployment)
        }));
        let Some(link) = page.next_link else {
            return Some(deployed);
        };
        next = next.join(&link).ok()?;
        if next.origin() != target.origin().origin()
            || next.path() != "/openai/deployments"
            || !next.username().is_empty()
            || next.password().is_some()
            || next.fragment().is_some()
        {
            return None;
        }
    }
    None
}

pub(in crate::provider) async fn discover(
    target: &AzureKeyTarget,
    key: &str,
    config: &Config,
    catalog: &ModelsSnapshot,
) -> Option<(AuthorizedModels, Provider)> {
    let public = catalog.providers.get(PROVIDER)?;
    let mut grants = AuthorizedModels::default();
    let mut metadata = public.clone();
    metadata.models.clear();
    let models = public
        .models
        .values()
        .map(|model| (model.id.to_ascii_lowercase(), model))
        .collect::<HashMap<_, _>>();
    let provider_config = config.providers.get(PROVIDER);
    let configured = provider_config.and_then(|entry| entry["models"].as_object());
    let explicit = provider_config
        .and_then(|entry| entry.pointer("/options/deployment_id"))
        .and_then(Value::as_str);
    let configured_adapter = provider_config.and_then(|entry| entry["adapter"].as_str());

    for deployment in deployments(target, key).await? {
        if explicit.is_some_and(|id| !id.eq_ignore_ascii_case(&deployment.id)) {
            continue;
        }
        let model_id = deployment.id.to_ascii_lowercase();
        let catalog_id = deployment.model.to_ascii_lowercase();
        let configured_model = configured.and_then(|models| {
            models
                .iter()
                .find(|(id, entry)| {
                    entry
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or(id)
                        .eq_ignore_ascii_case(&deployment.id)
                })
                .map(|(_, entry)| entry)
        });

        let mut raw = match models.get(&catalog_id).or_else(|| models.get(&model_id)) {
            Some(model) => (*model).clone(),
            None if configured_model.is_some() || explicit.is_some() => {
                serde_json::from_value(serde_json::json!({"id":model_id, "name":deployment.id,
                    "modalities":{"input":["text"],"output":["text"]}}))
                .ok()?
            }
            None => continue,
        };
        let model = agent_provider::provider::from_models_dev_model(public, &raw);
        if raw.modalities.is_some()
            && !(model.capabilities.input.text && model.capabilities.output.text)
        {
            continue;
        }
        let adapter = configured_model
            .and_then(|entry| entry.get("adapter"))
            .and_then(Value::as_str)
            .or(configured_adapter)
            .unwrap_or(&model.api.adapter);
        let Some((protocol, adapter)) = protocol(adapter) else {
            continue;
        };
        let Some(url) = target.operation(protocol, &deployment.id) else {
            continue;
        };
        let first = grants.model_ids.insert(model_id.clone());
        if !first {
            // Routing must never depend on the order of conflicting inventory rows.
            return None;
        }
        let url = url.to_string();
        let endpoint = ApiInfo {
            id: deployment.id.clone(),
            url: url.clone(),
            adapter: adapter.into(),
            protocols: Some(vec![ProtocolEndpoint {
                protocol,
                url,
                deployment: target.as_str().into(),
                authentication: AzureKeyTarget::authentication(protocol),
                models: ProtocolModelScope::Models { ids: vec![deployment.id.clone()] },
                evidence: vec![ProtocolEvidence {
                    kind: ProtocolEvidenceKind::Official,
                    source: "Microsoft Foundry REST reference".into(),
                    reference: "https://learn.microsoft.com/en-us/azure/foundry/openai/latest"
                        .into(),
                    checked_at: "2026-12-02".into(),
                }],
            }]),
        };
        if raw.id != model_id {
            raw.name = format!("{} ({})", raw.name, deployment.id);
        }
        raw.id = model_id.clone();
        metadata.models.insert(model_id.clone(), raw);
        grants.overrides.insert(
            model_id,
            ConnectionModel {
                endpoint: Some(endpoint),
                tools: model.capabilities.toolcall,
                vision: model.capabilities.input.image,
                reasoning: model.capabilities.reasoning,
                reasoning_options: model.capabilities.reasoning_options,
                context_limit: Some(model.limit.context),
                input_limit: model.limit.input,
                output_limit: Some(model.limit.output),
            },
        );
    }
    Some((grants, metadata))
}

fn protocol(adapter: &str) -> Option<(ModelProtocol, &'static str)> {
    match adapter {
        "openai" | "openai-compatible" | "@opencode/ai/providers/azure/chat" => {
            Some((ModelProtocol::Chat, "openai-compatible"))
        }
        "openai-responses" | "@ai-sdk/azure" | "@opencode/ai/providers/azure/responses" => {
            Some((ModelProtocol::Responses, "openai-responses"))
        }
        "anthropic" | "@opencode/ai/providers/azure/messages" => {
            Some((ModelProtocol::Messages, "anthropic"))
        }
        _ => None,
    }
}
