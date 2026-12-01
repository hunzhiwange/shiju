//! Vertex Express uses the global Google publisher endpoint and a dedicated API key.

use agent_provider::model_catalog::AuthorizedModels;
use model_types::ApiInfo;

use super::ApiError;

pub(in crate::provider) const PROVIDER: &str = "google-vertex";
pub(super) const ANTHROPIC_PROVIDER: &str = "google-vertex-anthropic";
pub(super) const ENVIRONMENT_KEY: &str = "GOOGLE_VERTEX_API_KEY";
const BASE: &str = model_protocol::endpoint_urls::VERTEX_EXPRESS_GEMINI_BASE;

// Text-generation model IDs published in Google's Express Mode availability table.
// Image-only models and Live are outside the gateway's Gemini conversation transport.
const MODELS: &[&str] = &[
    "gemini-2.5-flash",
    "gemini-2.5-flash-lite",
    "gemini-2.5-pro",
    "gemini-3-flash-preview",
    "gemini-3.1-pro-preview",
];

pub(super) fn endpoint() -> ApiInfo {
    ApiInfo { id: String::new(), url: BASE.into(), adapter: "google".into(), protocols: None }
}

pub(in crate::provider) fn target(config: Option<&serde_json::Value>) -> Result<ApiInfo, ApiError> {
    if config.is_some_and(|config| {
        config.get("api").filter(|value| !value.is_null()).is_some_and(|value| {
            value.as_str().is_none_or(|url| url.trim().trim_end_matches('/') != BASE)
        }) || config
            .get("adapter")
            .filter(|value| !value.is_null())
            .is_some_and(|value| value.as_str().is_none_or(|adapter| adapter.trim() != "google"))
    }) {
        return Err(ApiError::bad_request("invalid Vertex Express API target"));
    }
    Ok(endpoint())
}

pub(in crate::provider) fn catalog(endpoint: ApiInfo) -> AuthorizedModels {
    AuthorizedModels::with_endpoint(MODELS.iter().map(|id| (*id).to_owned()).collect(), endpoint)
}
