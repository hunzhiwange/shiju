//! Workspace-scoped OpenCode Console service account keys.

use std::collections::BTreeMap;

use agent_provider::model_catalog::{AuthorizedModels, ConnectionModel};
use gateway_provider::ApiKeyTarget;
use model_types::ApiInfo;
use reqwest::{Url, header};
use serde::Deserialize;
use serde_json::Value;

use super::{
    ApiError, HostFuture, Method, ProviderConnectRequest, ProviderConnectResult,
    ProviderConnectionKind, Registry, invalid_input, on_storage_thread, unsupported, valid_id,
};

pub(in crate::provider) const METHOD_ID: &str = "opencode-console-key";
const PROVIDER: &str = "opencode";
const CATALOG_URL: &str = "https://opencode.ai/console/api/v1/models";
const OPENAI_BASE: &str = "https://opencode.ai/inference/openai/v1";
const ANTHROPIC_BASE: &str = "https://opencode.ai/inference/anthropic/v1";
const GOOGLE_BASE: &str = "https://opencode.ai/inference/google/v1beta";

pub(super) const METHOD: Method = Method {
    id: METHOD_ID,
    label: "OpenCode Console service account API key",
    kind: ProviderConnectionKind::ApiKey,
    trusted_login_hosts: &[],
    fields: &[("key", "API key", true)],
    capabilities: &[],
    available: |_| vec![PROVIDER.into()],
    connect,
    flow: None,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyInput {
    key: String,
}

pub(in crate::provider) fn matches_target(provider: &str, target: &ApiKeyTarget) -> bool {
    provider == PROVIDER && target.url == OPENAI_BASE && target.adapter == "openai-compatible"
}

fn connect(
    registry: Registry,
    request: ProviderConnectRequest,
    select: bool,
) -> HostFuture<Result<ProviderConnectResult, ApiError>> {
    Box::pin(async move {
        if request.provider_id != PROVIDER {
            return Err(unsupported());
        }
        let input: KeyInput = serde_json::from_value(request.input).map_err(|_| invalid_input())?;
        let key = input.key.trim();
        if !model_transport::credential::is_opencode_console_key(key) {
            return Err(ApiError::bad_request("invalid OpenCode Console API key"));
        }
        let target = ApiKeyTarget { url: OPENAI_BASE.into(), adapter: "openai-compatible".into() };
        on_storage_thread(move || {
            let connection = registry.store.save_api_key_for_target(
                &registry.owner(),
                PROVIDER,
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

#[derive(Deserialize)]
struct CatalogProvider {
    models: BTreeMap<String, Value>,
}

pub(in crate::provider) async fn discover(key: &str) -> Option<AuthorizedModels> {
    if !model_transport::credential::is_opencode_console_key(key) {
        return None;
    }
    let url = Url::parse(CATALOG_URL).ok()?;
    #[cfg(any(test, feature = "model-connection-test-support"))]
    let url = {
        let mut url = url;
        model_transport::provider_transport::use_loopback_opencode_console(&mut url);
        url
    };
    let mut authorization = header::HeaderValue::from_str(&format!("Bearer {key}")).ok()?;
    authorization.set_sensitive(true);
    let mut headers = header::HeaderMap::new();
    headers.insert(header::AUTHORIZATION, authorization);
    headers.insert(header::ACCEPT, header::HeaderValue::from_static("application/json"));
    headers.insert(header::USER_AGENT, crate::installation::user_agent().parse().ok()?);
    // The key selects its workspace. Only use that workspace's pay-as-you-go models.
    let mut catalog: BTreeMap<String, CatalogProvider> =
        provider_model_discovery::discover_catalog_document(&url, &headers).await.ok()?;
    let overrides: BTreeMap<_, _> = catalog
        .remove(PROVIDER)
        .into_iter()
        .flat_map(|provider| provider.models)
        .filter_map(|(id, model)| catalog_entry(&id, &model).map(|entry| (id, entry)))
        .collect();
    Some(AuthorizedModels {
        model_ids: overrides.keys().cloned().collect(),
        endpoint: None,
        overrides,
    })
}

fn catalog_entry(id: &str, model: &Value) -> Option<ConnectionModel> {
    let input = model.pointer("/modalities/input")?.as_array()?;
    let output = model.pointer("/modalities/output")?.as_array()?;
    let free = model.pointer("/cost/text/input/price").and_then(Value::as_f64) == Some(0.0)
        && model.pointer("/cost/text/output/price").and_then(Value::as_f64) == Some(0.0);
    if !valid_id(id)
        || model.get("id")?.as_str()? != id
        || model.get("type")?.as_str()? != "chat"
        || !input.iter().any(|item| item == "text")
        || !output.iter().any(|item| item == "text")
        || id.ends_with("-free")
        || free
    {
        return None;
    }
    let protocols = model.get("api")?.as_object()?;
    if protocols.len() != 1 {
        return None;
    }
    let (protocol, api) = protocols.iter().next()?;
    let (base, adapter) = match protocol.as_str() {
        "chat-completions" => (OPENAI_BASE, "openai-compatible"),
        "responses" => (OPENAI_BASE, "openai-responses"),
        "messages" => (ANTHROPIC_BASE, "anthropic"),
        "generate-content" => (GOOGLE_BASE, "google"),
        _ => return None,
    };
    if api.get("base_url")?.as_str()?.trim_end_matches('/') != base {
        return None;
    }
    let context = model.pointer("/limit/context")?.as_u64().filter(|limit| *limit > 0)?;
    let output = model.pointer("/limit/output")?.as_u64().filter(|limit| *limit > 0)?;
    Some(ConnectionModel {
        endpoint: Some(ApiInfo {
            id: id.into(),
            url: base.into(),
            adapter: adapter.into(),
            protocols: None,
        }),
        tools: model.pointer("/capabilities/tools/supported").and_then(Value::as_bool)
            == Some(true),
        vision: input.iter().filter_map(Value::as_str).any(|item| item.starts_with("image/")),
        reasoning: model.pointer("/capabilities/reasoning/supported").and_then(Value::as_bool)
            == Some(true),
        reasoning_options: None,
        context_limit: Some(context),
        input_limit: model.pointer("/limit/input").and_then(Value::as_u64),
        output_limit: Some(output),
    })
}
