//! Gateway-owned Bearer connections for the regional Bedrock Mantle API.

use super::ApiError;
use agent_provider::model_catalog::{AuthorizedModels, ConnectionModel};
use model_protocol::generation::GenerationTransport;
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use serde_json::Value;

pub(in crate::provider) const PROVIDER: &str = "amazon-bedrock";
pub(super) const ENVIRONMENT_KEY: &str = "AWS_BEARER_TOKEN_BEDROCK";
const ADAPTER: &str = "openai-compatible";

// Regions documented for both Mantle endpoints and Bedrock API keys.
const REGIONS: &[&str] = &[
    "ap-northeast-1",
    "ap-south-1",
    "ap-southeast-2",
    "eu-central-1",
    "eu-north-1",
    "eu-south-1",
    "eu-west-1",
    "eu-west-2",
    "sa-east-1",
    "us-east-1",
    "us-east-2",
    "us-gov-east-1",
    "us-gov-west-1",
    "us-west-2",
];

pub(super) fn target(config: Option<&Value>) -> Result<ApiInfo, ApiError> {
    let invalid_region = || ApiError::bad_request("unsupported AWS Bedrock Mantle region");
    let region = match config.and_then(|entry| entry.pointer("/options/region")) {
        Some(region) => region.as_str().ok_or_else(invalid_region)?.to_owned(),
        None => agent_env::get("AWS_REGION")
            .or_else(|| agent_env::get("AWS_DEFAULT_REGION"))
            .unwrap_or_else(|| "us-east-1".to_owned()),
    };
    if !REGIONS.contains(&region.as_str()) {
        return Err(invalid_region());
    }
    let url = format!("https://bedrock-mantle.{region}.api.aws/v1");
    if let Some(entry) = config {
        for (field, expected) in [("api", url.as_str()), ("adapter", ADAPTER)] {
            if entry
                .get(field)
                .is_some_and(|value| !value.is_null() && value.as_str() != Some(expected))
            {
                return Err(ApiError::bad_request("invalid AWS Bedrock Bearer target"));
            }
        }
    }
    Ok(ApiInfo { id: String::new(), url, adapter: ADAPTER.into(), protocols: None })
}

pub(super) fn trusted_base(base: &str, adapter: &str) -> bool {
    adapter == ADAPTER
        && base
            .strip_prefix("https://bedrock-mantle.")
            .and_then(|suffix| suffix.strip_suffix(".api.aws/v1"))
            .is_some_and(|region| REGIONS.contains(&region))
}

pub(super) fn valid_key(key: &str) -> bool {
    let key = key.trim();
    provider_model_discovery::is_real_bearer(key)
        && key.len() <= 8192
        && key.bytes().all(|byte| byte.is_ascii_graphic())
}

pub(in crate::provider) async fn discover(
    endpoint: &ApiInfo,
    key: &str,
) -> Option<AuthorizedModels> {
    if !trusted_base(&endpoint.url, &endpoint.adapter) || !valid_key(key) {
        return None;
    }
    let url = reqwest::Url::parse(&format!("{}/models", endpoint.url)).ok()?;
    #[cfg(any(test, feature = "model-connection-test-support"))]
    let url = {
        let mut url = url;
        model_transport::provider_transport::use_loopback_bedrock_key(&mut url);
        url
    };
    let headers = ModelProtocol::Chat.headers(key, false)?;
    let models = provider_model_discovery::discover_catalog_models(&[url], &headers).await.ok()?;
    let overrides: std::collections::BTreeMap<_, _> = models
        .into_iter()
        // The Mantle catalog also lists models requiring other APIs and base paths.
        .filter(|model| matches!(model.id.as_str(), "openai.gpt-oss-120b" | "openai.gpt-oss-20b"))
        .map(|model| {
            let metadata = ConnectionModel {
                endpoint: Some(endpoint.clone()),
                tools: true,
                vision: false,
                reasoning: true,
                reasoning_options: None,
                context_limit: Some(128_000),
                input_limit: None,
                output_limit: Some(16_000),
            };
            (model.id, metadata)
        })
        .collect();
    Some(AuthorizedModels {
        model_ids: overrides.keys().cloned().collect(),
        overrides,
        endpoint: None,
    })
}
