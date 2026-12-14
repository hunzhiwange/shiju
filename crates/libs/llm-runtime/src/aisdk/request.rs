#[cfg(not(target_arch = "wasm32"))]
use serde_json::{Map, Value};
#[cfg(not(target_arch = "wasm32"))]
use sha2::{Digest, Sha256};
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;

#[cfg(not(target_arch = "wasm32"))]
use agent_auth as auth;
#[cfg(not(target_arch = "wasm32"))]
use agent_env as env;
#[cfg(not(target_arch = "wasm32"))]
use model_types as provider;
#[cfg(not(target_arch = "wasm32"))]
use crate::logging::LOGGER;
#[cfg(not(target_arch = "wasm32"))]
use crate::{Error, StreamEvent};
#[cfg(not(target_arch = "wasm32"))]
use tool_types as tools;

#[cfg(not(target_arch = "wasm32"))]
use super::convert::compute_request_info;
#[cfg(not(target_arch = "wasm32"))]
use super::driver::{dispatch_stream_request, validate_catalog_request};

#[cfg(not(target_arch = "wasm32"))]
pub fn redact_bearer_for_log(secret: &str) -> String {
    let chars = secret.chars().collect::<Vec<_>>();
    let len = chars.len();
    if len <= 4 {
        return "*".repeat(len.max(1));
    }
    let prefix = chars.iter().take(2).collect::<String>();
    let suffix = chars.iter().skip(len.saturating_sub(2)).collect::<String>();
    format!("{prefix}***{suffix}")
}

#[cfg(not(target_arch = "wasm32"))]
pub fn bearer_fingerprint(secret: &str) -> String {
    let digest = Sha256::digest(secret.as_bytes());
    hex::encode(digest)[..12].to_string()
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn deployment_bearer(
    provider_info: &model_types::Info,
    auth_info: Option<&auth::Info>,
) -> Option<(String, String)> {
    let usable = |key: &str| {
        !key.trim().is_empty()
            && !(provider_info.id == "xiaomi" && model_types::has_xiaomi_token_plan_prefix(key))
    };
    provider_info
        .key
        .as_ref()
        .map(|s| s.trim().to_string())
        .filter(|key| usable(key))
        .map(|key| (key, "provider.key".to_string()))
        .or_else(|| {
            for k in &provider_info.env {
                if let Some(v) = env::get(k).map(|s| s.trim().to_string()).filter(|key| usable(key))
                {
                    return Some((v, format!("provider.env:{k}")));
                }
            }
            None
        })
        .or_else(|| match auth_info {
            Some(auth::Info::Api(api)) if usable(&api.key) => {
                Some((api.key.trim().to_string(), "auth.api".to_string()))
            }
            _ => None,
        })
}

#[cfg(not(target_arch = "wasm32"))]
#[expect(clippy::too_many_arguments, reason = "Keep the existing request forwarding interface")]
pub async fn do_stream_request_aisdk(
    host: &dyn super::host::Host,
    provider_info: &provider::Info,
    auth_info: Option<&auth::Info>,
    headers: &HashMap<String, String>,
    merged_options: &Value,
    model: &provider::Model,
    chat_messages: &Value,
    tools: &HashMap<String, tools::ToolSpec>,
    temperature: Option<f64>,
    top_p: Option<f64>,
    max_output_tokens: Option<u64>,
    retries: u64,
    abort: Option<&tokio::sync::watch::Receiver<bool>>,
    on_event: &mut (impl FnMut(StreamEvent) + Send),
) -> Result<(), Error> {
    let has_custom_headers = headers.keys().any(|k| !k.eq_ignore_ascii_case("user-agent"));
    if has_custom_headers {
        return Err(Error::Api(message_types::AssistantError::Unknown {
            message: "aisdk 不支持自定义 headers".to_string(),
        }));
    }

    let bearer_and_source = if model.connection().is_some() {
        host.relay_token().map(|token| (token.to_owned(), "connection.relay".to_string()))
    } else {
        deployment_bearer(provider_info, auth_info)
    };

    let Some((bearer, bearer_source)) = bearer_and_source else {
        return Err(Error::Api(
            message_types::AssistantError::ProviderAuthError {
                provider_id: provider_info.id.clone(),
                message: if model.connection().is_some() {
                    "Model connection relay is unavailable".into()
                } else {
                    "API key 为空".into()
                },
            },
        ));
    };

    if model.provider_id != provider_info.id {
        return Err(Error::Api(message_types::AssistantError::Unknown {
            message: "model and credential provider bindings differ".into(),
        }));
    }

    validate_catalog_request(
        model,
        chat_messages.as_array().map(Vec::as_slice).unwrap_or_default(),
        tools,
        merged_options,
    )
    .map_err(Error::Api)?;

    let request_info =
        compute_request_info(model, chat_messages, merged_options, !tools.is_empty())?;
    let provider_id = provider_info.id.clone();

    LOGGER.clone_logger().tag("providerID", &provider_id).tag("modelID", &model.api.id).debug(
        "aisdk.request",
        Some({
            let mut m = Map::new();
            m.insert("adapter".to_string(), Value::String(model.api.adapter.clone()));
            m.insert("apiURL".to_string(), Value::String(model.api.url.clone()));
            m.insert("authSource".to_string(), Value::String(bearer_source.clone()));
            if model.connection().is_none() {
                m.insert("authKeyPreview".to_string(), Value::String(redact_bearer_for_log(&bearer)));
                m.insert("authKeyLen".to_string(), Value::from(bearer.chars().count() as u64));
                m.insert("authKeyFingerprint".to_string(), Value::String(bearer_fingerprint(&bearer)));
            }
            if !request_info.base_url.is_empty() {
                m.insert("baseURL".to_string(), Value::String(request_info.base_url.clone()));
            }
            if let Some(p) = request_info.path_override.as_ref() {
                m.insert("path".to_string(), Value::String(p.to_string()));
            }
            m.insert(
                "messageCount".to_string(),
                Value::from(chat_messages.as_array().map_or(0, |v| v.len()) as u64),
            );
            m.insert("toolCount".to_string(), Value::from(tools.len() as u64));
            if let Some(v) = temperature {
                m.insert("temperature".to_string(), Value::from(v));
            }
            if let Some(v) = top_p {
                m.insert("topP".to_string(), Value::from(v));
            }
            if let Some(v) = max_output_tokens {
                m.insert("maxOutputTokens".to_string(), Value::from(v));
            }
            if let Some(options) = merged_options.as_object() {
                let mut keys = options.keys().cloned().collect::<Vec<_>>();
                keys.sort();
                m.insert(
                    "optionKeys".to_string(),
                    Value::Array(keys.into_iter().map(Value::String).collect()),
                );
            }
            m.insert("requestURL".to_string(), Value::String(request_info.request_url.clone()));
            m
        }),
    );

    dispatch_stream_request(
        host,
        &provider_id,
        model,
        &bearer,
        request_info,
        tools,
        temperature,
        top_p,
        max_output_tokens,
        merged_options,
        retries,
        abort,
        on_event,
    )
    .await
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "request_credentials_tests.rs"]
mod request_credentials_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "request_options_tests.rs"]
mod request_options_tests;
