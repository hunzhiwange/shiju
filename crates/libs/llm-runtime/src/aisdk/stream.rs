#[cfg(not(target_arch = "wasm32"))]
use aisdk::core::LanguageModelRequest;
#[cfg(not(target_arch = "wasm32"))]
use aisdk::core::capabilities::ToolCallSupport;
#[cfg(not(target_arch = "wasm32"))]
use aisdk::core::language_model::LanguageModelResponseContentType as AiContent;
#[cfg(not(target_arch = "wasm32"))]
use aisdk::core::language_model::{
    LanguageModelStreamChunk as AiStreamChunk, LanguageModelStreamChunkType,
};
#[cfg(not(target_arch = "wasm32"))]
use aisdk::core::tools::{Tool as AiTool, ToolExecute as AiToolExecute};
#[cfg(not(target_arch = "wasm32"))]
use futures_util::StreamExt;
#[cfg(not(target_arch = "wasm32"))]
use serde_json::{Map, Value};
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, LazyLock};

#[cfg(not(target_arch = "wasm32"))]
const TOOL_SCHEMA_CACHE_MAX_ENTRIES: usize = 512;

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ToolSchemaCacheKey {
    tool_id: String,
    schema_hash: [u8; 32],
    enforce_strict: bool,
    ensure_object_type: bool,
}

#[cfg(not(target_arch = "wasm32"))]
static TOOL_SCHEMA_CACHE: LazyLock<
    parking_lot::RwLock<HashMap<ToolSchemaCacheKey, Arc<aisdk::__private::schemars::Schema>>>,
> = LazyLock::new(|| parking_lot::RwLock::new(HashMap::new()));

#[cfg(not(target_arch = "wasm32"))]
struct Sha256Writer(sha2::Sha256);

#[cfg(not(target_arch = "wasm32"))]
impl std::io::Write for Sha256Writer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        use sha2::Digest;
        self.0.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn hash_json_value(value: &Value) -> [u8; 32] {
    use sha2::Digest;
    let mut writer = Sha256Writer(sha2::Sha256::new());
    let _ = serde_json::to_writer(&mut writer, value);
    writer.0.finalize().into()
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn cached_tool_schema(
    tool_id: &str,
    raw_schema: &Value,
    enforce_strict: bool,
    ensure_object_type: bool,
) -> Result<Arc<aisdk::__private::schemars::Schema>, Error> {
    let key = ToolSchemaCacheKey {
        tool_id: tool_id.to_owned(),
        schema_hash: hash_json_value(raw_schema),
        enforce_strict,
        ensure_object_type,
    };
    if let Some(cached) = TOOL_SCHEMA_CACHE.read().get(&key) {
        return Ok(Arc::clone(cached));
    }

    let mut parameters = raw_schema.clone();
    if ensure_object_type {
        let object = parameters.as_object_mut().ok_or_else(|| {
            Error::Api(message_types::AssistantError::Unknown {
                message: format!("invalid schema for tool {tool_id}"),
            })
        })?;
        object.entry("type").or_insert_with(|| "object".into());
    }
    if enforce_strict {
        normalize_strict_object_required(&mut parameters);
    }

    let parsed =
        serde_json::from_value::<aisdk::__private::schemars::Schema>(parameters).map_err(|_| {
            Error::Api(message_types::AssistantError::Unknown {
                message: format!("invalid schema for tool {tool_id}"),
            })
        })?;
    let schema = Arc::new(parsed);
    let mut cache = TOOL_SCHEMA_CACHE.write();
    if cache.len() >= TOOL_SCHEMA_CACHE_MAX_ENTRIES && !cache.contains_key(&key) {
        cache.clear();
    }
    cache.insert(key, Arc::clone(&schema));
    Ok(schema)
}

#[cfg(not(target_arch = "wasm32"))]
use crate::logging::LOGGER;
#[cfg(not(target_arch = "wasm32"))]
use crate::{Error, StreamEvent};
use model_types::ToolCall;
#[cfg(not(target_arch = "wasm32"))]
use tool_types as tools;
#[cfg(not(target_arch = "wasm32"))]
use vw_api_usage::{UsageInputSemantics, UsageReasoningSemantics, UsageTokens};

#[cfg(not(target_arch = "wasm32"))]
use super::error::{aisdk_assistant_error_log_fields, assistant_error_from_stream};
#[cfg(not(target_arch = "wasm32"))]
use super::util::{
    normalize_strict_object_required, should_abort, stop_sequences_from_value,
    token_usage_from_aisdk_usage,
};

#[cfg(not(target_arch = "wasm32"))]
pub fn aisdk_stream_chunk_error(kind: &str, message: String) -> message_types::AssistantError {
    message_types::AssistantError::APIError {
        message: message.clone(),
        status_code: None,
        is_retryable: false,
        response_headers: None,
        response_body: Some(message.clone()),
        metadata: Some(Box::new(HashMap::from([
            ("source".to_string(), "aisdk".to_string()),
            ("raw_error".to_string(), message),
            ("stream_failure_kind".to_string(), kind.to_string()),
        ]))),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn normalize_tool_call_id(id: &str, request_namespace: &str) -> String {
    let Some(index) = id.strip_prefix("openai-tool-call-") else {
        return id.to_string();
    };
    if index.is_empty() || !index.bytes().all(|byte| byte.is_ascii_digit()) {
        return id.to_string();
    }

    format!("openai-tool-call-{request_namespace}-{index}")
}

#[cfg(not(target_arch = "wasm32"))]
fn decode_aisdk_event(encoded: &str) -> Option<String> {
    // aisdk uses Rust Debug, not JSON, for the outer string. In particular,
    // invisible characters and combining marks can appear as \u{...}.
    if let Ok(data) = serde_json::from_str::<String>(encoded) {
        return Some(data);
    }
    let mut rest = encoded.strip_prefix('"')?.strip_suffix('"')?;
    let mut data = String::with_capacity(rest.len());
    while let Some((plain, escaped)) = rest.split_once('\\') {
        data.push_str(plain);
        let mut chars = escaped.chars();
        let escape = chars.next()?;
        rest = chars.as_str();
        data.push(match escape {
            '"' | '\\' => escape,
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'u' => {
                let (hex, tail) = rest.strip_prefix('{')?.split_once('}')?;
                rest = tail;
                char::from_u32(u32::from_str_radix(hex, 16).ok()?)?
            }
            _ => return None,
        });
    }
    data.push_str(rest);
    (format!("{data:?}") == encoded).then_some(data)
}

#[cfg(not(target_arch = "wasm32"))]
fn is_responses_stream_metadata(request_url: &str, message: &str) -> bool {
    if !request_url.ends_with("/responses") {
        return false;
    }
    let Some(encoded) =
        message.strip_prefix("NotSupported(").and_then(|value| value.strip_suffix(')'))
    else {
        return false;
    };
    let Some(data) = decode_aisdk_event(encoded) else {
        return false;
    };
    let Ok(event) = serde_json::from_str::<Value>(&data) else {
        return false;
    };
    match event["type"].as_str() {
        Some("response.created" | "response.in_progress") => {
            event["response"]["id"].is_string() && event["response"]["status"] == "in_progress"
        }
        Some("response.content_part.added" | "response.content_part.done") => {
            event["item_id"].is_string()
                && event["output_index"].is_u64()
                && event["content_index"].is_u64()
                && event["part"]["type"] == "output_text"
        }
        Some("response.metadata") => {
            event["response_id"].as_str().is_some_and(|id| !id.is_empty())
                && event["sequence_number"].is_u64()
                && event["metadata"].is_object()
                && event["error"].is_null()
        }
        Some("response.reasoning_summary_part.added" | "response.reasoning_summary_part.done") => {
            event["item_id"].is_string()
                && event["output_index"].is_u64()
                && event["summary_index"].is_u64()
                && event["part"]["type"] == "summary_text"
        }
        _ => false,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn alibaba_chat_usage(request_url: &str) -> bool {
    reqwest::Url::parse(request_url).is_ok_and(|url| {
        url.scheme() == "https"
            && url.path() == "/compatible-mode/v1/chat/completions"
            && matches!(
                url.host_str(),
                Some(
                    "dashscope.aliyuncs.com"
                        | "dashscope-intl.aliyuncs.com"
                        | "token-plan.cn-beijing.maas.aliyuncs.com"
                        | "token-plan.ap-southeast-1.maas.aliyuncs.com"
                )
            )
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn ledger_tokens(usage: &aisdk::core::language_model::Usage, request_url: &str) -> UsageTokens {
    let anthropic = request_url.ends_with("/messages");
    let openai = request_url.ends_with("/responses") || request_url.ends_with("/chat/completions");
    UsageTokens {
        input: usage.input_tokens.map(|count| count as u64),
        output: usage.output_tokens.map(|count| count as u64),
        reasoning: usage.reasoning_tokens.map(|count| count as u64),
        cache_read: usage.cached_tokens.filter(|_| !anthropic).map(|count| count as u64),
        cache_creation: None,
        cache_creation_1h: None,
        input_semantics: if anthropic {
            UsageInputSemantics::Fresh
        } else if openai {
            UsageInputSemantics::Total
        } else {
            UsageInputSemantics::Unknown
        },
        reasoning_semantics: if openai {
            UsageReasoningSemantics::IncludedInOutput
        } else {
            UsageReasoningSemantics::Unknown
        },
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[expect(clippy::too_many_arguments, reason = "Keep the existing request forwarding interface")]
pub async fn do_stream_request_aisdk_with_model<
    M: aisdk::core::language_model::LanguageModel + ToolCallSupport,
>(
    host: &dyn super::host::Host,
    provider_id: String,
    model: M,
    request_url: String,
    enforce_strict_tool_schema: bool,
    native_tool_search: bool,
    mut messages: Vec<aisdk::core::Message>,
    wire_messages: Option<Value>,
    tools: &HashMap<String, tools::ToolSpec>,
    temperature: Option<f64>,
    top_p: Option<f64>,
    max_output_tokens: Option<u64>,
    merged_options: &Value,
    retries: u64,
    abort: Option<&tokio::sync::watch::Receiver<bool>>,
    on_event: &mut (dyn FnMut(StreamEvent) + Send),
) -> Result<(), Error> {
    let model_name = model.name();
    let mut native_usage = host.begin_usage(&provider_id, &model_name);
    let alibaba_chat = alibaba_chat_usage(&request_url);
    let result = async {
        let guarded = host.authorize_model_request(&model_name).await.map_err(|_| {
            Error::Api(message_types::AssistantError::APIError {
                message: "model request denied by execution hook".into(),
                status_code: None,
                is_retryable: false,
                response_headers: None,
                response_body: None,
                metadata: None,
            })
        })?;
        if native_tool_search {
            for message in &mut messages {
                if let aisdk::core::Message::Assistant(assistant) = message
                    && let AiContent::ToolCall(call) = &mut assistant.content
                    && let Some(spec) = tools.values().find(|spec| spec.id == call.tool.name)
                {
                    call.tool.name = spec.identity.name.clone();
                    call.tool.namespace = spec.identity.namespace.clone();
                }
            }
        }
        let mut builder = LanguageModelRequest::<M>::builder().model(model).messages(messages);

        builder.max_retries =
            Some(if guarded { 0 } else { retries.min(u64::from(u32::MAX)) as u32 });

        let mut request_body = Map::new();
        if host.uses_codex_responses() {
            let definitions =
                super::convert::responses_request_tools(tools, false, native_tool_search)?;
            if !definitions.is_empty() {
                request_body.insert("tools".into(), serde_json::json!(definitions));
            }
        } else if native_tool_search {
            builder.native_tools =
                Some(super::convert::native_request_tools(tools, enforce_strict_tool_schema)?);
        } else if !tools.is_empty() {
            let mut keys = tools.keys().cloned().collect::<Vec<_>>();
            keys.sort();

            for k in keys {
                let Some(spec) = tools.get(&k) else { continue };
                if !spec.exposure.is_direct() && !spec.exposure.is_deferred() {
                    continue;
                }

                let input_schema = (*cached_tool_schema(
                    &spec.id,
                    &spec.input_schema,
                    enforce_strict_tool_schema,
                    false,
                )?)
                .clone();

                let tool = AiTool {
                    name: spec.id.to_string(),
                    description: spec.description.to_string(),
                    input_schema,
                    execute: AiToolExecute::from_sync(|_, _| Ok(String::new())),
                };
                builder = builder.with_tool(tool);
            }
        }

        if let Some(t) = temperature {
            let t = t.clamp(0.0, 1.0);
            builder.temperature = Some((t * 100.0).round() as u32);
        }

        if let Some(p) = top_p {
            let p = p.clamp(0.0, 1.0);
            builder.top_p = Some((p * 100.0).round() as u32);
        }

        if let Some(m) = max_output_tokens {
            builder.max_output_tokens = Some(m.min(u64::from(u32::MAX)) as u32);
        }

        if let Some(messages) = wire_messages {
            request_body.insert("messages".into(), messages);
        }
        let chat_completions = request_url.ends_with("/chat/completions");
        if chat_completions {
            let include_usage = merged_options
                .pointer("/stream_options/include_usage")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            request_body.insert(
                "stream_options".into(),
                serde_json::json!({ "include_usage": include_usage }),
            );
        }

        if let Some(obj) = merged_options.as_object() {
            if let Some(v) = obj.get("presence_penalty").and_then(Value::as_f64) {
                builder.presence_penalty = Some(v as f32);
            }

            if let Some(v) = obj.get("frequency_penalty").and_then(Value::as_f64) {
                builder.frequency_penalty = Some(v as f32);
            }

            if let Some(v) = obj.get("seed").and_then(Value::as_u64) {
                builder.seed = Some(v.min(u64::from(u32::MAX)) as u32);
            }

            if let Some(v) = obj.get("top_k").and_then(Value::as_u64) {
                builder.top_k = Some(v.min(u64::from(u32::MAX)) as u32);
            }

            let (reasoning_effort, reasoning_body) = super::reasoning::reasoning_request_config(
                &provider_id,
                &request_url,
                &model_name,
                obj,
            )
            .map_err(|error| {
                Error::Api(super::error::assistant_error_from_aisdk(&provider_id, error))
            })?;
            if host.forwards_reasoning_effort() {
                if let Some(effort) = reasoning_effort {
                    request_body.insert("reasoning_effort".into(), effort.as_str().into());
                }
            } else {
                request_body.extend(reasoning_body);
                builder.reasoning_effort = reasoning_effort;
            }

            if let Some(v) = obj.get("stop_sequences") {
                if let Some(seq) = stop_sequences_from_value(v) {
                    builder.stop_sequences = Some(seq);
                }
            } else if let Some(v) = obj.get("stop")
                && let Some(seq) = stop_sequences_from_value(v)
            {
                builder.stop_sequences = Some(seq);
            }
        }
        if !request_body.is_empty() {
            builder = builder.body(Value::Object(request_body));
        }

        let req = builder.build();

        let mut options = std::ops::Deref::deref(&req).clone();
        let raw_chat_tokens = if native_usage.is_some() && chat_completions {
            let latest = std::sync::Arc::new(parking_lot::Mutex::new(None));
            let observation = latest.clone();
            options.observe_chat_usage(move |usage| {
                if let Some(mut tokens) = agent_usage::native::chat_tokens(usage) {
                    if alibaba_chat && tokens.input.is_some() {
                        tokens.cache_creation.get_or_insert(0);
                    }
                    *observation.lock() = Some(tokens);
                }
            });
            Some(latest)
        } else {
            None
        };

        let mut model = req.model;

        LOGGER.clone_logger().tag("providerID", &provider_id).debug(
            "aisdk.stream.start",
            Some({
                let mut m = serde_json::Map::new();
                m.insert("requestURL".to_string(), Value::String(request_url.clone()));
                m
            }),
        );

        let via_session_relay = host.relay_token().is_some();
        let mut stream = model.stream_text(options).await.map_err(|e| {
            let assistant_error = assistant_error_from_stream(&provider_id, e, via_session_relay);
            LOGGER.clone_logger().tag("providerID", &provider_id).error(
                "aisdk.stream.open_failed",
                Some({
                    let mut m = aisdk_assistant_error_log_fields(&assistant_error);
                    m.insert("requestURL".to_string(), Value::String(request_url.clone()));
                    m
                }),
            );
            Error::Api(assistant_error)
        })?;

        let mut tool_calls: Vec<ToolCall> = Vec::new();
        let mut call_collector = super::native_call_collector::NativeCallCollector::default();
        let tool_call_request_namespace = uuid::Uuid::new_v4().simple().to_string();
        let mut last_usage: Option<aisdk::core::language_model::Usage> = None;
        let mut saw_text = false;
        let mut saw_reasoning = false;

        loop {
            if should_abort(abort) {
                return Err(Error::Aborted);
            }

            let next = if let Some(rx) = abort {
                let mut rx = rx.clone();
                tokio::select! {
                    _ = rx.changed() => {
                        return Err(Error::Aborted);
                    }
                    item = stream.next() => item,
                }
            } else {
                stream.next().await
            };

            let Some(item) = next else { break };

            let chunks = match item {
                Ok(chunks) => chunks,
                Err(e) => {
                    let assistant_error =
                        assistant_error_from_stream(&provider_id, e, via_session_relay);
                    LOGGER.clone_logger().tag("providerID", &provider_id).error(
                        "aisdk.stream.read_failed",
                        Some({
                            let mut m = aisdk_assistant_error_log_fields(&assistant_error);
                            m.insert("requestURL".to_string(), Value::String(request_url.clone()));
                            m
                        }),
                    );
                    return Err(Error::Api(assistant_error));
                }
            };

            for chunk in chunks {
                match chunk {
                    AiStreamChunk::Delta(delta) => match delta {
                        LanguageModelStreamChunkType::TextStart
                        | LanguageModelStreamChunkType::TextEnd
                        | LanguageModelStreamChunkType::ReasoningStart
                        | LanguageModelStreamChunkType::ReasoningEnd => {}

                        LanguageModelStreamChunkType::TextDelta(text) => {
                            if !text.is_empty() {
                                saw_text = true;
                                if let Some(request) = native_usage.as_mut() {
                                    request.observe_text();
                                }
                                on_event(StreamEvent::Delta(text));
                            }
                        }

                        LanguageModelStreamChunkType::ReasoningDelta(text) => {
                            if !text.is_empty() {
                                saw_reasoning = true;
                                on_event(StreamEvent::ReasoningDelta(text));
                            }
                        }

                        LanguageModelStreamChunkType::ToolCallStart(_)
                        | LanguageModelStreamChunkType::ToolCallDelta { .. }
                        | LanguageModelStreamChunkType::ToolCallEnd(_) => {}

                        LanguageModelStreamChunkType::ToolCallAvailable(info) => {
                            let call_id =
                                normalize_tool_call_id(&info.tool.id, &tool_call_request_namespace);
                            if let Some(call) = call_collector.record(ToolCall {
                                kind: Default::default(),
                                namespace: info.tool.namespace.clone(),
                                id: call_id,
                                name: if native_tool_search {
                                    super::convert::native_tool_id(
                                        tools,
                                        info.tool.namespace.as_deref(),
                                        &info.tool.name,
                                    )?
                                } else {
                                    info.tool.name.clone()
                                },
                                arguments: serde_json::to_string(&info.input)
                                    .unwrap_or_else(|_| "{}".to_string()),
                            })? {
                                tool_calls.push(call);
                            }
                        }

                        LanguageModelStreamChunkType::Failed(msg) => {
                            let assistant_error = aisdk_stream_chunk_error("failed", msg);
                            LOGGER.clone_logger().tag("providerID", &provider_id).error(
                                "aisdk.stream.chunk_failed",
                                Some({
                                    let mut m = aisdk_assistant_error_log_fields(&assistant_error);
                                    m.insert(
                                        "requestURL".to_string(),
                                        Value::String(request_url.clone()),
                                    );
                                    m
                                }),
                            );
                            return Err(Error::Api(assistant_error));
                        }
                        LanguageModelStreamChunkType::Incomplete(msg) => {
                            let assistant_error = aisdk_stream_chunk_error("incomplete", msg);
                            LOGGER.clone_logger().tag("providerID", &provider_id).error(
                                "aisdk.stream.chunk_incomplete",
                                Some({
                                    let mut m = aisdk_assistant_error_log_fields(&assistant_error);
                                    m.insert(
                                        "requestURL".to_string(),
                                        Value::String(request_url.clone()),
                                    );
                                    m
                                }),
                            );
                            return Err(Error::Api(assistant_error));
                        }
                        LanguageModelStreamChunkType::NotSupported(msg) => {
                            if is_responses_stream_metadata(&request_url, &msg) {
                                continue;
                            }
                            let assistant_error = aisdk_stream_chunk_error("not_supported", msg);
                            LOGGER.clone_logger().tag("providerID", &provider_id).error(
                                "aisdk.stream.chunk_not_supported",
                                Some({
                                    let mut m = aisdk_assistant_error_log_fields(&assistant_error);
                                    m.insert(
                                        "requestURL".to_string(),
                                        Value::String(request_url.clone()),
                                    );
                                    m
                                }),
                            );
                            return Err(Error::Api(assistant_error));
                        }
                    },

                    AiStreamChunk::Done(msg) => {
                        if let Some(u) = msg.usage.as_ref() {
                            last_usage = Some(u.to_owned());
                        }

                        match msg.content {
                            AiContent::ToolCall(info) => {
                                let call_id = normalize_tool_call_id(
                                    &info.tool.id,
                                    &tool_call_request_namespace,
                                );
                                if let Some(call) = call_collector.record(ToolCall {
                                    kind: Default::default(),
                                    namespace: info.tool.namespace.clone(),
                                    id: call_id,
                                    name: if native_tool_search {
                                        super::convert::native_tool_id(
                                            tools,
                                            info.tool.namespace.as_deref(),
                                            &info.tool.name,
                                        )?
                                    } else {
                                        info.tool.name.clone()
                                    },
                                    arguments: serde_json::to_string(&info.input)
                                        .unwrap_or_else(|_| "{}".to_string()),
                                })? {
                                    tool_calls.push(call);
                                }
                            }
                            AiContent::ToolSearchCall(call) => {
                                let authorized = native_tool_search
                                    && tools.values().any(|spec| {
                                        spec.id == "tool_search" && spec.exposure.is_direct()
                                    });
                                if let Some(call) = call_collector.search(call, authorized)? {
                                    tool_calls.push(call);
                                }
                            }

                            AiContent::Text(text) => {
                                if !saw_text && !text.is_empty() {
                                    saw_text = true;
                                    if let Some(request) = native_usage.as_mut() {
                                        request.observe_text();
                                    }
                                    on_event(StreamEvent::Delta(text));
                                }
                            }

                            AiContent::Reasoning { content, .. }
                                if !saw_reasoning && !content.is_empty() =>
                            {
                                saw_reasoning = true;
                                on_event(StreamEvent::ReasoningDelta(content));
                            }

                            _ => {}
                        }
                    }
                }
            }
        }

        let has_tool_calls = !tool_calls.is_empty();
        if has_tool_calls {
            on_event(StreamEvent::ToolCalls(tool_calls));
        }

        let usage = last_usage.as_ref().map(token_usage_from_aisdk_usage).unwrap_or_default();

        let finish_reason =
            if has_tool_calls { Some("tool_calls".to_string()) } else { Some("stop".to_string()) };

        if let Some(request) = native_usage.as_mut() {
            let tokens = raw_chat_tokens
                .and_then(|latest| latest.lock().take())
                .or_else(|| last_usage.as_ref().map(|usage| ledger_tokens(usage, &request_url)));
            let text_tokens = tokens.as_ref().and_then(|tokens| {
                if has_tool_calls
                    || tokens.reasoning_semantics != UsageReasoningSemantics::IncludedInOutput
                {
                    return None;
                }
                let reasoning =
                    tokens.reasoning.or_else(|| (alibaba_chat && !saw_reasoning).then_some(0))?;
                tokens.output?.checked_sub(reasoning)
            });
            request.complete_stream(tokens, text_tokens);
        }
        on_event(StreamEvent::Done { finish_reason, usage });

        Ok(())
    }
    .await;
    if result.is_err()
        && !matches!(&result, Err(Error::Aborted))
        && let Some(request) = native_usage.as_mut()
    {
        request.fail();
    }
    result
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "stream_chunk_tests.rs"]
mod stream_chunk_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "stream_failure_tests.rs"]
mod stream_failure_tests;
