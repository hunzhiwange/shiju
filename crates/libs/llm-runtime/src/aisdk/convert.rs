//! AI SDK 请求转换模块
//!
//! 本模块提供将内部模型配置和消息格式转换为 AI SDK 兼容格式的功能。
//! 主要职责包括：
//! - 计算和规范化 API 请求的基础 URL 和请求路径
//! - 检测模型适配器类型并应用相应的端点规则
//! - 将请求转换为 AI SDK 所需的结构
//!
//! # 条件编译
//!
//! 本模块仅在非 WASM 目标平台上可用，因为相关功能依赖标准库的集合类型
//! 和 JSON 处理，这些在 WASM 环境下可能有不同的实现需求。

#[cfg(not(target_arch = "wasm32"))]
use model_types as provider;
#[cfg(not(target_arch = "wasm32"))]
use crate::Error;
#[cfg(not(target_arch = "wasm32"))]
use serde_json::Value;

#[cfg(not(target_arch = "wasm32"))]
use super::util::openai_messages_to_aisdk_messages;

/// AI SDK 请求信息容器
///
/// 包含构建和发送 AI SDK 请求所需的所有元数据和转换后的消息。
/// 该结构体由 [`compute_request_info`] 函数生成，封装了请求的 URL 配置和消息转换结果。
///
/// # 字段说明
///
/// - `base_url`: API 服务器的基础 URL，不包含具体的端点路径
/// - `request_url`: 完整的请求 URL，包含基础 URL 和端点路径
/// - `path_override`: 可选的路径覆盖值，当原始 URL 包含特定端点时使用
/// - `enforce_strict_tool_schema`: 是否强制执行严格的工具 schema 规范化，
///   对于 GPT 类模型使用 OpenAI 适配器时为 true
/// - `messages`: 转换为 AI SDK 消息格式的聊天消息列表
#[cfg(not(target_arch = "wasm32"))]
pub struct AisdkRequestInfo {
    /// API 服务器基础 URL（不含端点路径）
    pub base_url: String,
    /// 完整的请求 URL（基础 URL + 端点路径）
    pub request_url: String,
    /// 可选的端点路径覆盖值
    pub path_override: Option<String>,
    /// 是否强制执行严格的工具 schema 规范化
    pub enforce_strict_tool_schema: bool,
    /// 转换后的 AI SDK 格式消息列表
    pub messages: Vec<aisdk::core::Message>,
    /// SDK 的通用消息不保留交错推理字段；Chat 请求使用已规范化的协议消息。
    pub wire_messages: Option<Value>,
}

/// 计算并构建 AI SDK 请求信息
///
/// 根据模型配置和聊天消息，生成包含完整请求元数据的 `AisdkRequestInfo`。
/// 该函数处理多种适配器类型和端点格式的规范化，确保请求能够正确路由到目标 API。
///
/// # 参数
///
/// - `model`: 模型配置引用，包含 API URL、适配器类型、模型 ID 和名称等信息
/// - `chat_messages`: OpenAI 格式的聊天消息 JSON 值
///
/// # 返回值
///
/// - `Ok(AisdkRequestInfo)`: 成功时返回包含请求元数据的结构体
/// - `Err(Error)`: 消息转换失败时返回错误
///
/// # 处理逻辑
///
/// 1. **适配器检测**: 识别 OpenAI 和 OpenAI 兼容适配器
/// 2. **GPT 模型检测**: 判断是否为 GPT 系列模型以决定是否强制工具 schema
/// 3. **端点解析**: 从 URL 中提取端点类型（chat/completions、responses、chat/stream）
/// 4. **URL 规范化**:
///    - 移除 URL 中的片段和查询参数
///    - 对于 OpenAI 适配器，确保基础 URL 包含 `/v1` 版本后缀
///    - 处理已有端点路径的 URL，正确拆分基础 URL 和路径
/// 5. **消息转换**: 将 OpenAI 消息格式转换为 AI SDK 格式
///
/// # 示例
///
/// ```ignore
/// let model = provider::Model { /* ... */ };
/// let messages = serde_json::json!([{"role": "user", "content": "Hello"}]);
/// let info = compute_request_info(&model, &messages, &serde_json::json!({}), false)?;
/// println!("Request URL: {}", info.request_url);
/// ```
#[cfg(not(target_arch = "wasm32"))]
pub fn compute_request_info(
    model: &provider::Model,
    chat_messages: &Value,
    options: &Value,
    has_tools: bool,
) -> Result<AisdkRequestInfo, Error> {
    let mut requirements = options.as_object().cloned().unwrap_or_default();
    requirements.insert("messages".into(), chat_messages.clone());
    if has_tools {
        requirements.insert("tools".into(), serde_json::json!([{}]));
    }
    let required = super::routing::required(&Value::Object(requirements), true);
    if model.api.protocols.is_some() {
        return catalog_request_info(model, chat_messages, &required);
    }
    let info = legacy_request_info(model, chat_messages)?;
    reqwest::Url::parse(&info.base_url).map_err(|_| tool_request_error("Invalid base URL"))?;
    // Legacy URL normalization is retained, but dispatch is still authorized by
    // the same selector as catalog routes and relay requests.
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
    // 提取并规范化 API URL，移除首尾空白和末尾斜杠
    let api_url = model.api.url.trim().trim_end_matches('/').to_string();
    // 获取适配器类型并规范化为小写
    let adapter = model.api.adapter.trim();
    // 将模型 ID 和名称转换为小写用于模式匹配
    let model_id_lower = model.id.to_ascii_lowercase();
    let model_name_lower = model.name.to_ascii_lowercase();
    // 检测是否为 GPT 系列模型（通过 ID 或名称判断）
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
    // 对于 OpenAI 兼容适配器的 GPT 模型，强制执行严格的工具 schema
    let enforce_strict_tool_schema = is_openai_compatible_adapter && is_gpt_like;

    // 端点探测辅助函数：移除 URL 中的片段（#）和查询参数（?），并清理末尾斜杠
    // 用于从可能包含额外参数的 URL 中提取纯净的端点路径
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

    // 端点类型检测函数：根据 URL 路径后缀识别端点类型
    // 支持：/chat/completions、/responses、/chat/stream 三种端点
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

    // 从 URL 中拆分出基础 URL（移除已知的端点路径后缀）
    // 这样可以从包含完整端点的 URL 中提取出服务器基础地址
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

    // 计算基础 URL：
    // 对于 OpenAI 和兼容适配器，需要规范化 URL 结构
    // - 先移除已有的端点路径
    // - 检查是否已包含版本后缀（如 /v1）
    // - 如果没有版本后缀，添加 /v1
    let base_url = if is_openai_compatible_adapter {
        let base = split_endpoint_base(&api_url);
        // 获取 URL 路径的最后一个段用于版本检测
        let last = base.rsplit('/').next().unwrap_or_default();
        // 检测版本后缀格式：'v' 后跟纯数字（如 v1、v2）
        let has_version_suffix = last.len() > 1
            && last.starts_with('v')
            && last[1..].chars().all(|c| c.is_ascii_digit());
        // 如果已有版本后缀则保持原样，否则添加 /v1
        if has_version_suffix { base } else { format!("{}/v1", base) }
    } else {
        // 非OpenAI适配器直接使用原始URL
        api_url.clone()
    };

    // 确定路径覆盖值：
    // 根据检测到的端点类型或适配器配置，决定是否需要覆盖默认的请求路径
    let path_override = if matches!(endpoint_kind(&api_url), Some("chat_stream")) {
        // chat/stream 端点映射到标准的 chat/completions
        Some("chat/completions".to_string())
    } else if matches!(endpoint_kind(&api_url), Some("chat_completions")) {
        // 已明确指定 chat/completions 端点
        Some("chat/completions".to_string())
    } else if adapter == "openai-responses" || matches!(endpoint_kind(&api_url), Some("responses"))
    {
        // responses 端点（用于某些特定 API）
        Some("responses".to_string())
    } else if is_openai_compatible_adapter && is_gpt_like {
        // GPT 模型使用 OpenAI 兼容适配器时，默认使用 chat/completions
        Some("chat/completions".to_string())
    } else {
        // 其他情况不覆盖路径
        None
    };

    // 构建完整的请求 URL：
    // 如果有路径覆盖则拼接基础 URL 和覆盖路径，否则使用默认的 chat/completions
    let request_url = if let Some(p) = path_override.as_ref() {
        format!("{}/{}", base_url.trim_end_matches('/'), p.trim_start_matches('/'))
    } else {
        format!("{}/chat/completions", base_url.trim_end_matches('/'))
    };

    // 确保基础 URL 非空（防御性编程）
    let base_url = if base_url.is_empty() { String::new() } else { base_url };

    // 对于非 OpenAI 适配器，需要重新评估基础 URL
    // 检查原始 API URL 的最后一个路径段是否为空，以决定是否使用处理后的 base_url
    let base_url = if is_openai_compatible_adapter {
        base_url
    } else {
        let last = api_url.rsplit('/').next().unwrap_or_default();
        if last.is_empty() { api_url.clone() } else { base_url }
    };

    // 将 OpenAI 格式的消息转换为 AI SDK 格式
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
                    // The raw Chat override bypasses the SDK's user image conversion.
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

    // 返回构建完成的请求信息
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
    use model_protocols::ModelProtocol as P;
    use super::routing;
    use provider_protocol_routes::{ConversionSupport, RouteCapability as C};
    // Internal SDK messages use Chat semantics when the adapter has no native
    // driver identity. Only evidenced, executable endpoints may then be chosen.
    let source = routing::configured_protocol(model).unwrap_or(P::Chat);
    let capabilities = [C::Text, C::Tools, C::Streaming, C::Image];
    let conversions: Vec<_> = [P::Chat, P::Messages, P::Responses]
        .into_iter()
        .map(|target| ConversionSupport { source, target, capabilities: &capabilities })
        .collect();
    let route = routing::select(model, source, required, &conversions, routing::Execution::Aisdk)
        .map_err(|_| tool_request_error("no authorized executable protocol route"))?;
    // These SDK clients own their authentication implementation. A different
    // shape requires a dedicated driver, never substitute a bearer for a key.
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

/// Convert only the current authorized, visible snapshot; never the registry.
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
        let mut parameters = spec.input_schema.clone();
        let object = parameters.as_object_mut()
            .ok_or_else(|| tool_request_error(format!("invalid schema for tool {}", spec.id)))?;
        object.entry("type").or_insert_with(|| "object".into());
        if enforce_strict && spec.strict {
            super::util::normalize_strict_object_required(&mut parameters);
        }
        let parameters = serde_json::from_value(parameters)
            .map_err(|_| tool_request_error(format!("invalid schema for tool {}", spec.id)))?;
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
            // Already visible tools must remain callable without another search.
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

/// Resolve protocol identity back to a stable authorization ID in this snapshot.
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
