//! 面向上层的模型解析、流式提示与完整响应收集接口。

use agent_provider::provider;
use message_types as message;
use tool_types as tools;
use session_ui_types as models;
use serde_json::{Value, json};
use std::collections::HashMap;

use super::types::{AgentInfo, PromptStreamEvent, StreamEvent, StreamInput};

/// 解析 `provider/model` 或唯一匹配的纯模型 ID；同名模型跨提供商时返回歧义错误。
/// 未指定、空白或 `auto` 交由自动模型选择器处理。
pub async fn resolve_model(model: Option<String>) -> Result<provider::Model, String> {
    if is_auto_model_request(model.as_deref()) {
        return resolve_auto_model("", &Value::Null, false).await;
    }
    // 处理用户提供的模型标识符：去除空白并检查是否非空
    if let Some(s) = model.as_deref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        // 获取所有可用的 provider 列表
        let providers = provider::list().await.map_err(crate::host::get().catalog_error)?;

        // 如果标识符包含 `/`，按 provider/model 格式解析
        if s.contains('/') {
            let parsed = provider::parse_model(&s);

            // 验证解析结果的完整性
            if parsed.provider_id.trim().is_empty() || parsed.model_id.trim().is_empty() {
                return Err(format!("模型格式错误：{}，请使用 provider/model", s));
            }

            // 直接获取指定的模型
            return provider::get_model(&parsed.provider_id, &parsed.model_id)
                .await
                .map_err(crate::host::get().catalog_error);
        }

        // 纯模型 ID 模式：在所有 provider 中搜索
        let mut candidates = Vec::<String>::new();
        for (provider_id, info) in &providers {
            if info.models.contains_key(&s) {
                candidates.push(provider_id.clone());
            }
        }

        // 无匹配结果
        if candidates.is_empty() {
            return Err(format!("未找到模型：{}", s));
        }

        // 存在歧义：多个 provider 都有同名模型
        if candidates.len() > 1 {
            candidates.sort();
            // 构造所有可能的完整标识符列表
            let options = candidates
                .iter()
                .map(|provider_id| format!("{}/{}", provider_id, s))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!(
                "模型ID存在歧义：{}，请使用 provider/model（可选：{}）",
                s, options
            ));
        }

        // 唯一匹配，返回该模型
        return provider::get_model(&candidates[0], &s)
            .await
            .map_err(crate::host::get().catalog_error);
    }

    // 未提供模型标识符，使用系统默认模型
    let parsed = provider::default_model().await?;
    provider::get_model(&parsed.provider_id, &parsed.model_id)
        .await
        .map_err(crate::host::get().catalog_error)
}

pub fn request_options_enable_acp(options: &Value) -> bool {
    options.get("acp_test").and_then(Value::as_bool).unwrap_or(false)
        || options
            .get("acp_agent")
            .and_then(Value::as_str)
            .is_some_and(|value| !value.trim().is_empty())
}

pub fn is_auto_model_request(model: Option<&str>) -> bool {
    model.map(str::trim).is_none_or(|model| model.is_empty() || model.eq_ignore_ascii_case("auto"))
}

pub fn request_bypasses_auto_selector(_model: Option<&str>, options: &Value) -> bool {
    request_options_enable_acp(options)
        && acp_model_source(options)
            .is_ok_and(|source| source == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal)
}

pub fn acp_model_source(
    options: &Value,
) -> Result<vw_api_acp_model::acp_model_source::AcpModelSource, String> {
    options.get("acp_model_source").map_or_else(
        || {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(agent) = options.get("acp_agent").and_then(Value::as_str) {
                let mut defaults = vw_api_acp_model::acp_session::AcpSessionOptions::default();
                (crate::host::get().annotate_model_source)(&mut defaults, agent.trim());
                return Ok(defaults.acp_model_source);
            }
            Ok(vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel)
        },
        |value| {
            serde_json::from_value(value.clone())
                .map_err(|_| "invalid acp_model_source".to_string())
        },
    )
}

pub fn is_acp_model(model: &provider::Model) -> bool {
    model.provider_id == "acp"
        || matches!(
            model.api.adapter.trim(),
            "acp" | "agent-client-protocol" | "agent_client_protocol"
        )
}

/// Resolve the wire protocol that a reviewed ACP launch may use with a bound connection.
pub fn validate_acp_model_connection(
    model: &provider::Model,
    agent: Option<&str>,
) -> Result<Option<model_protocols::ModelProtocol>, &'static str> {
    if model.connection().is_none() {
        return Ok(None);
    }
    acp_connection_protocol(model, reviewed_connection_agent(agent)?).map(Some)
}

fn reviewed_connection_agent(agent: Option<&str>) -> Result<&str, &'static str> {
    use crate::acp::model_source::drivers;
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason as Reason,
    };
    let agent = agent.map(str::trim).ok_or(Reason::UnsupportedCli.message())?;
    if acp_agent_registry::agent_registry::built_in_agent_display_name(agent).is_none()
        || !drivers::capabilities(agent)
            .contains(&AcpModelSourceCapability::Supported { source: AcpModelSource::SessionModel })
    {
        return Err(Reason::UnsupportedCli.message());
    }
    Ok(agent)
}

/// Reuse one host capability result across a catalog scan.
pub fn acp_model_connection_filter(agent: Option<&str>) -> impl Fn(&provider::Model) -> bool {
    let reviewed = std::cell::OnceCell::new();
    move |model| {
        model.connection().is_none()
            || reviewed
                .get_or_init(|| reviewed_connection_agent(agent))
                .is_ok_and(|agent| acp_connection_protocol(model, agent).is_ok())
    }
}

pub(crate) fn acp_connection_protocol(
    model: &provider::Model,
    agent: &str,
) -> Result<model_protocols::ModelProtocol, &'static str> {
    use model_transport::routing_selection::{Execution, select};
    use model_protocols::ModelProtocol::{Chat, Gemini, Messages, Responses};
    use provider_protocol_routes::ConversionSupport;
    use provider_protocol_routes::RouteCapability::{Streaming, Text, Tools};
    use vw_api_acp_model::acp_model_source::AcpModelSourceRejectionReason as Reason;

    if model.status != "active" || is_acp_model(model) {
        return Err(Reason::ModelUnavailable.message());
    }
    if !model.capabilities.toolcall
        || model.capabilities.catalog_execution.as_ref().is_some_and(|catalog| catalog.tool_calls_unsupported)
    {
        return Err(Reason::UnsupportedModelCapability.message());
    }
    let source = crate::acp::model_source::drivers::source_protocol(agent, &model.api)
        .map_err(|_| Reason::UnsupportedProtocol.message())?;
    let required = [Text, Streaming, Tools];
    let responses = [ConversionSupport {
        source,
        target: Responses,
        capabilities: &required,
    }];
    let auggie_subscription = cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && agent == "auggie"
        && source == Chat;
    let gemini_subscription = cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && agent == "gemini"
        && source == Gemini;
    let openclaw_subscription = agent == "openclaw" && source == Chat;
    let codebuddy_subscription = agent == "codebuddy" && source == Chat && model.connection().is_some();
    let managed_messages_subscription = matches!(agent, "amp-acp" | "nova")
        && source == Messages
        && model.connection().is_some();
    let managed_chat_subscription = cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && matches!(agent, "aionrs" | "autohand" | "corust-agent" | "cortex-code" | "deepagents" | "dimcode" | "dirac" | "droid" | "glm-acp-agent" | "goose" | "grok" | "harn" | "hermes" | "iflow" | "junie" | "kilocode" | "mimo-code" | "omp" | "poolside" | "qoder" | "qwen" | "sigit" | "stakpak" | "trae" | "vtcode")
        && source == Chat
        && model.connection().is_some();
    let conversions = if model.provider_id == "openai"
        && (matches!((agent, source), ("claude", Messages) | ("cursor", Chat))
            || auggie_subscription || gemini_subscription || openclaw_subscription || codebuddy_subscription
            || managed_chat_subscription || managed_messages_subscription)
    {
        &responses[..]
    } else {
        &[]
    };
    let route = select(model, source, &required, conversions, Execution::Relay)
        .map_err(|_| Reason::UnsupportedProtocol.message())?;
    if matches!(route.endpoint.authentication, model_protocols::ProtocolAuthentication::None {}) {
        return Err(Reason::MissingCredentials.message());
    }
    if route.conversion_required {
        let supported = match agent {
            "claude" => crate::acp::model_source::drivers::claude::is_openai_responses_bridge(&route),
            "amp-acp" | "nova" if managed_messages_subscription => {
                model_transport::routing_selection::is_openai_messages_token_sharing_bridge(&route)
            }
            "cursor" => model_transport::routing_selection::is_openai_chat_responses_bridge(&route),
            "codebuddy" if codebuddy_subscription => {
                model_transport::routing_selection::is_openai_chat_token_sharing_bridge(&route)
            }
            "aionrs" | "autohand" | "corust-agent" | "cortex-code" | "deepagents" | "dimcode" | "dirac" | "droid" | "glm-acp-agent" | "goose" | "grok" | "harn" | "hermes" | "iflow" | "junie" | "kilocode" | "mimo-code" | "omp" | "poolside" | "qoder" | "qwen" | "sigit" | "stakpak" | "trae" | "vtcode"
                if managed_chat_subscription =>
            {
                model_transport::routing_selection::is_openai_chat_token_sharing_bridge(&route)
            }
            "openclaw" => model_transport::routing_selection::is_openai_chat_token_sharing_bridge(&route),
            "gemini" if gemini_subscription => {
                model_transport::routing_selection::is_openai_gemini_subscription_bridge(&route)
            }
            "auggie" if auggie_subscription => {
                model_transport::routing_selection::is_openai_chat_responses_bridge(&route)
            }
            _ => false,
        };
        if !supported {
            return Err(Reason::UnsupportedProtocol.message());
        }
    }
    Ok(source)
}

pub fn validate_acp_model_snapshot(
    expected: &provider::Model,
    current: &provider::Model,
) -> Result<(), &'static str> {
    let connection_is_current = match (expected.connection(), current.connection()) {
        (None, None) => return Ok(()),
        (Some(expected), Some(current)) => {
            current.id == expected.id && current.revision == expected.revision
        }
        _ => false,
    };
    if current.status != "active"
        || expected.provider_id != current.provider_id
        || expected.id != current.id
        || expected.api != current.api
        || !connection_is_current
    {
        return Err("ACP model connection or deployment changed");
    }
    Ok(())
}

pub async fn resolve_auto_model(
    message: &str,
    options: &Value,
    needs_tools: bool,
) -> Result<provider::Model, String> {
    let config = agent_config::runtime::get().await;
    let providers = provider::list().await.map_err(crate::host::get().catalog_error)?;
    let acp = request_options_enable_acp(options);
    let supports_connection = acp_model_connection_filter(options["acp_agent"].as_str());
    let candidates = providers
        .values()
        .flat_map(|provider| provider.models.values())
        .filter(|model| !is_acp_model(model))
        .filter(|model| !acp || supports_connection(model))
        .cloned()
        .collect::<Vec<_>>();
    let agent = options.get("agent").and_then(Value::as_str).and_then(|key| config.agents.get(key));
    let soft_preference = agent
        .filter(|agent| !agent.provider.trim().is_empty() && !agent.model.trim().is_empty())
        .map(|agent| model_selection::ModelReference::new(&agent.provider, &agent.model));
    let model_candidates = candidates
        .iter()
        .map(|model| model_selection::ModelCandidate { provider_id: &model.provider_id, model })
        .collect::<Vec<_>>();
    let needs_image_input =
        !agent_multimodal::parse_image_markers(message).1.is_empty();
    let selected = model_selection::select_auto_model(
        &model_selection::AutoModelSelectionRequest {
            message,
            required_context: 0,
            needs_tools,
            needs_image_input,
            needs_attachments: needs_image_input,
            soft_preference,
            query_classification: config.query_classification.clone(),
            model_routes: config.model_routes.clone(),
        },
        &model_candidates,
    )
    .map_err(|error| error.to_string())?;
    candidates
        .into_iter()
        .find(|model| {
            model.provider_id == selected.model.provider && model.id == selected.model.model
        })
        .ok_or_else(|| "Auto 模型选择结果不在 active 候选中".to_string())
}

pub fn acp_route_model(options: &Value) -> provider::Model {
    let model_id = options
        .get("acp_agent")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("acp")
        .to_string();
    provider::Model {
        id: model_id.clone(),
        provider_id: "acp".to_string(),
        api: provider::ApiInfo {
            protocols: None,
            id: model_id.clone(),
            url: String::new(),
            adapter: "acp".to_string(),
        },
        name: model_id,
        family: None,
        capabilities: provider::Capabilities {
            native_tool_search: false,
            catalog_execution: None,
            temperature: false,
            reasoning: false,
            reasoning_options: None,
            attachment: false,
            toolcall: true,
            input: provider::CapabilityIO {
                text: true,
                audio: false,
                image: false,
                video: false,
                pdf: false,
            },
            output: provider::CapabilityIO {
                text: true,
                audio: false,
                image: false,
                video: false,
                pdf: false,
            },
            interleaved: provider::InterleavedCapability::Bool(false),
        },
        cost: provider::ModelCost {
            input: 0.0,
            output: 0.0,
            cache: provider::ModelCostCache { read: 0.0, write: 0.0 },
            experimental_over_200k: None,
        },
        limit: provider::ModelLimit { context: 8192, input: None, output: 4096 },
        status: "active".to_string(),
        options: HashMap::new(),
        headers: HashMap::new(),
        release_date: "1970-01-01".to_string(),
        variants: HashMap::new(),
    }
}

tokio::task_local! {
    /// The session runner shares this scope with each worker in the same turn.
    /// It contains only models whose connection was pinned on first use.
    pub static TURN_CONNECTION_MODELS: std::sync::Arc<
        std::sync::Mutex<HashMap<Option<String>, provider::Model>>
    >;
}

pub async fn resolve_model_for_options(
    model: Option<String>,
    options: &Value,
) -> Result<provider::Model, String> {
    let acp = request_options_enable_acp(options);
    if acp {
        acp_model_source(options)?;
    }
    if request_bypasses_auto_selector(model.as_deref(), options) {
        return Ok(acp_route_model(options));
    }

    if let Ok(Some(pinned)) = TURN_CONNECTION_MODELS.try_with(|models| {
        models.lock().expect("turn model lock").get(&model).cloned()
    }) {
        if acp {
            validate_acp_model_connection(&pinned, options["acp_agent"].as_str())?;
        }
        return Ok(pinned);
    }

    let resolved = if is_auto_model_request(model.as_deref()) {
        resolve_auto_model("", options, true).await?
    } else {
        let resolved = resolve_model(model.clone()).await?;
        if acp && is_acp_model(&resolved) {
            return Err("ACP session_model requires a real non-ACP Provider/model".to_string());
        }
        resolved
    };
    if acp {
        validate_acp_model_connection(&resolved, options["acp_agent"].as_str())?;
    }
    if resolved.connection().is_some()
        && let Ok(pinned) = TURN_CONNECTION_MODELS.try_with(|models| {
            models.lock().expect("turn model lock").entry(model).or_insert_with(|| resolved.clone()).clone()
        })
    {
        return Ok(pinned);
    }
    Ok(resolved)
}

/// 在请求前读取与实际 LLM 路由相同的模型限制，不发起模型请求。
pub fn model_limit_for_request(
    model: Option<String>,
    options: &Value,
) -> provider::ModelLimit {
    block_on(async {
        resolve_model_for_options(model, options)
            .await
            .map(|resolved| resolved.limit)
            .unwrap_or_else(|_| provider::resolve_model_limit(None, None, None))
    })
}

/// 获取当前时间的 Unix 时间戳（毫秒）
///
/// ## 返回值
///
/// 返回自 Unix 纪元（1970-01-01 00:00:00 UTC）以来经过的毫秒数。
/// 如果系统时间获取失败，返回 0。
///
/// ## 平台兼容性
///
/// 使用 `web_time` crate 确保在 WebAssembly 和原生平台上都能正常工作。
pub fn now_ms() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// 创建用于提示接口的虚拟用户信息
///
/// 该函数构造一个 `UserInfo` 结构体，用于在简化的提示接口中
/// 模拟用户会话上下文。生成的用户信息包含必要的元数据，
/// 但省略了完整会话中才需要的字段（如摘要、系统提示等）。
///
/// ## 参数
///
/// - `session_id`: 会话标识符，用于关联这次提示
/// - `model`: 使用的模型配置，从中提取 provider 和 model ID
///
/// ## 返回值
///
/// 返回一个 `message::UserInfo` 实例，包含：
/// - 自动生成的唯一 ID（格式：`prompt-{timestamp}`）
/// - 当前时间戳
/// - 主代理（`main`）的代理标识
/// - 模型引用信息
pub fn dummy_user(session_id: &str, model: &provider::Model) -> message::UserInfo {
    message::UserInfo {
        id: format!("prompt-{}", now_ms()),
        session_id: session_id.to_string(),
        time: message::UserTime { created: now_ms() },
        summary: None,
        agent: "main".to_string(),
        model: message::ModelRef {
            provider_id: model.provider_id.clone(),
            model_id: model.id.clone(),
        },
        system: None,
        tools: None,
        variant: None,
    }
}

/// 在同步上下文中执行异步 Future
///
/// 该函数提供了一个在同步代码中执行异步操作的桥梁。
/// 它会智能检测当前的运行时环境：
///
/// - 如果已经在 Tokio 运行时中，使用 `block_in_place` 避免阻塞整个运行时
/// - 如果不在任何运行时中，创建一个临时的单线程运行时
///
/// ## 类型参数
///
/// - `F`: 要执行的 Future 类型
///
/// ## 参数
///
/// - `fut`: 要执行的异步 Future
///
/// ## 返回值
///
/// 返回 Future 的输出结果
///
/// ## 平台限制
///
/// - **WASM**：不支持此函数，调用将触发 panic
/// - **原生平台**：完全支持
///
/// ## Panics
///
/// - 在 WASM 目标上调用时立即 panic
/// - 创建临时运行时失败时 panic
pub fn block_on<F: std::future::Future>(fut: F) -> F::Output {
    // WASM 平台不支持阻塞操作
    #[cfg(target_arch = "wasm32")]
    panic!("block_on not supported on WASM");

    #[cfg(not(target_arch = "wasm32"))]
    {
        // 尝试获取当前 Tokio 运行时的句柄
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            // 在现有运行时中使用 block_in_place 避免阻塞整个运行时
            return tokio::task::block_in_place(|| handle.block_on(fut));
        }

        // 不在任何运行时中，创建临时单线程运行时
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("failed to build tokio runtime")
            .block_on(fut)
    }
}

/// 流式发送提示并实时接收响应
///
/// 该函数将用户提示发送给 LLM，并通过回调函数实时返回模型的增量输出。
/// 适用于需要逐字显示响应的场景（如聊天界面、实时输出等）。
///
/// ## 参数
///
/// - `prompt`: 用户输入的提示文本
/// - `model`: 可选的模型标识符（格式见 [`resolve_model`] 的说明）
///   - `None`: 使用系统默认模型
///   - `Some("model-id")`: 使用指定模型
///   - `Some("provider/model")`: 使用指定 provider 的指定模型
/// - `on_event`: 事件回调函数，接收 [`PromptStreamEvent`] 类型的流式事件
///
/// ## 事件类型
///
/// 回调函数可能接收到以下事件：
///
/// - `PromptStreamEvent::Delta(String)`: 增量文本输出，应追加显示
/// - `PromptStreamEvent::Done(TokenUsage)`: 流式传输完成，包含 token 使用统计
/// - `PromptStreamEvent::Error(String)`: 发生错误，包含错误描述
///
/// ## 平台限制
///
/// - **Web (WASM)**: 不支持此函数，将立即通过回调返回错误事件
/// - **原生平台**: 完全支持
///
/// ## 使用示例
///
/// ```ignore
/// stream_prompt("解释 Rust 的生命周期", None, |event| {
///     match event {
///         PromptStreamEvent::Delta(text) => {
///             print!("{}", text);
///             // 可以在这里刷新 UI 显示
///         }
///         PromptStreamEvent::Done(usage) => {
///             println!("\n完成！Token 使用：prompt={}, completion={}",
///                 usage.prompt_tokens, usage.completion_tokens);
///         }
///         PromptStreamEvent::Error(e) => {
///             eprintln!("发生错误：{}", e);
///         }
///     }
/// });
/// ```
///
/// ## 内部实现
///
/// 1. 解析模型标识符
/// 2. 构造虚拟用户信息和会话上下文
/// 3. 创建包含用户消息的输入结构
/// 4. 调用底层流式接口，过滤并转发事件
pub fn stream_prompt(
    prompt: &str,
    model: Option<String>,
    mut on_event: impl FnMut(PromptStreamEvent) + Send + 'static,
) {
    // Web 平台不支持此功能
    if cfg!(target_arch = "wasm32") {
        on_event(PromptStreamEvent::Error("Not supported on Web".to_string()));
        return;
    }

    let prompt = prompt.to_string();

    // 解析模型标识符，失败时通过回调返回错误
    let model = match block_on(resolve_model(model)) {
        Ok(m) => m,
        Err(e) => {
            on_event(PromptStreamEvent::Error(e));
            return;
        }
    };

    // 在异步上下文中执行流式请求
    block_on(async move {
        // 构造流式输入结构
        let input = StreamInput {
            user: dummy_user("prompt", &model),
            session_id: "prompt".to_string(),
            model,
            agent: AgentInfo {
                name: "main".to_string(),
                mode: "main".to_string(),
                prompt: Some(String::new()),
                temperature: None,
                top_p: None,
                options: HashMap::new(),
                permission: Default::default(),
            },
            system: Vec::new(),
            abort: None,
            messages: vec![json!({ "role": "user", "content": prompt })],
            small: false,
            tools: HashMap::new(),
            retries: 0,
            retry_in_caller: false,
        };

        let on_event = std::sync::Arc::new(std::sync::Mutex::new(on_event));
        let stream_on_event = on_event.clone();

        // 调用底层流式接口，过滤并转换事件
        let result = crate::host::stream(input, move |ev| match ev {
            // 文本增量：转发给回调
            StreamEvent::Delta(d) => {
                if let Ok(mut on_event) = stream_on_event.lock() {
                    (*on_event)(PromptStreamEvent::Delta(d));
                }
            }
            // 推理增量：在简化接口中忽略
            StreamEvent::ReasoningDelta(_) => {}
            // 工具调用：在简化接口中忽略
            StreamEvent::ToolCalls(_) => {}
            // 远端工具生命周期只用于完整会话 UI，在简化提示接口中忽略
            StreamEvent::RemoteToolUpdate { .. } => {}
            // 完整消息：在简化接口中忽略
            StreamEvent::FullMessages(_) | StreamEvent::AcpStarted => {}
            // 完成：提取使用统计并转发
            StreamEvent::Done { usage, .. } => {
                if let Ok(mut on_event) = stream_on_event.lock() {
                    (*on_event)(PromptStreamEvent::Done(usage));
                }
            }
            // 错误：转换为用户友好的错误信息
            StreamEvent::Error(e) => {
                if let Ok(mut on_event) = stream_on_event.lock() {
                    (*on_event)(PromptStreamEvent::Error(assistant_error_to_string(&e)));
                }
            }
        })
        .await;

        if let Some(message) = missing_stream_error_message(&result)
            && let Ok(mut on_event) = on_event.lock() {
                (*on_event)(PromptStreamEvent::Error(message));
            }
    });
}

/// 流式发送带工具定义的提示
///
/// 与 [`stream_prompt`] 类似，但支持携带工具定义，使 LLM 能够进行函数调用。
/// 工具定义遵循模型提供商的规范，允许 LLM 在需要时请求执行特定操作。
///
/// ## 参数
///
/// - `prompt`: 用户输入的提示文本
/// - `model`: 可选的模型标识符（见 [`resolve_model`] 的格式说明）
/// - `tools`: 工具定义映射，键为工具名称，值为工具规格定义
/// - `on_event`: 事件回调函数，接收完整的 [`StreamEvent`] 类型
///
/// ## 事件类型
///
/// 与 [`stream_prompt`] 不同，此函数返回完整的 [`StreamEvent`]，
/// 包括工具调用事件：
///
/// - `StreamEvent::Delta(String)`: 增量文本输出
/// - `StreamEvent::ReasoningDelta(String)`: 推理过程增量（如思维链）
/// - `StreamEvent::ToolCalls(...)`: 工具调用请求
/// - `StreamEvent::FullMessages(...)`: 完整消息列表
/// - `StreamEvent::Done { ... }`: 完成事件
/// - `StreamEvent::Error(AssistantError)`: 错误事件
///
/// ## 平台限制
///
/// - **Web (WASM)**: 不支持
/// - **原生平台**: 完全支持
///
/// ## 使用示例
///
/// ```ignore
/// use std::collections::HashMap;
///
/// let mut tools = HashMap::new();
/// tools.insert(
///     "search".to_string(),
///     ToolSpec::new("search", "搜索工具", serde_json::json!({ "type": "object" })),
/// );
///
/// stream_prompt_with_tools("搜索 Rust 异步编程的最佳实践", None, tools, |event| {
///     match event {
///         StreamEvent::Delta(text) => print!("{}", text),
///         StreamEvent::ToolCalls(calls) => {
///             // 处理工具调用请求
///             for call in calls {
///                 println!("需要调用工具: {}", call.name);
///             }
///         }
///         _ => {}
///     }
/// });
/// ```
///
/// ## 与 stream_prompt 的区别
///
/// | 特性 | stream_prompt | stream_prompt_with_tools |
/// |------|---------------|-------------------------|
/// | 事件类型 | 简化的 PromptStreamEvent | 完整的 StreamEvent |
/// | 工具支持 | 否 | 是 |
/// | 推理输出 | 忽略 | 可接收 |
/// | 适用场景 | 简单对话 | 需要工具调用的复杂场景 |
pub fn stream_prompt_with_tools(
    prompt: &str,
    model: Option<String>,
    tools: HashMap<String, tools::ToolSpec>,
    mut on_event: impl FnMut(StreamEvent) + Send + 'static,
) {
    // Web 平台不支持此功能
    if cfg!(target_arch = "wasm32") {
        on_event(StreamEvent::Error(message::AssistantError::Unknown {
            message: "Not supported on Web".to_string(),
        }));
        return;
    }

    let prompt = prompt.to_string();

    // 解析模型标识符
    let model = match block_on(resolve_model(model)) {
        Ok(m) => m,
        Err(e) => {
            on_event(StreamEvent::Error(
                serde_json::from_str(&e).unwrap_or(message::AssistantError::Unknown { message: e }),
            ));
            return;
        }
    };

    // 执行流式请求
    block_on(async move {
        let input = StreamInput {
            user: dummy_user("prompt", &model),
            session_id: "prompt".to_string(),
            model,
            agent: AgentInfo {
                name: "main".to_string(),
                mode: "main".to_string(),
                prompt: Some(String::new()),
                temperature: None,
                top_p: None,
                options: HashMap::new(),
                permission: Default::default(),
            },
            system: Vec::new(),
            abort: None,
            messages: vec![json!({ "role": "user", "content": prompt })],
            small: false,
            tools,
            retries: 0,
            retry_in_caller: false,
        };

        let on_event = std::sync::Arc::new(std::sync::Mutex::new(on_event));
        let stream_on_event = on_event.clone();

        // 直接转发所有事件
        let result = crate::host::stream(input, move |ev| {
            if let Ok(mut on_event) = stream_on_event.lock() {
                (*on_event)(ev);
            }
        })
        .await;
        if let Some(message) = missing_stream_error_message(&result)
            && let Ok(mut on_event) = on_event.lock() {
                (*on_event)(StreamEvent::Error(message::AssistantError::Unknown { message }));
            }
    });
}

/// 流式发送多轮对话消息（带工具支持）
///
/// 该函数支持完整的多轮对话场景，允许传入消息历史、系统提示和工具定义。
/// 与单轮提示函数不同，此函数接受完整的消息列表，适用于需要维护上下文的对话场景。
///
/// ## 参数
///
/// - `messages`: 对话消息列表，每条消息是一个 JSON 对象，包含 `role` 和 `content` 字段
///   - `role`: 可以是 `"user"`、`"assistant"` 或 `"system"`
///   - `content`: 消息内容
/// - `system`: 系统提示列表，用于设置 LLM 的行为和角色
/// - `model`: 可选的模型标识符（见 [`resolve_model`] 的格式说明）
/// - `tools`: 工具定义映射
/// - `on_event`: 事件回调函数
///
/// ## 消息格式示例
///
/// ```ignore
/// let messages = vec![
///     json!({ "role": "user", "content": "你好！" }),
///     json!({ "role": "assistant", "content": "你好！有什么我可以帮助你的吗？" }),
///     json!({ "role": "user", "content": "请解释一下 Rust 的所有权" }),
/// ];
///
/// let system = vec![
///     "你是一个 Rust 编程专家".to_string(),
///     "回答要简洁明了".to_string(),
/// ];
///
/// stream_chat_with_tools(messages, system, None, HashMap::new(), |event| {
///     // 处理事件...
/// });
/// ```
///
/// ## 平台限制
///
/// - **Web (WASM)**: 不支持
/// - **原生平台**: 完全支持
///
/// ## 与其他函数的对比
///
/// | 函数 | 消息类型 | 系统提示 | 工具支持 |
/// |------|---------|---------|---------|
/// | stream_prompt | 单条 | 否 | 否 |
/// | stream_prompt_with_tools | 单条 | 否 | 是 |
/// | stream_chat_with_tools | 多条 | 是 | 是 |
/// | send_prompt | 单条 | 否 | 否 |
///
/// ## 使用场景
///
/// - 需要维护对话历史的聊天应用
/// - 需要自定义系统提示的场景
/// - 多轮对话中的工具调用
pub fn stream_chat_with_tools(
    messages: Vec<Value>,
    system: Vec<String>,
    model: Option<String>,
    options: Value,
    tools: HashMap<String, tools::ToolSpec>,
    on_event: impl FnMut(StreamEvent) + Send + 'static,
) {
    stream_chat_with_tools_for_session(
        "chat",
        messages,
        system,
        model,
        options,
        tools,
        on_event,
    );
}

pub fn stream_chat_with_tools_for_session(
    session_id: &str,
    messages: Vec<Value>,
    system: Vec<String>,
    model: Option<String>,
    options: Value,
    tools: HashMap<String, tools::ToolSpec>,
    on_event: impl FnMut(StreamEvent) + Send + 'static,
) {
    stream_chat_with_tools_for_session_with_abort(
        session_id,
        messages,
        system,
        model,
        options,
        tools,
        None,
        false,
        on_event,
    );
}

pub fn stream_chat_with_tools_for_session_with_abort(
    session_id: &str,
    messages: Vec<Value>,
    system: Vec<String>,
    model: Option<String>,
    options: Value,
    tools: HashMap<String, tools::ToolSpec>,
    abort: Option<tokio::sync::watch::Receiver<bool>>,
    retry_in_caller: bool,
    mut on_event: impl FnMut(StreamEvent) + Send + 'static,
) {
    // Web 平台不支持此功能
    if cfg!(target_arch = "wasm32") {
        on_event(StreamEvent::Error(message::AssistantError::Unknown {
            message: "Not supported on Web".to_string(),
        }));
        return;
    }

    let session_id = session_id.to_string();

    // 解析模型标识符
    let model = match block_on(async {
        if let Some(mut cancel) = abort.clone() {
            if *cancel.borrow() {
                return Err("执行已取消".to_string());
            }
            tokio::select! {
                biased;
                _ = cancel.changed() => Err("执行已取消".to_string()),
                result = resolve_model_for_options(model, &options) => result,
            }
        } else {
            resolve_model_for_options(model, &options).await
        }
    }) {
        Ok(m) => m,
        Err(e) => {
            on_event(StreamEvent::Error(
                serde_json::from_str(&e).unwrap_or(message::AssistantError::Unknown { message: e }),
            ));
            return;
        }
    };

    // 执行流式请求
    block_on(async move {
        let agent_options = options
            .as_object()
            .map(|obj| obj.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        let input = StreamInput {
            user: dummy_user(&session_id, &model),
            session_id: session_id.clone(),
            model,
            agent: AgentInfo {
                name: "main".to_string(),
                mode: "main".to_string(),
                prompt: Some(String::new()),
                temperature: None,
                top_p: None,
                options: agent_options,
                permission: Default::default(),
            },
            system,
            abort,
            messages,
            small: false,
            tools,
            retries: 0,
            retry_in_caller,
        };

        let on_event = std::sync::Arc::new(std::sync::Mutex::new(on_event));
        let stream_on_event = on_event.clone();

        // 直接转发所有事件
        let result = crate::host::stream(input, move |ev| {
            if let Ok(mut on_event) = stream_on_event.lock() {
                (*on_event)(ev);
            }
        })
        .await;
        if let Some(message) = missing_stream_error_message(&result)
            && let Ok(mut on_event) = on_event.lock() {
                (*on_event)(StreamEvent::Error(message::AssistantError::Unknown { message }));
            }
    });
}

/// 同步发送提示并获取完整响应
///
/// 与流式函数不同，此函数会等待 LLM 完成所有输出后返回完整结果。
/// 适用于不需要实时显示、只需要最终结果的场景。
///
/// ## 参数
///
/// - `prompt`: 用户输入的提示文本
/// - `model`: 可选的模型标识符（见 [`resolve_model`] 的格式说明）
///
/// ## 返回值
///
/// - `Ok((TokenUsage, String))`: 成功时返回元组
///   - `TokenUsage`: Token 使用统计（包含 prompt_tokens 和 completion_tokens）
///   - `String`: 模型的完整响应文本
/// - `Err(String)`: 错误信息
///
/// ## 平台限制
///
/// - **Web (WASM)**: 不支持，返回错误
/// - **原生平台**: 完全支持
///
/// ## 使用示例
///
/// ```ignore
/// // 使用默认模型
/// match send_prompt("什么是闭包？", None) {
///     Ok((usage, response)) => {
///         println!("回答：{}", response);
///         println!("Token 使用：prompt={}, completion={}",
///             usage.prompt_tokens, usage.completion_tokens);
///     }
///     Err(e) => eprintln!("错误：{}", e),
/// }
///
/// // 使用指定模型
/// let (usage, response) = send_prompt(
///     "解释所有权系统",
///     Some("openai/gpt-4".to_string())
/// )?;
/// ```
///
/// ## 性能考虑
///
/// 由于此函数会阻塞直到 LLM 完成响应，在以下场景中应考虑使用流式接口：
///
/// - 需要实时显示响应的交互式应用
/// - 响应可能很长的复杂查询
/// - 需要更好的用户体验的场景
///
/// ## 内部实现
///
/// 函数内部使用 `Arc<Mutex>` 在同步和异步边界之间共享状态，
/// 收集所有增量输出直到完成或出错。
pub fn send_prompt(
    prompt: &str,
    model: Option<String>,
) -> Result<(models::TokenUsage, String), String> {
    // Web 平台不支持此功能
    if cfg!(target_arch = "wasm32") {
        return Err("Not supported on Web".to_string());
    }

    let prompt = prompt.to_string();

    block_on(async move {
        // 解析模型
        let model = resolve_model(model).await?;

        // 构造输入
        let input = StreamInput {
            user: dummy_user("prompt", &model),
            session_id: "prompt".to_string(),
            model,
            agent: AgentInfo {
                name: "main".to_string(),
                mode: "main".to_string(),
                prompt: Some(String::new()),
                temperature: None,
                top_p: None,
                options: HashMap::new(),
                permission: Default::default(),
            },
            system: Vec::new(),
            abort: None,
            messages: vec![json!({ "role": "user", "content": prompt })],
            small: false,
            tools: HashMap::new(),
            retries: 0,
            retry_in_caller: false,
        };

        // 使用 Arc<Mutex> 共享状态来收集流式输出
        // 元组内容：(token 使用统计, 累积的响应文本, 可选的错误信息)
        let state = std::sync::Arc::new(std::sync::Mutex::new((
            models::TokenUsage::default(),
            String::new(),
            Option::<String>::None,
        )));

        let state2 = state.clone();

        // 执行流式请求并收集结果
        crate::host::stream(input, move |ev| {
            let mut lock = state2.lock().unwrap_or_else(|e| e.into_inner());

            match ev {
                // 累积文本增量
                StreamEvent::Delta(d) => lock.1.push_str(&d),
                // 推理增量：忽略
                StreamEvent::ReasoningDelta(_) => {}
                // 工具调用：忽略
                StreamEvent::ToolCalls(_) => {}
                // 远端工具生命周期：忽略
                StreamEvent::RemoteToolUpdate { .. } => {}
                // 完整消息：忽略
                StreamEvent::FullMessages(_) | StreamEvent::AcpStarted => {}
                // 记录 token 使用统计
                StreamEvent::Done { usage, .. } => lock.0 = usage,
                // 记录错误
                StreamEvent::Error(e) => lock.2 = Some(assistant_error_to_string(&e)),
            }
        })
        .await
        .map_err(|e| e.to_string())?;

        // 提取最终结果
        let (usage, out, err) = state.lock().unwrap_or_else(|e| e.into_inner()).clone();

        // 如果有错误，返回错误
        if let Some(err) = err {
            return Err(err);
        }

        Ok((usage, out))
    })
}

/// 将 AssistantError 转换为用户友好的错误信息
///
/// 该函数将内部的 `AssistantError` 枚举转换为面向用户的中文错误描述，
/// 提供更友好、更具可读性的错误信息。
///
/// ## 参数
///
/// - `e`: 助手错误的引用
///
/// ## 返回值
///
/// 返回用户友好的中文错误描述字符串
///
/// ## 错误类型映射
///
/// | 错误类型 | 中文描述 |
/// |---------|---------|
/// | ProviderAuthError | 未配置 {provider} 的 API Key：{message} |
/// | MessageOutputLengthError | 模型输出过长 |
/// | MessageAbortedError | {message} |
/// | ContextOverflowError | {message} |
/// | APIError | {message} |
/// | Unknown | {message} |
///
/// ## 使用示例
///
/// ```ignore
/// let error = AssistantError::ProviderAuthError {
///     provider_id: "openai".to_string(),
///     message: "请设置 OPENAI_API_KEY".to_string(),
/// };
/// let user_message = assistant_error_to_string(&error);
/// // 结果: "未配置 openai 的 API Key：请设置 OPENAI_API_KEY"
/// ```
pub fn assistant_error_to_string(e: &message::AssistantError) -> String {
    match e {
        message::AssistantError::ProviderAuthError { message, .. }
            if message == vw_api_acp_model::acp_model_source::AcpModelSourceRejectionReason::MissingCredentials.message() =>
        {
            message.clone()
        }
        // Provider 认证错误：缺少 API Key
        message::AssistantError::ProviderAuthError { provider_id, message } => {
            format!("未配置 {} 的 API Key：{}", provider_id, message)
        }
        // 输出长度超限
        message::AssistantError::MessageOutputLengthError => "模型输出过长".to_string(),
        // 消息被中止
        message::AssistantError::MessageAbortedError { message } => message.to_string(),
        // 上下文溢出（token 超过限制）
        message::AssistantError::ContextOverflowError { message, .. } => message.to_string(),
        // API 调用错误
        message::AssistantError::APIError { message, .. } => message.to_string(),
        // 未知错误
        message::AssistantError::Unknown { message } => message.to_string(),
    }
}

pub fn missing_stream_error_message(result: &Result<(), super::Error>) -> Option<String> {
    match result {
        Ok(()) | Err(super::Error::Api(_)) | Err(super::Error::Aborted) => None,
        Err(super::Error::ProviderNotFound(provider_id)) => {
            Some(format!("未找到 provider：{}", provider_id))
        }
        Err(super::Error::Http(error)) => Some(error.to_string()),
    }
}
