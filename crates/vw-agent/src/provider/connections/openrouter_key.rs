//! OpenRouter's account-filtered catalog for the selected API key.

use model_protocol::generation::GenerationTransport;
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;

pub(in crate::provider) const PROVIDER: &str = "openrouter";
pub(in crate::provider) const BASE: &str = "https://openrouter.ai/api/v1";

#[derive(Deserialize)]
struct UserModels {
    data: Vec<Value>,
}

pub(in crate::provider) async fn discover(
    endpoint: &ApiInfo,
    key: &str,
) -> Option<BTreeSet<String>> {
    let protocol = ModelProtocol::Chat;
    let mut url = protocol.url(&endpoint.url, "model", false).ok()?;
    let prefix = url.path().strip_suffix("/chat/completions")?;
    url.set_path(&format!("{prefix}/models/user"));
    url.query_pairs_mut().append_pair("output_modalities", "all");

    let mut headers = protocol.headers(key, false)?;
    headers.insert(
        reqwest::header::ACCEPT,
        reqwest::header::HeaderValue::from_static("application/json"),
    );
    model_transport::provider_transport::apply_openrouter_attribution(&mut headers);
    let response: UserModels =
        provider_model_discovery::discover_catalog_document(&url, &headers).await.ok()?;
    Some(
        response
            .data
            .iter()
            .filter_map(|entry| entry.get("id")?.as_str().filter(|id| !id.is_empty()))
            .map(str::to_owned)
            .collect(),
    )
}
