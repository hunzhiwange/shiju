#[cfg(not(target_arch = "wasm32"))]
use crate::Error;
#[cfg(not(target_arch = "wasm32"))]
use model_types as provider;
#[cfg(not(target_arch = "wasm32"))]
use serde_json::Value;

#[cfg(not(target_arch = "wasm32"))]
use super::util::openai_messages_to_aisdk_messages;

#[cfg(not(target_arch = "wasm32"))]
pub struct AisdkRequestInfo {
    pub base_url: String,
    pub request_url: String,
    pub path_override: Option<String>,
    pub enforce_strict_tool_schema: bool,
    pub messages: Vec<aisdk::core::Message>,
    pub wire_messages: Option<Value>,
}

#[cfg(not(target_arch = "wasm32"))]
fn collect_message_capabilities(
    messages: &[Value],
    result: &mut Vec<provider_protocol_routes::RouteCapability>,
) {
    use provider_protocol_routes::RouteCapability as C;
    fn add(result: &mut Vec<C>, capability: C) {
        if !result.contains(&capability) {
            result.push(capability);
        }
    }
    for message in messages {
        if message.get("tool_calls").is_some()
            || matches!(message["role"].as_str(), Some("tool" | "function"))
            || matches!(message["type"].as_str(), Some("function_call" | "function_call_output"))
        {
            add(result, C::Tools);
        }
        if message
            .get("reasoning_content")
            .is_some_and(|value| !value.is_null() && value.as_str() != Some(""))
            || message["type"] == "reasoning"
        {
            add(result, C::ThinkingReplay);
        }
        for part in message["content"].as_array().into_iter().flatten() {
            match part["type"].as_str() {
                Some("thinking" | "redacted_thinking") => add(result, C::ThinkingReplay),
                Some("tool_use" | "tool_result") => add(result, C::Tools),
                Some("image" | "image_url" | "input_image") => add(result, C::Image),
                Some("input_audio") => add(result, C::Audio),
                Some("document") => add(result, C::Pdf),
                _ => {}
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn required_capabilities_for_request(
    options: &Value,
    chat_messages: &[Value],
    has_tools: bool,
) -> Vec<provider_protocol_routes::RouteCapability> {
    use provider_protocol_routes::RouteCapability as C;
    let mut required = if options.get("messages").is_none() {
        super::routing::required(options, true)
    } else {
        let filtered = options
            .as_object()
            .map(|map| {
                map.iter()
                    .filter(|(key, _)| key.as_str() != "messages")
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect()
            })
            .unwrap_or_default();
        super::routing::required(&Value::Object(filtered), true)
    };
    if has_tools && !required.contains(&C::Tools) {
        required.push(C::Tools);
    }
    collect_message_capabilities(chat_messages, &mut required);
    required
}

#[cfg(not(target_arch = "wasm32"))]
pub fn compute_request_info(
    model: &provider::Model,
    chat_messages: &Value,
    options: &Value,
    has_tools: bool,
) -> Result<AisdkRequestInfo, Error> {
    let message_slice = chat_messages.as_array().map(Vec::as_slice).unwrap_or(&[]);
    let required = required_capabilities_for_request(options, message_slice, has_tools);
    if model.api.protocols.is_some() {
        return catalog_request_info(model, chat_messages, &required);
    }
    let info = legacy_request_info(model, chat_messages)?;
    reqwest::Url::parse(&info.base_url).map_err(|_| tool_request_error("Invalid base URL"))?;
    let mut configured = model.clone();
    configured.api.url = info.request_url.clone();
    configured.api.adapter = if info.request_url.ends_with("/messages") {
        "anthropic"
    } else if info.request_url.ends_with("/responses") {
        "openai-responses"
    } else {
        model.api.adapter.trim()
    }
    .into();
    let source = super::routing::configured_protocol(&configured)
        .map_err(|_| tool_request_error("unsupported configured protocol"))?;
    if source == model_protocols::ModelProtocol::Gemini {
        return Err(tool_request_error("Gemini SDK driver is unavailable"));
    }
    let route = super::routing::select(
        &configured,
        source,
        &required,
        &[],
        super::routing::Execution::Aisdk,
    )
    .map_err(|_| tool_request_error("no authorized executable protocol route"))?;
    if route.endpoint.url != info.request_url {
        return Err(tool_request_error("selected route does not match the SDK operation"));
    }
    Ok(info)
}

#[cfg(not(target_arch = "wasm32"))]
fn legacy_request_info(
    model: &provider::Model,
    chat_messages: &Value,
) -> Result<AisdkRequestInfo, Error> {
    if model.api.adapter.trim() == "anthropic"
        || model.api.url.trim().trim_end_matches('/').ends_with("/messages")
    {
        let base_url =
            model.api.url.trim().trim_end_matches('/').trim_end_matches("/messages").to_string();
        return Ok(AisdkRequestInfo {
            request_url: format!("{base_url}/messages"),
            base_url,
            path_override: Some("messages".into()),
            enforce_strict_tool_schema: false,
            messages: openai_messages_to_aisdk_messages(chat_messages, model)?,
            wire_messages: None,
        });
    }
    let api_url = model.api.url.trim().trim_end_matches('/').to_string();
    let adapter = model.api.adapter.trim();
    let model_id_lower = model.id.to_ascii_lowercase();
    let model_name_lower = model.name.to_ascii_lowercase();
    let is_gpt_like = model_id_lower.contains("gpt") || model_name_lower.contains("gpt");
    let is_openai_compatible_adapter = matches!(
        adapter,
        "openai"
            | "openai-compatible"
            | "openai-responses"
            | "acp"
            | "agent-client-protocol"
            | "agent_client_protocol"
    );
    let enforce_strict_tool_schema = is_openai_compatible_adapter && is_gpt_like;

    let endpoint_probe = |u: &str| {
        u.split('#')
            .next()
            .unwrap_or(u)
            .split('?')
            .next()
            .unwrap_or(u)
            .trim_end_matches('/')
            .to_string()
    };

    let endpoint_kind = |u: &str| {
        let p = endpoint_probe(u);
        if p.ends_with("/chat/completions") {
            Some("chat_completions")
        } else if p.ends_with("/responses") {
            Some("responses")
        } else if p.ends_with("/chat/stream") {
            Some("chat_stream")
        } else {
            None
        }
    };

    let split_endpoint_base = |u: &str| {
        let p = endpoint_probe(u);
        if let Some(v) = p.strip_suffix("/chat/completions") {
            v.to_string()
        } else if let Some(v) = p.strip_suffix("/responses") {
            v.to_string()
        } else if let Some(v) = p.strip_suffix("/chat/stream") {
            v.to_string()
        } else {
            p
        }
    };

    let base_url = if is_openai_compatible_adapter {
        let base = split_endpoint_base(&api_url);
        let last = base.rsplit('/').next().unwrap_or_default();
        let has_version_suffix = last.len() > 1
            && last.starts_with('v')
            && last[1..].chars().all(|c| c.is_ascii_digit());
        if has_version_suffix { base } else { format!("{}/v1", base) }
    } else {
        api_url.clone()
    };

    let path_override = if matches!(endpoint_kind(&api_url), Some("chat_stream")) {
        Some("chat/completions".to_string())
    } else if matches!(endpoint_kind(&api_url), Some("chat_completions")) {
        Some("chat/completions".to_string())
    } else if adapter == "openai-responses" || matches!(endpoint_kind(&api_url), Some("responses"))
    {
        Some("responses".to_string())
    } else if is_openai_compatible_adapter && is_gpt_like {
        Some("chat/completions".to_string())
    } else {
        None
    };

    let request_url = if let Some(p) = path_override.as_ref() {
        format!("{}/{}", base_url.trim_end_matches('/'), p.trim_start_matches('/'))
    } else {
        format!("{}/chat/completions", base_url.trim_end_matches('/'))
    };

    let base_url = if base_url.is_empty() { String::new() } else { base_url };

    let base_url = if is_openai_compatible_adapter {
        base_url
    } else {
        let last = api_url.rsplit('/').next().unwrap_or_default();
        if last.is_empty() { api_url.clone() } else { base_url }
    };

    let messages = openai_messages_to_aisdk_messages(chat_messages, model)?;
    let wire_messages = if request_url.ends_with("/chat/completions")
        && matches!(&model.capabilities.interleaved,
            provider::InterleavedCapability::Field { field } if field == "reasoning_content")
    {
        Some(Value::Array(
            chat_messages
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|message| {
                    let source = message.as_object()?;
                    let mut wire = serde_json::Map::new();
                    for key in [
                        "role",
                        "content",
                        "name",
                        "tool_calls",
                        "tool_call_id",
                        "reasoning_content",
                    ] {
                        if let Some(value) = source.get(key) {
                            wire.insert(key.into(), value.clone());
                        }
                    }
                    if wire.get("role").and_then(Value::as_str) == Some("developer") {
                        wire.insert("role".into(), Value::String("system".into()));
                    }
                    if wire.get("role").and_then(Value::as_str) == Some("user")
                        && let Some(content) = source.get("content").and_then(Value::as_str)
                    {
                        let (text, images) = agent_multimodal::parse_image_markers(content);
                        if !images.is_empty() {
                            let mut parts = Vec::new();
                            if !text.is_empty() {
                                parts.push(serde_json::json!({"type":"text", "text":text}));
                            }
                            parts.extend(images.into_iter().map(|url| {
                                serde_json::json!({"type":"image_url", "image_url":{"url":url}})
                            }));
                            wire.insert("content".into(), Value::Array(parts));
                        }
                    }
                    Some(Value::Object(wire))
                })
                .collect(),
        ))
    } else {
        None
    };

    Ok(AisdkRequestInfo {
        base_url,
        request_url,
        path_override,
        enforce_strict_tool_schema,
        messages,
        wire_messages,
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn catalog_request_info(
    model: &provider::Model,
    chat_messages: &Value,
    required: &[provider_protocol_routes::RouteCapability],
) -> Result<AisdkRequestInfo, Error> {
    use super::routing;
    use model_protocols::ModelProtocol as P;
    use provider_protocol_routes::{ConversionSupport, RouteCapability as C};
    let source = routing::configured_protocol(model).unwrap_or(P::Chat);
    let capabilities = [C::Text, C::Tools, C::Streaming, C::Image];
    let conversions: Vec<_> = [P::Chat, P::Messages, P::Responses]
        .into_iter()
        .map(|target| ConversionSupport { source, target, capabilities: &capabilities })
        .collect();
    let route = routing::select(model, source, required, &conversions, routing::Execution::Aisdk)
        .map_err(|_| tool_request_error("no authorized executable protocol route"))?;
    let expected_auth = routing::default_authentication(route.target);
    if route.endpoint.authentication != expected_auth {
        return Err(tool_request_error(
            "selected endpoint authentication is unsupported by the SDK driver",
        ));
    }
    let suffix = match route.target {
        P::Chat => "/chat/completions",
        P::Messages => "/messages",
        P::Responses => "/responses",
        P::Gemini => return Err(tool_request_error("Gemini SDK driver is unavailable")),
    };
    let base_url = route.endpoint.url.strip_suffix(suffix).ok_or_else(|| {
        tool_request_error("selected endpoint path is unsupported by the SDK driver")
    })?;
    let mut selected = model.clone();
    selected.api.protocols = None;
    selected.api.url = route.endpoint.url.clone();
    selected.api.adapter = match route.target {
        P::Chat => "openai-compatible",
        P::Messages => "anthropic",
        P::Responses => "openai-responses",
        P::Gemini => unreachable!(),
    }
    .into();
    let mut info = legacy_request_info(&selected, chat_messages)?;
    info.base_url = base_url.to_owned();
    info.request_url = route.endpoint.url;
    info.path_override = Some(suffix.trim_start_matches('/').into());
    Ok(info)
}

pub fn native_request_tools(
    tools: &std::collections::HashMap<String, tool_types::ToolSpec>,
    enforce_strict: bool,
) -> Result<Vec<aisdk::core::NativeToolSpec>, Error> {
    responses_request_tools(tools, enforce_strict, true)
}

pub(super) fn responses_request_tools(
    tools: &std::collections::HashMap<String, tool_types::ToolSpec>,
    enforce_strict: bool,
    native_search: bool,
) -> Result<Vec<aisdk::core::NativeToolSpec>, Error> {
    use aisdk::core::{FunctionToolSpec, NamespaceToolSpec, NativeToolSpec, ToolSearchExecution};
    let mut result = Vec::new();
    let mut namespaces = std::collections::BTreeMap::<String, Vec<FunctionToolSpec>>::new();
    let mut identities = std::collections::BTreeSet::new();
    let mut specs = tools.values().collect::<Vec<_>>();
    specs.sort_by(|a, b| a.id.cmp(&b.id));
    for spec in specs {
        if !spec.exposure.is_direct() && !spec.exposure.is_deferred() {
            continue;
        }
        let (name, namespace) = if native_search {
            spec.identity.validate().map_err(tool_request_error)?;
            (&spec.identity.name, spec.identity.namespace.as_ref())
        } else {
            (&spec.id, None)
        };
        if !identities.insert((namespace, name)) {
            return Err(tool_request_error("duplicate tool identity"));
        }
        let parameters = (*super::stream::cached_tool_schema(
            &spec.id,
            &spec.input_schema,
            enforce_strict && spec.strict,
            true,
        )?)
        .clone();
        if native_search && spec.id == "tool_search" && namespace.is_none() {
            result.push(NativeToolSpec::ToolSearch {
                execution: ToolSearchExecution::Client,
                description: spec.description.clone(),
                parameters,
            });
            continue;
        }
        let function = FunctionToolSpec {
            name: name.clone(),
            description: spec.description.clone(),
            parameters,
            strict: Some(enforce_strict && spec.strict),
            defer_loading: None,
        };
        match namespace {
            Some(namespace) => namespaces.entry(namespace.clone()).or_default().push(function),
            None => result.push(NativeToolSpec::Function(function)),
        }
    }
    for (name, tools) in namespaces {
        result.push(NativeToolSpec::Namespace(NamespaceToolSpec {
            description: format!("Tools in the {name} namespace."),
            name,
            tools,
        }));
    }
    Ok(result)
}

fn tool_request_error(message: impl Into<String>) -> Error {
    Error::Api(message_types::AssistantError::Unknown { message: message.into() })
}

pub fn native_tool_id(
    tools: &std::collections::HashMap<String, tool_types::ToolSpec>,
    namespace: Option<&str>,
    name: &str,
) -> Result<String, Error> {
    let mut matches = tools.values().filter(|spec| {
        (spec.exposure.is_direct() || spec.exposure.is_deferred())
            && spec.identity.namespace.as_deref() == namespace
            && spec.identity.name == name
    });
    let spec = matches
        .next()
        .ok_or_else(|| tool_request_error("unknown or unauthorized tool identity"))?;
    if matches.next().is_some() {
        return Err(tool_request_error("duplicate tool identity"));
    }
    Ok(spec.id.clone())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "convert_endpoint_tests.rs"]
mod endpoint_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "convert_native_tool_tests.rs"]
mod native_tool_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "convert_history_tests.rs"]
mod history_tests;
