//! 受限 HTTP 模型发现。

use std::{fmt, time::Duration};
use reqwest::{Client, ClientBuilder, StatusCode, Url, header::{AUTHORIZATION, HeaderMap, HeaderValue}};
use serde::Deserialize;
use serde_json::Value;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(3);
const CATALOG_TIMEOUT: Duration = Duration::from_secs(15);
const DEFAULT_MAX_RESPONSE_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy)]
pub(crate) struct DiscoveryLimits {
    timeout: Duration,
    max_response_bytes: usize,
}

impl DiscoveryLimits {
    #[cfg(test)]
    pub(crate) fn new(timeout: Duration, max_response_bytes: usize) -> Self {
        Self { timeout, max_response_bytes }
    }
}

impl Default for DiscoveryLimits {
    fn default() -> Self {
        Self { timeout: DEFAULT_TIMEOUT, max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES }
    }
}

/// 不含凭据、URL 或响应载荷的模型发现错误。
#[derive(Debug)]
pub struct DiscoveryError {
    category: &'static str,
}

impl DiscoveryError {
    pub(crate) fn new(category: &'static str) -> Self {
        Self { category }
    }

    /// 返回可安全写入日志的稳定错误类别。
    pub fn category(&self) -> &'static str {
        self.category
    }
}

impl fmt::Display for DiscoveryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "remote model discovery failed: {}", self.category)
    }
}

impl std::error::Error for DiscoveryError {}

#[derive(Deserialize)]
struct ModelsResponse {
    data: Option<Vec<ModelEntry>>,
    models: Option<Value>,
}

#[derive(Deserialize)]
pub(crate) struct ModelEntry {
    pub(crate) id: Option<String>,
    owned_by: Option<Value>,
    pub(crate) supported_endpoint_types: Option<Value>,
    #[serde(flatten)]
    pub(crate) metadata: serde_json::Map<String, Value>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DiscoveredModel {
    pub id: String,
    pub owned_by: Option<String>,
}

/// 判断凭据是否可用于远端 Bearer 认证。
pub fn is_real_bearer(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty() && value != auth_types::OAUTH_DUMMY_KEY
}

/// 从 API 基址派生 `/models`，并使用可选的 Bearer 凭据发现 OpenAI 兼容模型 id。
pub async fn discover_openai_compatible_models(
    api_base: &str,
    bearer: Option<&str>,
) -> Result<Vec<String>, DiscoveryError> {
    discover_openai_compatible_models_with_limits(api_base, bearer, DiscoveryLimits::default())
        .await
}

pub(crate) async fn discover_openai_compatible_models_with_limits(
    api_base: &str,
    bearer: Option<&str>,
    limits: DiscoveryLimits,
) -> Result<Vec<String>, DiscoveryError> {
    let entries = discover_openai_compatible_entries(api_base, bearer, limits).await?;
    let mut ids: Vec<_> =
        entries.iter().filter_map(|entry| model_id(entry.id.as_deref())).map(str::to_owned).collect();
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

pub(crate) async fn discover_openai_compatible_entries(
    api_base: &str,
    bearer: Option<&str>,
    limits: DiscoveryLimits,
) -> Result<Vec<ModelEntry>, DiscoveryError> {
    let api_base = api_base.trim();
    if api_base.is_empty() {
        return Ok(Vec::new());
    }
    let mut headers = HeaderMap::new();
    if let Some(bearer) = bearer {
        if !is_real_bearer(bearer) {
            return Ok(Vec::new());
        }
        let mut authorization = HeaderValue::from_str(&format!("Bearer {}", bearer.trim()))
            .map_err(|_| DiscoveryError::new("request"))?;
        authorization.set_sensitive(true);
        headers.insert(AUTHORIZATION, authorization);
    }
    let models_url = Url::parse(&format!("{}/models", api_base.trim_end_matches('/')))
        .map_err(|_| DiscoveryError::new("request"))?;
    let body =
        fetch_at(&[models_url], &headers, limits, Client::builder()).await.map_err(|error| {
            if error.category() == "unauthorized" {
                DiscoveryError::new("http_status")
            } else {
                error
            }
        })?;
    parse_response(&body)?.data.ok_or_else(|| DiscoveryError::new("invalid_response"))
}

/// Read per-model media endpoint grants from the account's OpenAI-compatible catalog.
pub async fn discover_media_endpoint_types(
    api_base: &Url,
    bearer: &str,
) -> Result<std::collections::HashMap<String, Vec<String>>, DiscoveryError> {
    let url = Url::parse(&format!("{}/models", api_base.as_str().trim_end_matches('/')))
        .map_err(|_| DiscoveryError::new("request"))?;
    let mut value = HeaderValue::from_str(&format!("Bearer {bearer}"))
        .map_err(|_| DiscoveryError::new("request"))?;
    value.set_sensitive(true);
    let mut headers = HeaderMap::new();
    headers.insert(AUTHORIZATION, value);
    let body = fetch_at(&[url], &headers, DiscoveryLimits::default(), Client::builder().no_proxy())
        .await?;
    let parsed = parse_response(&body)?;
    let entries = parsed.data.ok_or_else(|| DiscoveryError::new("invalid_response"))?;
    let mut result = std::collections::HashMap::new();
    let mut seen = std::collections::HashSet::new();
    for entry in entries {
        let Some(id) = model_id(entry.id.as_deref()) else { continue };
        if !seen.insert(id.to_owned()) {
            result.remove(id);
        } else if let Some(types) = entry.supported_endpoint_types
            .and_then(|types| serde_json::from_value::<Vec<String>>(types).ok())
        {
            result.insert(id.to_owned(), types);
        }
    }
    Ok(result)
}

/// Request only the supplied, preauthorized candidates with the supplied protocol headers.
/// Catalog requests connect directly to avoid sending credentials through an implicit proxy.
pub async fn discover_catalog_models(
    candidates: &[Url],
    headers: &HeaderMap,
) -> Result<Vec<DiscoveredModel>, DiscoveryError> {
    discover_catalog(candidates, headers, false).await
}

/// Get a typed account catalog through the bounded, redirect-free discovery client.
pub async fn discover_catalog_document<T: serde::de::DeserializeOwned>(
    url: &Url,
    headers: &HeaderMap,
) -> Result<T, DiscoveryError> {
    let limits = DiscoveryLimits { timeout: CATALOG_TIMEOUT, ..DiscoveryLimits::default() };
    let body = fetch_at(std::slice::from_ref(url), headers, limits, Client::builder().no_proxy()).await?;
    serde_json::from_slice(&body).map_err(|_| DiscoveryError::new("invalid_response"))
}

/// Discover Gemini models eligible for content generation on the selected target.
pub async fn discover_gemini_generation_models(
    url: &Url,
    headers: &HeaderMap,
) -> Result<Vec<DiscoveredModel>, DiscoveryError> {
    discover_catalog(std::slice::from_ref(url), headers, true).await
}

async fn discover_catalog(
    candidates: &[Url],
    headers: &HeaderMap,
    gemini_generation: bool,
) -> Result<Vec<DiscoveredModel>, DiscoveryError> {
    let limits = DiscoveryLimits { timeout: CATALOG_TIMEOUT, ..DiscoveryLimits::default() };
    let body = fetch_at(candidates, headers, limits, Client::builder().no_proxy()).await?;
    parse_catalog_models(&body, gemini_generation)
}

async fn fetch_at(
    candidates: &[Url],
    headers: &HeaderMap,
    limits: DiscoveryLimits,
    builder: ClientBuilder,
) -> Result<Vec<u8>, DiscoveryError> {
    let client = builder
        .redirect(reqwest::redirect::Policy::none())
        .referer(false)
        .timeout(limits.timeout)
        .build()
        .map_err(|_| DiscoveryError::new("client"))?;
    for url in candidates {
        let response =
            client.get(url.clone()).headers(headers.clone()).send().await.map_err(request_error)?;
        match response.status() {
            StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED => continue,
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                return Err(DiscoveryError::new("unauthorized"));
            }
            status if status.is_redirection() => return Err(DiscoveryError::new("redirect")),
            status if status.is_success() => {
                return read_body(response, limits.max_response_bytes).await;
            }
            _ => return Err(DiscoveryError::new("http_status")),
        }
    }
    Err(DiscoveryError::new("http_status"))
}

async fn read_body(
    mut response: reqwest::Response,
    max_response_bytes: usize,
) -> Result<Vec<u8>, DiscoveryError> {
    if response.content_length().is_some_and(|length| length > max_response_bytes as u64) {
        return Err(DiscoveryError::new("response_too_large"));
    }

    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(request_error)? {
        if body.len().saturating_add(chunk.len()) > max_response_bytes {
            return Err(DiscoveryError::new("response_too_large"));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn parse_response(body: &[u8]) -> Result<ModelsResponse, DiscoveryError> {
    serde_json::from_slice(body).map_err(|_| DiscoveryError::new("invalid_response"))
}

fn parse_catalog_models(
    body: &[u8],
    gemini_generation: bool,
) -> Result<Vec<DiscoveredModel>, DiscoveryError> {
    let response = parse_response(body)?;
    let mut models: Vec<_> = match (response.data, response.models) {
        (Some(data), _) => data
            .into_iter()
            .filter_map(|entry| {
                Some(DiscoveredModel {
                    id: model_id(entry.id.as_deref())?.to_owned(),
                    owned_by: entry.owned_by.and_then(|owner| match owner {
                        Value::String(owner) => Some(owner),
                        _ => None,
                    }),
                })
            })
            .collect(),
        (None, Some(Value::Array(entries))) => {
            entries.iter().filter_map(|entry| catalog_entry(entry, gemini_generation)).collect()
        }
        _ => return Err(DiscoveryError::new("invalid_response")),
    };
    models.sort_by(|a, b| a.id.cmp(&b.id));
    models.dedup_by(|a, b| a.id == b.id);
    Ok(models)
}

fn catalog_entry(entry: &Value, gemini_generation: bool) -> Option<DiscoveredModel> {
    let field = |name| entry.get(name).and_then(Value::as_str);
    let id = model_id(field("slug"))
        .or_else(|| model_id(field("id")))
        .or_else(|| {
            let id = field("name")?.strip_prefix("models/")?;
            if gemini_generation
                && let Some(methods) = entry.get("supportedGenerationMethods")
                && !methods.as_array().is_some_and(|methods| {
                    methods.iter().any(|method| method.as_str() == Some("generateContent"))
                })
            {
                return None;
            }
            model_id(Some(id))
        })?;
    Some(DiscoveredModel { id: id.to_owned(), owned_by: None })
}

pub(crate) fn model_id(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|id| !id.is_empty())
}

fn request_error(error: reqwest::Error) -> DiscoveryError {
    if error.is_timeout() { DiscoveryError::new("timeout") } else { DiscoveryError::new("request") }
}
