use agent_auth as auth;
use agent_config::runtime as config;
use agent_installation as installation;

use agent_provider::provider;
use agent_provider::transform as provider_transform;
use message_types as message;
use tool_types as tools;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
use super::acp::request::do_stream_request_acp;
#[cfg(not(target_arch = "wasm32"))]
use super::aisdk::{do_stream_request_aisdk, driver::validate_catalog_request};
use super::logging::LOGGER;
use super::messages::{build_chat_messages, build_system_messages, has_tool_calls, resolve_tools};
use super::options::merge_deep_value;
use super::{Error, StreamEvent, types::StreamInput};
pub use model_relay_http::REQUEST_BODY_LIMIT as RELAY_REQUEST_BODY_LIMIT;

pub fn requests_employee_acp(options: &Value) -> bool {
    options.get("acp_agent").and_then(Value::as_str).is_some_and(|name| {
        name.trim().eq_ignore_ascii_case(acp_agent_registry::EMPLOYEE_ACP_BACKEND)
    })
}

#[doc(hidden)]
pub fn request_options_map_enable_acp(options: &HashMap<String, Value>) -> bool {
    options.get("acp_test").and_then(Value::as_bool).unwrap_or(false)
        || options
            .get("acp_agent")
            .and_then(Value::as_str)
            .is_some_and(|value| !value.trim().is_empty())
}

#[doc(hidden)]
pub fn request_options_value_enable_acp(options: &Value) -> bool {
    options.get("acp_test").and_then(Value::as_bool).unwrap_or(false)
        || options
            .get("acp_agent")
            .and_then(Value::as_str)
            .is_some_and(|value| !value.trim().is_empty())
}

#[doc(hidden)]
pub fn acp_route_provider_info() -> provider::Info {
    provider::Info {
        id: "acp".to_string(),
        name: "ACP".to_string(),
        source: provider::ProviderSource::Config,
        env: Vec::new(),
        key: None,
        options: HashMap::new(),
        models: HashMap::new(),
    }
}

#[doc(hidden)]
pub fn resolve_stream_provider_info(
    provider_id: &str,
    provider_info: Option<provider::Info>,
    acp_requested: bool,
) -> Result<provider::Info, Error> {
    match provider_info {
        Some(provider_info) => Ok(provider_info),
        None if acp_requested && provider_id == "acp" => Ok(acp_route_provider_info()),
        None => Err(Error::ProviderNotFound(provider_id.to_string())),
    }
}

pub use super::prompt::{ResolvedStreamContext, TURN_STREAM_CONTEXT, TurnStreamCache};

pub async fn stream<H: Host>(
    input: StreamInput,
    on_event: impl FnMut(StreamEvent) + Send + 'static,
) -> Result<(), Error> {
    stream_with_resolved::<H>(input, None, on_event).await
}

pub async fn stream_with_resolved<H: Host>(
    input: StreamInput,
    resolved: Option<ResolvedStreamContext>,
    on_event: impl FnMut(StreamEvent) + Send + 'static,
) -> Result<(), Error> {
    let Some(mut abort) = input.abort.clone() else {
        return stream_inner::<H>(input, resolved, on_event).await;
    };
    if *abort.borrow() {
        return Err(Error::Aborted);
    }
    tokio::select! {
        biased;
        _ = abort.changed() => Err(Error::Aborted),
        result = stream_inner::<H>(input, resolved, on_event) => result,
    }
}

async fn stream_inner<H: Host>(
    input: StreamInput,
    resolved: Option<ResolvedStreamContext>,
    mut on_event: impl FnMut(StreamEvent) + Send + 'static,
) -> Result<(), Error> {
    let l = LOGGER
        .clone_logger()
        .tag("providerID", &input.model.provider_id)
        .tag("modelID", &input.model.id)
        .tag("sessionID", &input.session_id)
        .tag("small", &input.small.to_string())
        .tag("agent", &input.agent.name)
        .tag("mode", &input.agent.mode);

    l.debug(
        "stream",
        Some({
            let mut m = Map::new();
            m.insert("modelID".to_string(), Value::String(input.model.id.clone()));
            m.insert("providerID".to_string(), Value::String(input.model.provider_id.clone()));
            m
        }),
    );

    let input_options = Value::Object(input.agent.options.clone().into_iter().collect());
    let acp_requested_by_input = request_options_map_enable_acp(&input.agent.options);
    let employee = requests_employee_acp(&input_options);
    let cli_local = employee || acp_requested_by_input
        && super::prompt::acp_model_source(&input_options)
            .map_err(|error| Error::Api(message::AssistantError::Unknown { message: error }))?
            == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal;
    let connection = if cli_local { None } else { input.model.connection() };
    let current_config_revision = config::config_revision();
    let passed_resolved = resolved.filter(|ctx| {
        ctx.model.provider_id == input.model.provider_id && ctx.model.id == input.model.id
    });
    let cached_resolved = if passed_resolved.is_some() {
        passed_resolved
    } else {
        TURN_STREAM_CONTEXT
            .try_with(|cache| {
                cache.get_if_matching(
                    current_config_revision,
                    &input.model.provider_id,
                    &input.model.id,
                    connection,
                    cli_local,
                )
            })
            .ok()
            .flatten()
    };

    let (cfg, provider_info, auth_info) = if let Some(ctx) = cached_resolved {
        (ctx.config, ctx.provider_info, ctx.auth_info)
    } else {
        let (cfg, provider_info, auth_info) = tokio::join!(
            async { config::get_arc().await },
            async {
                if cli_local {
                    Ok(Some(acp_route_provider_info()))
                } else if let Some(connection) = connection {
                    provider::get_provider_for_bound_model(
                        &input.model.provider_id,
                        &input.model.id,
                        connection,
                        &input.model.api,
                    )
                    .await
                } else {
                    provider::get_provider(&input.model.provider_id).await
                }
            },
            async {
                if cli_local || connection.is_some() {
                    None
                } else {
                    auth::get(&input.model.provider_id)
                }
            },
        );
        let provider_info = resolve_stream_provider_info(
            &input.model.provider_id,
            provider_info.map_err(|error| {
                let error = crate::catalog_error::assistant_error(error);
                on_event(StreamEvent::Error(error.clone()));
                Error::Api(error)
            })?,
            cli_local,
        )?;
        let _ = TURN_STREAM_CONTEXT.try_with(|cache| {
            cache.store(
                current_config_revision,
                input.model.provider_id.clone(),
                input.model.id.clone(),
                connection.cloned(),
                cli_local,
                ResolvedStreamContext {
                    model: input.model.clone(),
                    provider_info: provider_info.clone(),
                    auth_info: auth_info.clone(),
                    config: cfg.clone(),
                },
            );
        });
        (cfg, provider_info, auth_info)
    };
    #[cfg(not(target_arch = "wasm32"))]
    let multimodal_config = cfg.multimodal.clone();
    #[cfg(target_arch = "wasm32")]
    let _ = cfg;

    let system_msgs = build_system_messages(&input);

    let mut merged_options = Value::Object(Map::new());

    merge_deep_value(
        &mut merged_options,
        &Value::Object(provider_info.options.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
    );

    merge_deep_value(
        &mut merged_options,
        &Value::Object(input.model.options.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
    );

    merge_deep_value(
        &mut merged_options,
        &Value::Object(input.agent.options.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
    );

    if let Some(variant) = input.user.variant.as_ref()
        && !input.small
            && let Some(opts) = input.model.variants.get(variant) {
                merge_deep_value(
                    &mut merged_options,
                    &Value::Object(opts.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
                );
            }

    // Restore request-owned fields atomically after provider, model and variant defaults.
    // Deep merging a selection would let defaults supply a backend or resurrect a clear.
    use vw_api_acp_model::native_options::ACP_NATIVE_SELECTION;
    if let Some(fields) = merged_options.as_object_mut() {
        for key in [
            "acp_agent", "acp_test", "acp_session_config", "acp_session_model",
            "acp_session_mode", "acp_auth_policy", "acp_permission_mode",
            "acp_non_interactive_permissions", ACP_NATIVE_SELECTION,
        ] {
            fields.remove(key);
            if let Some(value) = input_options.get(key) {
                fields.insert(key.into(), value.clone());
            }
        }
        if fields.contains_key(ACP_NATIVE_SELECTION) {
            if !cli_local || !acp_requested_by_input {
                return Err(Error::Api(message::AssistantError::Unknown {
                    message: "native selection requires CLI-local ACP".into(),
                }));
            }
            fields.remove("reasoning_effort");
            fields.remove("thought_level");
        }
    }
    if request_options_value_enable_acp(&merged_options)
        || super::prompt::is_acp_model(&input.model)
    {
        merged_options["acp_model_source"] = input_options
            .get("acp_model_source")
            .cloned()
            .unwrap_or_else(|| json!(if cli_local { "cli_local" } else { "session_model" }));
    }


    let temperature = if input.model.capabilities.temperature {
        merged_options.get("temperature").and_then(Value::as_f64)
    } else {
        None
    };

    let top_p = input.agent.top_p.or_else(|| merged_options.get("top_p").and_then(Value::as_f64));

    let max_output_tokens = if input.model.provider_id.contains("github-copilot") {
        None
    } else {
        let default_limit = provider_transform::max_output_tokens(input.model.limit.output);

        let override_limit = merged_options
            .get("max_output_tokens")
            .and_then(Value::as_u64)
            .or_else(|| merged_options.get("max_completion_tokens").and_then(Value::as_u64))
            .or_else(|| merged_options.get("max_tokens").and_then(Value::as_u64));

        match (default_limit, override_limit) {
            (_, Some(0)) => None,
            (0, Some(v)) => Some(v),
            (0, None) => None,
            (d, Some(v)) => Some(v.min(d)),
            (d, None) => Some(d),
        }
    };

    let retries =
        merged_options.get("max_retries").and_then(Value::as_u64).unwrap_or(input.retries);


    let adapter = input.model.api.adapter.trim();
    let force_acp = request_options_value_enable_acp(&merged_options);
    let is_acp_adapter =
        force_acp || matches!(adapter, "acp" | "agent-client-protocol" | "agent_client_protocol");
    if is_acp_adapter {
        on_event(StreamEvent::AcpStarted);
    }

    let mut tools = resolve_tools(&input.tools, &input.agent.permission, &input.user);
    if !input.model.capabilities.toolcall
        && (is_acp_adapter || input.model.capabilities.catalog_execution.is_none())
    {
        tools.clear();
    }

    let is_litellm_proxy = provider_info.options.get("litellmProxy").and_then(Value::as_bool)
        == Some(true)
        || input.model.provider_id.to_ascii_lowercase().contains("litellm")
        || input.model.api.id.to_ascii_lowercase().contains("litellm");

    if is_litellm_proxy && tools.is_empty() && has_tool_calls(&input.messages) {
        tools.insert(
            "_noop".to_string(),
            tools::ToolSpec::new(
                "_noop",
                "Placeholder for LiteLLM/Anthropic proxy compatibility - required when message history contains tool calls but no active tools are needed",
                json!({ "type": "object", "properties": {} }),
            ),
        );
    }


    let mut headers: HashMap<String, String> = HashMap::new();

    if input.model.provider_id.starts_with("vibewindow") {
        if let Some(project_id) = H::project_id() {
            headers.insert("x-vibewindow-project".to_string(), project_id);
        }
        headers.insert("x-vibewindow-session".to_string(), input.session_id.clone());
        headers.insert("x-vibewindow-request".to_string(), input.user.id.clone());
        headers.insert(
            "x-vibewindow-client".to_string(),
            H::client_id(),
        );
    } else if input.model.provider_id != "anthropic" {
        headers.insert("User-Agent".to_string(), installation::user_agent());
    }

    for (k, v) in &input.model.headers {
        headers.insert(k.clone(), v.clone());
    }


    let request_retries = if is_acp_adapter || input.retry_in_caller { 0 } else { retries };
    if is_acp_adapter {
        tracing::info!(
            target: "vw_agent",
            model = %input.model.api.id,
            provider = %input.model.provider_id,
            adapter,
            force_acp,
            request_retries,
            requested_acp_agent = merged_options
                .get("acp_agent")
                .and_then(|value| value.as_str())
                .unwrap_or_default(),
            "routing chat stream through ACP"
        );
    }
    let is_openai_compatible_adapter = matches!(
        adapter,
        "openai"
            | "openai-compatible"
            | "openai-responses"
            | "acp"
            | "agent-client-protocol"
            | "agent_client_protocol"
    ) || is_acp_adapter;
    if connection.is_none()
        && !is_openai_compatible_adapter
        && input.model.provider_id != "zai-coding-plan"
        && input.model.provider_id != "zhipuai-coding-plan"
    {
        let err = message::AssistantError::Unknown {
            message: format!(
                "aisdk streaming 仅支持 openai/openai-compatible/openai-responses/acp adapter：{adapter}"
            ),
        };
        on_event(StreamEvent::Error(err.clone()));
        return Err(Error::Api(err));
    }


    #[cfg(target_arch = "wasm32")]
    {
        let err = message::AssistantError::Unknown { message: "Not supported on Web".to_string() };
        on_event(StreamEvent::Error(err.clone()));
        return Err(Error::Api(err));
    }


    #[cfg(not(target_arch = "wasm32"))]
    {
        if is_acp_adapter
            && !cli_local
            && let Err(reason) = super::prompt::validate_acp_model_connection(
                &input.model,
                input_options["acp_agent"].as_str(),
            )
        {
            let error = message::AssistantError::Unknown { message: reason.into() };
            on_event(StreamEvent::Error(error.clone()));
            return Err(Error::Api(error));
        }
        let relay = match connection.filter(|_| !is_acp_adapter) {
            Some(_) => match H::start_connection_relay(&input.model, &input.session_id).await {
                Ok(relay) => Some(relay),
                Err(error) => {
                    if let Error::Api(assistant_error) = &error {
                        on_event(StreamEvent::Error(assistant_error.clone()));
                    }
                    return Err(error);
                }
            },
            None => None,
        };
        if !is_acp_adapter {
            super::aisdk::reasoning::apply_default_effort(&input.model, &mut merged_options);
            if let Err(error) =
                validate_catalog_request(&input.model, &input.messages, &tools, &merged_options)
            {
                on_event(StreamEvent::Error(error.clone()));
                return Err(Error::Api(error));
            }
        }

        let chat_messages = if employee {
            Value::Array(input.messages.clone())
        } else {
            let chat_messages = build_chat_messages(&system_msgs, &input.messages, &input.model);
            match agent_multimodal::prepare_openai_json_messages_for_provider(
                chat_messages,
                &multimodal_config,
            )
            .await
            {
                Ok(messages) => {
                    if let Err(message) = assert_no_raw_image_paths(&messages) {
                        let err = message::AssistantError::Unknown { message };
                        on_event(StreamEvent::Error(err.clone()));
                        return Err(Error::Api(err));
                    }
                    messages
                }
                Err(error) => {
                    let err = message::AssistantError::Unknown {
                        message: format!("multimodal image preparation failed: {error}"),
                    };
                    on_event(StreamEvent::Error(err.clone()));
                    return Err(Error::Api(err));
                }
            }
        };

        let emit_full_messages = cfg!(test)
            || merged_options
                .get("debug_full_messages")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            || std::env::var_os("VIBEWINDOW_DEBUG_FULL_MESSAGES").is_some_and(|value| {
                value.to_str().is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            });
        if emit_full_messages
            && let Value::Array(msgs) = &chat_messages
        {
            on_event(StreamEvent::FullMessages(msgs.clone()));
        }

        let mut aisdk_options = merged_options.clone();
        if let Some(obj) = aisdk_options.as_object_mut() {
            obj.remove("litellmProxy");
            obj.remove(agent_multimodal::DISABLE_OCR_OPTION);
        }

        let mut attempt = 0u64;
        loop {
            if should_abort(input.abort.as_ref()) {
                on_event(StreamEvent::Error(message::AssistantError::MessageAbortedError {
                    message: "aborted".to_string(),
                }));
                return Err(Error::Aborted);
            }

            attempt += 1;

            H::emit_model(None, Value::Null).await;
            let mut model_usage = Value::Null;
            let mut output_started = false;
            let mut request_event = |event: StreamEvent| {
                if let StreamEvent::Done { usage, .. } = &event {
                    model_usage = plugin_hooks::hook_model::token_usage(
                        usage.input_tokens,
                        usage.output_tokens,
                        usage.cached_tokens,
                        usage.reasoning_tokens,
                    );
                }

                output_started |= matches!(&event, StreamEvent::Delta(text) | StreamEvent::ReasoningDelta(text) if !text.is_empty())
                    || matches!(&event, StreamEvent::ToolCalls(calls) if !calls.is_empty())
                    || matches!(&event, StreamEvent::RemoteToolUpdate { .. });
                on_event(event);
            };
            let res = if is_acp_adapter {
                do_stream_request_acp::<H::Acp>(
                    &input.model,
                    &provider_info,
                    auth_info.as_ref(),
                    &aisdk_options,
                    &chat_messages,
                    &input.session_id,
                    input.abort.as_ref(),
                    &mut request_event,
                )
                .await
            } else {
                let sdk_host = H::sdk_host();
                let relay_host;
                let (request_host, model, headers) = if let Some(relay) = &relay {
                    relay_host = super::aisdk::host::RelayHost {
                        host: &sdk_host,
                        upstream_model: &input.model,
                        token: &relay.token,
                        forward_reasoning_effort: relay.forward_reasoning_effort,
                    };
                    (&relay_host as &dyn super::aisdk::host::Host, &relay.model, &relay.model.headers)
                } else {
                    (&sdk_host as &dyn super::aisdk::host::Host, &input.model, &headers)
                };
                do_stream_request_aisdk(
                    request_host,
                    &provider_info,
                    auth_info.as_ref(),
                    headers,
                    &aisdk_options,
                    model,
                    &chat_messages,
                    &tools,
                    temperature,
                    top_p,
                    max_output_tokens,
                    0,
                    input.abort.as_ref(),
                    &mut request_event,
                )
                .await
            };

            let status = if should_abort(input.abort.as_ref()) {
                "cancelled"
            } else if res.is_ok() {
                "completed"
            } else {
                "failed"
            };
            H::emit_model(Some(status), model_usage).await;
            match res {
                Ok(()) => return Ok(()),
                Err(Error::Api(mut err)) => {
                    let retry_allowed = if is_acp_adapter {
                        is_acp_retryable_assistant_error(&err)
                    } else {
                        is_retryable_assistant_error(&err)
                    };
                    if output_started {
                        crate::replay_safety::prevent_error_replay(&mut err);
                    }
                    let retry_budget_exhausted = attempt > request_retries;
                    if output_started || !retry_allowed || retry_budget_exhausted {
                        on_event(StreamEvent::Error(err.clone()));
                        return Err(Error::Api(err));
                    }
                    let delay_ms =
                        crate::retry_delay::delay(attempt, Some(&err)).min(5_000);
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                }
                Err(e) => return Err(e),
            }
        }
    }
}

#[doc(hidden)]
pub fn should_abort(rx: Option<&tokio::sync::watch::Receiver<bool>>) -> bool {
    rx.is_some_and(|r| *r.borrow())
}

#[doc(hidden)]
pub fn is_retryable_assistant_error(err: &message::AssistantError) -> bool {
    match err {
        message::AssistantError::APIError { is_retryable, .. } => *is_retryable,
        message::AssistantError::Unknown { message } if is_acp_session_changed_message(message) => {
            true
        }
        _ => false,
    }
}

#[doc(hidden)]
pub fn is_acp_retryable_assistant_error(err: &message::AssistantError) -> bool {
    match err {
        message::AssistantError::Unknown { message } => {
            let normalized = message.to_ascii_lowercase();
            is_acp_session_changed_message(message)
                || normalized.contains("timed out")
                || normalized.contains("timeout")
                || normalized.contains("acp agent disconnected during request")
                || normalized.contains("queue owner disconnected before prompt completion")
                || normalized.contains("error decoding response body")
                || normalized.contains("eof while parsing a value")
        }
        message::AssistantError::APIError { message, .. } => {
            let normalized = message.to_ascii_lowercase();
            is_acp_session_changed_message(message)
                || normalized.contains("timed out")
                || normalized.contains("timeout")
                || normalized.contains("acp agent disconnected during request")
                || normalized.contains("error decoding response body")
                || normalized.contains("eof while parsing a value")
        }
        _ => false,
    }
}

#[doc(hidden)]
pub fn is_acp_session_changed_message(message: &str) -> bool {
    message.to_ascii_lowercase().contains("acp session changed:")
}

#[doc(hidden)]
pub fn assert_no_raw_image_paths(messages: &Value) -> Result<(), String> {
    let Some(arr) = messages.as_array() else {
        return Ok(());
    };
    for message in arr {
        let Some(content) = message.get("content").and_then(Value::as_str) else {
            continue;
        };
        let (_, refs) = agent_multimodal::parse_image_markers(content);
        for reference in refs {
            if reference.starts_with("data:") {
                continue;
            }
            return Err("multimodal provider boundary rejected raw image reference (expected data URI or asset text)".to_string());
        }
    }
    Ok(())
}


pub trait Host: Send + Sync + 'static {
    #[cfg(not(target_arch = "wasm32"))]
    type Acp: crate::acp::host::Host;
    #[cfg(not(target_arch = "wasm32"))]
    type Sdk: crate::aisdk::host::Host + Send;
    #[cfg(not(target_arch = "wasm32"))]
    fn sdk_host() -> Self::Sdk;
    #[cfg(not(target_arch = "wasm32"))]
    fn start_connection_relay<'a>(
        model: &'a provider::Model,
        _session: &'a str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<crate::aisdk::host::SessionRelay, Error>> + Send + 'a>> {
        Box::pin(async {
            Err(Error::Api(message::AssistantError::ProviderAuthError {
                provider_id: model.provider_id.clone(),
                message: "Model connection relay is unavailable".into(),
            }))
        })
    }
    fn project_id() -> Option<String>;
    fn client_id() -> String;
    fn emit_model(status: Option<&'static str>, usage: Value)
        -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>;
}
