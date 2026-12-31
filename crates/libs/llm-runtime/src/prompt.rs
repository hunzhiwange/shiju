use agent_provider::provider;
use message_types as message;
use serde_json::{Value, json};
use session_ui_types as models;
use std::collections::HashMap;
use tool_types as tools;

use super::types::{AgentInfo, PromptStreamEvent, StreamEvent, StreamInput};

pub async fn resolve_model(model: Option<String>) -> Result<provider::Model, String> {
    if let Some(s) =
        model.as_deref().map(str::trim).filter(|s| !model_types::uses_default_model(Some(s)))
    {
        if s.contains('/') {
            let parsed = provider::parse_model(s);

            if parsed.provider_id.trim().is_empty() || parsed.model_id.trim().is_empty() {
                return Err(format!("模型格式错误：{}，请使用 provider/model", s));
            }

            return provider::get_model(&parsed.provider_id, &parsed.model_id)
                .await
                .map_err(crate::host::get().catalog_error);
        }

        let snapshot =
            provider::catalog_snapshot().await.map_err(crate::host::get().catalog_error)?;
        let mut candidates = Vec::<String>::new();
        for (provider_id, info) in snapshot.filtered_providers() {
            if info.models.contains_key(s) {
                candidates.push(provider_id.clone());
            }
        }

        if candidates.is_empty() {
            return Err(format!("未找到模型：{}", s));
        }

        if candidates.len() > 1 {
            candidates.sort();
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

        return provider::get_model(&candidates[0], s)
            .await
            .map_err(crate::host::get().catalog_error);
    }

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

pub fn uses_cli_model(options: &Value) -> bool {
    request_options_enable_acp(options)
        && acp_model_source(options).is_ok_and(|source| {
            source == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal
        })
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

pub(crate) fn acp_connection_protocol(
    model: &provider::Model,
    agent: &str,
) -> Result<model_protocols::ModelProtocol, &'static str> {
    use model_protocols::ModelProtocol::{Chat, Gemini, Messages, Responses};
    use model_transport::routing_selection::{Execution, select};
    use provider_protocol_routes::ConversionSupport;
    use provider_protocol_routes::RouteCapability::{Streaming, Text, Tools};
    use vw_api_acp_model::acp_model_source::AcpModelSourceRejectionReason as Reason;

    if model.status != "active" || is_acp_model(model) {
        return Err(Reason::ModelUnavailable.message());
    }
    if !model.capabilities.toolcall
        || model
            .capabilities
            .catalog_execution
            .as_ref()
            .is_some_and(|catalog| catalog.tool_calls_unsupported)
    {
        return Err(Reason::UnsupportedModelCapability.message());
    }
    let source = crate::acp::model_source::drivers::source_protocol(agent, &model.api)
        .map_err(|_| Reason::UnsupportedProtocol.message())?;
    let required = [Text, Streaming, Tools];
    let responses = [ConversionSupport { source, target: Responses, capabilities: &required }];
    let auggie_subscription = cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && agent == "auggie"
        && source == Chat;
    let gemini_subscription = source == Gemini
        && ((agent == "gemini" && cfg!(all(target_os = "macos", target_arch = "aarch64")))
            || (agent == "antigravity" && acp_agent_registry::ANTIGRAVITY_SESSION_MODEL_TARGET));
    let openclaw_subscription = agent == "openclaw" && source == Chat;
    let codebuddy_subscription =
        agent == "codebuddy" && source == Chat && model.connection().is_some();
    let managed_messages_subscription =
        matches!(agent, "amp-acp" | "nova") && source == Messages && model.connection().is_some();
    let managed_chat_subscription = cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && matches!(
            agent,
            "aionrs"
                | "autohand"
                | "corust-agent"
                | "cortex-code"
                | "deepagents"
                | "dimcode"
                | "dirac"
                | "droid"
                | "glm-acp-agent"
                | "goose"
                | "grok"
                | "harn"
                | "hermes"
                | "iflow"
                | "junie"
                | "kilocode"
                | "mimo-code"
                | "omp"
                | "poolside"
                | "qoder"
                | "qwen"
                | "sigit"
                | "stakpak"
                | "trae"
                | "vtcode"
        )
        && source == Chat
        && model.connection().is_some();
    let conversions = if model.provider_id == "openai"
        && (matches!((agent, source), ("claude", Messages) | ("cursor", Chat))
            || auggie_subscription
            || gemini_subscription
            || openclaw_subscription
            || codebuddy_subscription
            || managed_chat_subscription
            || managed_messages_subscription)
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
            "claude" => {
                crate::acp::model_source::drivers::claude::is_openai_responses_bridge(&route)
            }
            "amp-acp" | "nova" if managed_messages_subscription => {
                model_transport::routing_selection::is_openai_messages_token_sharing_bridge(&route)
            }
            "cursor" => model_transport::routing_selection::is_openai_chat_responses_bridge(&route),
            "codebuddy" if codebuddy_subscription => {
                model_transport::routing_selection::is_openai_chat_token_sharing_bridge(&route)
            }
            "aionrs" | "autohand" | "corust-agent" | "cortex-code" | "deepagents" | "dimcode"
            | "dirac" | "droid" | "glm-acp-agent" | "goose" | "grok" | "harn" | "hermes"
            | "iflow" | "junie" | "kilocode" | "mimo-code" | "omp" | "poolside" | "qoder"
            | "qwen" | "sigit" | "stakpak" | "trae" | "vtcode"
                if managed_chat_subscription =>
            {
                model_transport::routing_selection::is_openai_chat_token_sharing_bridge(&route)
            }
            "openclaw" => {
                model_transport::routing_selection::is_openai_chat_token_sharing_bridge(&route)
            }
            "gemini" | "antigravity" if gemini_subscription => {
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

#[derive(Debug, Clone)]
pub struct ResolvedStreamContext {
    pub model: provider::Model,
    pub provider_info: provider::Info,
    pub auth_info: Option<agent_auth::Info>,
    pub config: std::sync::Arc<agent_config::runtime::Config>,
}

#[derive(Debug, Clone)]
struct CachedStreamResolution {
    config_revision: u64,
    provider_id: String,
    model_id: String,
    connection: Option<model_types::ModelConnectionRef>,
    cli_local: bool,
    context: ResolvedStreamContext,
}

#[derive(Debug, Default, Clone)]
pub struct TurnStreamCache {
    inner: std::sync::Arc<parking_lot::Mutex<Option<CachedStreamResolution>>>,
}

impl TurnStreamCache {
    #[allow(dead_code)]
    pub(crate) fn get_if_matching(
        &self,
        config_revision: u64,
        provider_id: &str,
        model_id: &str,
        connection: Option<&model_types::ModelConnectionRef>,
        cli_local: bool,
    ) -> Option<ResolvedStreamContext> {
        let guard = self.inner.lock();
        guard.as_ref().and_then(|entry| {
            (entry.config_revision == config_revision
                && entry.provider_id == provider_id
                && entry.model_id == model_id
                && entry.connection.as_ref() == connection
                && entry.cli_local == cli_local)
                .then(|| entry.context.clone())
        })
    }

    #[allow(dead_code)]
    pub(crate) fn store(
        &self,
        config_revision: u64,
        provider_id: String,
        model_id: String,
        connection: Option<model_types::ModelConnectionRef>,
        cli_local: bool,
        context: ResolvedStreamContext,
    ) {
        *self.inner.lock() = Some(CachedStreamResolution {
            config_revision,
            provider_id,
            model_id,
            connection,
            cli_local,
            context,
        });
    }
}

tokio::task_local! {
    pub static TURN_CONNECTION_MODELS: std::sync::Arc<
        std::sync::Mutex<HashMap<Option<String>, provider::Model>>
    >;
    pub static TURN_STREAM_CONTEXT: TurnStreamCache;
}

pub async fn resolve_model_for_options(
    model: Option<String>,
    options: &Value,
) -> Result<provider::Model, String> {
    let acp = request_options_enable_acp(options);
    if acp {
        acp_model_source(options)?;
    }
    if uses_cli_model(options) {
        return Ok(acp_route_model(options));
    }

    if let Ok(Some(pinned)) = TURN_CONNECTION_MODELS
        .try_with(|models| models.lock().expect("turn model lock").get(&model).cloned())
    {
        if acp {
            validate_acp_model_connection(&pinned, options["acp_agent"].as_str())?;
        }
        return Ok(pinned);
    }

    let resolved = resolve_model(model.clone()).await?;
    if acp {
        if is_acp_model(&resolved) {
            return Err("ACP session_model requires a real non-ACP Provider/model".to_string());
        }
        validate_acp_model_connection(&resolved, options["acp_agent"].as_str())?;
    }
    if resolved.connection().is_some()
        && let Ok(pinned) = TURN_CONNECTION_MODELS.try_with(|models| {
            models
                .lock()
                .expect("turn model lock")
                .entry(model)
                .or_insert_with(|| resolved.clone())
                .clone()
        })
    {
        return Ok(pinned);
    }
    Ok(resolved)
}

pub fn model_limit_for_request(model: Option<String>, options: &Value) -> provider::ModelLimit {
    block_on(async {
        resolve_model_for_options(model, options)
            .await
            .map(|resolved| resolved.limit)
            .unwrap_or_else(|_| provider::resolve_model_limit(None, None, None))
    })
}

pub fn now_ms() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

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

#[cfg(not(target_arch = "wasm32"))]
pub fn shared_runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    RUNTIME.get_or_init(|| {
        let workers =
            std::thread::available_parallelism().map(|count| count.get().clamp(2, 8)).unwrap_or(4);
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(workers)
            .thread_name("shiju-shared-rt")
            .enable_all()
            .build()
            .expect("failed to build shared tokio runtime")
    })
}

pub fn block_on<F: std::future::Future>(fut: F) -> F::Output {
    #[cfg(target_arch = "wasm32")]
    panic!("block_on not supported on WASM");

    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            return tokio::task::block_in_place(|| handle.block_on(fut));
        }

        shared_runtime().block_on(fut)
    }
}

pub fn stream_prompt(
    prompt: &str,
    model: Option<String>,
    mut on_event: impl FnMut(PromptStreamEvent) + Send + 'static,
) {
    if cfg!(target_arch = "wasm32") {
        on_event(PromptStreamEvent::Error("Not supported on Web".to_string()));
        return;
    }

    let prompt = prompt.to_string();

    let model = match block_on(resolve_model(model)) {
        Ok(m) => m,
        Err(e) => {
            on_event(PromptStreamEvent::Error(e));
            return;
        }
    };

    block_on(async move {
        let input = StreamInput {
            user: dummy_user("prompt", &model),
            session_id: "prompt".to_string(),
            model,
            agent: AgentInfo {
                name: "main".to_string(),
                mode: "main".to_string(),
                prompt: Some(String::new()),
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

        let result = crate::host::stream(input, move |ev| match ev {
            StreamEvent::Delta(d) => {
                if let Ok(mut on_event) = stream_on_event.lock() {
                    (*on_event)(PromptStreamEvent::Delta(d));
                }
            }
            StreamEvent::ReasoningDelta(_) => {}
            StreamEvent::ToolCalls(_) => {}
            StreamEvent::RemoteToolUpdate { .. } => {}
            StreamEvent::FullMessages(_) | StreamEvent::AcpStarted => {}
            StreamEvent::Done { usage, .. } => {
                if let Ok(mut on_event) = stream_on_event.lock() {
                    (*on_event)(PromptStreamEvent::Done(usage));
                }
            }
            StreamEvent::Error(e) => {
                if let Ok(mut on_event) = stream_on_event.lock() {
                    (*on_event)(PromptStreamEvent::Error(assistant_error_to_string(&e)));
                }
            }
        })
        .await;

        if let Some(message) = missing_stream_error_message(&result)
            && let Ok(mut on_event) = on_event.lock()
        {
            (*on_event)(PromptStreamEvent::Error(message));
        }
    });
}

pub fn stream_prompt_with_tools(
    prompt: &str,
    model: Option<String>,
    tools: HashMap<String, tools::ToolSpec>,
    mut on_event: impl FnMut(StreamEvent) + Send + 'static,
) {
    if cfg!(target_arch = "wasm32") {
        on_event(StreamEvent::Error(message::AssistantError::Unknown {
            message: "Not supported on Web".to_string(),
        }));
        return;
    }

    let prompt = prompt.to_string();

    let model = match block_on(resolve_model(model)) {
        Ok(m) => m,
        Err(e) => {
            on_event(StreamEvent::Error(
                serde_json::from_str(&e).unwrap_or(message::AssistantError::Unknown { message: e }),
            ));
            return;
        }
    };

    block_on(async move {
        let input = StreamInput {
            user: dummy_user("prompt", &model),
            session_id: "prompt".to_string(),
            model,
            agent: AgentInfo {
                name: "main".to_string(),
                mode: "main".to_string(),
                prompt: Some(String::new()),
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

        let result = crate::host::stream(input, move |ev| {
            if let Ok(mut on_event) = stream_on_event.lock() {
                (*on_event)(ev);
            }
        })
        .await;
        if let Some(message) = missing_stream_error_message(&result)
            && let Ok(mut on_event) = on_event.lock()
        {
            (*on_event)(StreamEvent::Error(message::AssistantError::Unknown { message }));
        }
    });
}

pub fn stream_chat_with_tools(
    messages: Vec<Value>,
    system: Vec<String>,
    model: Option<String>,
    options: Value,
    tools: HashMap<String, tools::ToolSpec>,
    on_event: impl FnMut(StreamEvent) + Send + 'static,
) {
    stream_chat_with_tools_for_session("chat", messages, system, model, options, tools, on_event);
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
        session_id, messages, system, model, options, tools, None, false, on_event,
    );
}

#[expect(clippy::too_many_arguments, reason = "Keep the existing request forwarding interface")]
pub async fn stream_chat_with_tools_for_session_with_abort_async(
    session_id: String,
    messages: Vec<Value>,
    system: Vec<String>,
    model: Option<String>,
    options: Value,
    tools: HashMap<String, tools::ToolSpec>,
    abort: Option<tokio::sync::watch::Receiver<bool>>,
    retry_in_caller: bool,
    mut on_event: impl FnMut(StreamEvent) + Send + 'static,
) {
    if cfg!(target_arch = "wasm32") {
        on_event(StreamEvent::Error(message::AssistantError::Unknown {
            message: "Not supported on Web".to_string(),
        }));
        return;
    }

    let resolved_model = if let Some(mut cancel) = abort.clone() {
        if *cancel.borrow() {
            Err("执行已取消".to_string())
        } else {
            tokio::select! {
                biased;
                _ = cancel.changed() => Err("执行已取消".to_string()),
                result = resolve_model_for_options(model, &options) => result,
            }
        }
    } else {
        resolve_model_for_options(model, &options).await
    };

    let model = match resolved_model {
        Ok(m) => m,
        Err(e) => {
            on_event(StreamEvent::Error(
                serde_json::from_str(&e).unwrap_or(message::AssistantError::Unknown { message: e }),
            ));
            return;
        }
    };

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

    let result = crate::host::stream(input, move |ev| {
        if let Ok(mut on_event) = stream_on_event.lock() {
            (*on_event)(ev);
        }
    })
    .await;
    if let Some(message) = missing_stream_error_message(&result)
        && let Ok(mut on_event) = on_event.lock()
    {
        (*on_event)(StreamEvent::Error(message::AssistantError::Unknown { message }));
    }
}

#[expect(clippy::too_many_arguments, reason = "Keep the existing request forwarding interface")]
pub fn stream_chat_with_tools_for_session_with_abort(
    session_id: &str,
    messages: Vec<Value>,
    system: Vec<String>,
    model: Option<String>,
    options: Value,
    tools: HashMap<String, tools::ToolSpec>,
    abort: Option<tokio::sync::watch::Receiver<bool>>,
    retry_in_caller: bool,
    on_event: impl FnMut(StreamEvent) + Send + 'static,
) {
    block_on(stream_chat_with_tools_for_session_with_abort_async(
        session_id.to_string(),
        messages,
        system,
        model,
        options,
        tools,
        abort,
        retry_in_caller,
        on_event,
    ));
}

pub fn send_prompt(
    prompt: &str,
    model: Option<String>,
) -> Result<(models::TokenUsage, String), String> {
    if cfg!(target_arch = "wasm32") {
        return Err("Not supported on Web".to_string());
    }

    let prompt = prompt.to_string();

    block_on(async move {
        let model = resolve_model(model).await?;

        let input = StreamInput {
            user: dummy_user("prompt", &model),
            session_id: "prompt".to_string(),
            model,
            agent: AgentInfo {
                name: "main".to_string(),
                mode: "main".to_string(),
                prompt: Some(String::new()),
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

        let state = std::sync::Arc::new(std::sync::Mutex::new((
            models::TokenUsage::default(),
            String::new(),
            Option::<String>::None,
        )));

        let state2 = state.clone();

        crate::host::stream(input, move |ev| {
            let mut lock = state2.lock().unwrap_or_else(|e| e.into_inner());

            match ev {
                StreamEvent::Delta(d) => lock.1.push_str(&d),
                StreamEvent::ReasoningDelta(_) => {}
                StreamEvent::ToolCalls(_) => {}
                StreamEvent::RemoteToolUpdate { .. } => {}
                StreamEvent::FullMessages(_) | StreamEvent::AcpStarted => {}
                StreamEvent::Done { usage, .. } => lock.0 = usage,
                StreamEvent::Error(e) => lock.2 = Some(assistant_error_to_string(&e)),
            }
        })
        .await
        .map_err(|e| e.to_string())?;

        let (usage, out, err) = state.lock().unwrap_or_else(|e| e.into_inner()).clone();

        if let Some(err) = err {
            return Err(err);
        }

        Ok((usage, out))
    })
}

pub fn assistant_error_to_string(e: &message::AssistantError) -> String {
    match e {
        message::AssistantError::ProviderAuthError { message, .. }
            if message == vw_api_acp_model::acp_model_source::AcpModelSourceRejectionReason::MissingCredentials.message() =>
        {
            message.clone()
        }
        message::AssistantError::ProviderAuthError { provider_id, message } => {
            format!("未配置 {} 的 API Key：{}", provider_id, message)
        }
        message::AssistantError::MessageOutputLengthError => "模型输出过长".to_string(),
        message::AssistantError::MessageAbortedError { message } => message.to_string(),
        message::AssistantError::ContextOverflowError { message, .. } => message.to_string(),
        message::AssistantError::APIError { message, .. } => message.to_string(),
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
