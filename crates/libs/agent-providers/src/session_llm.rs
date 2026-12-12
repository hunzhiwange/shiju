#[cfg(not(target_arch = "wasm32"))]
use agent_multimodal::DISABLE_OCR_OPTION;
use model_types::{
    ChatMessage, ChatRequest, ChatResponse, Provider, ProviderCapabilities, StreamChunk,
    StreamOptions, TokenUsage, ToolsPayload,
};
use async_trait::async_trait;
use futures_util::{StreamExt, stream};

#[cfg(not(target_arch = "wasm32"))]
#[path = "session_llm_output.rs"]
mod output;

#[derive(Default)]
pub struct SessionLlmProvider {
    support_vision: bool,
}

impl SessionLlmProvider {
    pub fn new() -> Self {
        Self { support_vision: false }
    }

    pub fn with_options(options: &crate::ProviderRuntimeOptions) -> Self {
        Self { support_vision: options.model_support_vision.unwrap_or(true) }
    }

    pub fn with_vision(support_vision: bool) -> Self {
        Self { support_vision }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn gateway_endpoint() -> gateway_endpoint::GatewayEndpoint {
        let config = agent_config::runtime::get_blocking();
        gateway_endpoint::GatewayEndpoint::new(config.gateway.host, config.gateway.port)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn build_messages(system_prompt: Option<&str>, message: &str) -> Vec<serde_json::Value> {
        let mut messages = Vec::new();
        if let Some(sys) = system_prompt
            && !sys.trim().is_empty() {
                messages.push(serde_json::json!({"role":"system","content": sys}));
            }
        messages.push(serde_json::json!({"role":"user","content": message}));
        messages
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn build_history_messages(messages: &[ChatMessage]) -> Vec<serde_json::Value> {
        messages
            .iter()
            .filter_map(|message| match message.role.as_str() {
                "system" | "developer" | "user" | "assistant" | "native" => {
                    Some(serde_json::json!({"role": message.role, "content": message.content}))
                }
                "tool" => {
                    Some(serde_json::json!({"role": "tool", "content": message.content}))
                }
                other => {
                    tracing::warn!(role = %other, "session llm provider skipped unsupported history role");
                    None
                }
            })
            .collect()
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    fn extract_system_and_last_user(messages: &[ChatMessage]) -> (Option<&str>, &str) {
        let system = messages.iter().find(|m| m.role == "system").map(|m| m.content.as_str());
        let last_user =
            messages.iter().rfind(|m| m.role == "user").map(|m| m.content.as_str()).unwrap_or("");
        (system, last_user)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn parse_usage(value: Option<&serde_json::Value>) -> Option<TokenUsage> {
        let usage: gateway_chat_stream::GatewayChatUsage =
            serde_json::from_value(value?.clone()).ok()?;

        Some(TokenUsage {
            input_tokens: u64::try_from(usage.input_tokens).ok(),
            output_tokens: u64::try_from(usage.output_tokens).ok(),
            cached_tokens: u64::try_from(usage.cached_tokens).ok(),
            reasoning_tokens: u64::try_from(usage.reasoning_tokens).ok(),
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn is_tool_lifecycle_event(event: &gateway_chat_stream::GatewayChatStreamEvent) -> bool {
        matches!(
            event,
            gateway_chat_stream::GatewayChatStreamEvent::Other(payload)
                if payload.get("type").and_then(serde_json::Value::as_str) == Some("chat.tool")
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn gateway_chat_request(
        messages: Vec<serde_json::Value>,
        model: &str,
    ) -> gateway_chat_stream::GatewayChatStreamRequest {
        gateway_chat_stream::GatewayChatStreamRequest {
            acp_model_source: vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel,
            session_id: None,
            messages,
            system: None,
            model: Some(model.to_string()),
            reasoning_effort: None,
            agent: None,
            allowed_tools: None,
            acp_allowed_tools: None,
            options: Some(serde_json::json!({
                "disable_tools": true,
                (DISABLE_OCR_OPTION): true,
            })),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn stream_gateway_chat_blocking(
        messages: Vec<serde_json::Value>,
        model: &str,
    ) -> anyhow::Result<ChatResponse> {
        let endpoint = Self::gateway_endpoint();
        let mut output = String::new();
        let mut projection = output::GatewayOutput::default();
        let mut stream_error = None;
        let mut usage = None;
        let mut calls = output::GatewayToolCalls::default();

        gateway_chat_stream::stream_chat_blocking(
            &endpoint,
            None,
            &Self::gateway_chat_request(messages, model),
            |event| {
                match event {
                    gateway_chat_stream::GatewayChatStreamEvent::Delta(delta) => {
                        output.push_str(&projection.push(&delta))
                    }
                    gateway_chat_stream::GatewayChatStreamEvent::Done {
                        usage: done_usage, ..
                    } => {
                        usage = Self::parse_usage(done_usage.as_ref());
                        return false;
                    }
                    gateway_chat_stream::GatewayChatStreamEvent::Error(error) => {
                        stream_error = Some(error);
                        return false;
                    }
                    event @ gateway_chat_stream::GatewayChatStreamEvent::Other(_) => {
                        if let gateway_chat_stream::GatewayChatStreamEvent::Other(payload) = &event
                            && let Err(error) = calls.push(payload)
                        {
                            stream_error = Some(error.to_string());
                            return false;
                        }
                        if Self::is_tool_lifecycle_event(&event) {
                            output.clear();
                            calls = output::GatewayToolCalls::default();
                            projection = output::GatewayOutput::default();
                        }
                    }
                }
                true
            },
        )
        .map_err(anyhow::Error::msg)?;

        if let Some(error) = stream_error {
            anyhow::bail!(error);
        }

        let (tail, reasoning_content) = projection.finish().map_err(anyhow::Error::msg)?;
        output.push_str(&tail);
        Ok(ChatResponse {
            text: Some(output),
            tool_calls: calls.finish(),
            usage,
            reasoning_content,
        })
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Provider for SessionLlmProvider {
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            native_tool_search: false,
            native_tool_calling: false,
            vision: self.support_vision,
        }
    }

    async fn chat_with_system(
        &self,
        system_prompt: Option<&str>,
        message: &str,
        model: &str,
        _temperature: f64,
    ) -> anyhow::Result<String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let messages = Self::build_messages(system_prompt, message);
            let model = model.to_string();
            let response = tokio::task::spawn_blocking(move || {
                Self::stream_gateway_chat_blocking(messages, &model)
            })
            .await
            .map_err(|error| anyhow::anyhow!("gateway chat task failed: {error}"))??;
            return Ok(response.text.unwrap_or_default());
        }

        #[cfg(target_arch = "wasm32")]
        anyhow::bail!("SessionLlmProvider requires gateway streaming on non-wasm targets")
    }

    async fn chat(
        &self,
        request: ChatRequest<'_>,
        model: &str,
        _temperature: f64,
    ) -> anyhow::Result<ChatResponse> {
        let messages = if let Some(tools) = request.tools {
            if !tools.is_empty() && !self.supports_native_tools() {
                let tool_instructions = match self.convert_tools(tools) {
                    ToolsPayload::PromptGuided { instructions } => instructions,
                    payload => {
                        anyhow::bail!(
                            "Provider returned non-prompt-guided tools payload ({payload:?}) while supports_native_tools() is false"
                        )
                    }
                };
                let mut modified_messages = request.messages.to_vec();
                if let Some(system_message) =
                    modified_messages.iter_mut().find(|m| m.role == "system")
                {
                    if !system_message.content.is_empty() {
                        system_message.content.push_str("\n\n");
                    }
                    system_message.content.push_str(&tool_instructions);
                } else {
                    modified_messages.insert(0, ChatMessage::system(tool_instructions));
                }
                modified_messages
            } else {
                request.messages.to_vec()
            }
        } else {
            request.messages.to_vec()
        };

        #[cfg(not(target_arch = "wasm32"))]
        {
            let history_messages = Self::build_history_messages(&messages);
            let model = model.to_string();
            let response = tokio::task::spawn_blocking(move || {
                Self::stream_gateway_chat_blocking(history_messages, &model)
            })
            .await
            .map_err(|error| anyhow::anyhow!("gateway chat task failed: {error}"))??;
            return Ok(response);
        }

        #[cfg(target_arch = "wasm32")]
        {
            let text = self.chat_with_history(&messages, model, temperature).await?;
            Ok(ChatResponse {
                text: Some(text),
                tool_calls: Vec::new(),
                usage: None,
                reasoning_content: None,
            })
        }
    }

    fn supports_streaming(&self) -> bool {
        true
    }

    async fn chat_with_history(
        &self,
        messages: &[ChatMessage],
        model: &str,
        _temperature: f64,
    ) -> anyhow::Result<String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let response =
                Self::stream_gateway_chat_blocking(Self::build_history_messages(messages), model)?;
            return Ok(response.text.unwrap_or_default());
        }

        #[cfg(target_arch = "wasm32")]
        {
            let (system, last_user) = Self::extract_system_and_last_user(messages);
            self.chat_with_system(system, last_user, model, temperature).await
        }
    }

    fn stream_chat_with_system(
        &self,
        system_prompt: Option<&str>,
        message: &str,
        model: &str,
        _temperature: f64,
        options: StreamOptions,
    ) -> stream::BoxStream<'static, model_types::StreamResult<StreamChunk>>
    {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let endpoint = Self::gateway_endpoint();
            let model = model.to_string();
            let messages = Self::build_messages(system_prompt, message);

            let enable_count = options.count_tokens;
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            std::thread::spawn(move || {
                let mut projection = output::GatewayOutput::default();
                let result = gateway_chat_stream::stream_chat_blocking(
                    &endpoint,
                    None,
                    &Self::gateway_chat_request(messages, &model),
                    |event| {
                        match event {
                            gateway_chat_stream::GatewayChatStreamEvent::Delta(delta) => {
                                let delta = projection.push(&delta);
                                if delta.is_empty() {
                                    return true;
                                }
                                let chunk = if enable_count {
                                    StreamChunk::delta(delta).with_token_estimate()
                                } else {
                                    StreamChunk::delta(delta)
                                };
                                let _ = tx.send(Ok(chunk));
                            }
                            gateway_chat_stream::GatewayChatStreamEvent::Done { .. } => {
                                match projection.finish() {
                                    Ok((tail, _)) => {
                                        if !tail.is_empty() {
                                            let chunk = if enable_count {
                                                StreamChunk::delta(tail).with_token_estimate()
                                            } else {
                                                StreamChunk::delta(tail)
                                            };
                                            let _ = tx.send(Ok(chunk));
                                        }
                                        let _ = tx.send(Ok(StreamChunk::final_chunk()));
                                    }
                                    Err(error) => {
                                        let _ = tx
                                            .send(Err(model_types::StreamError::Provider(error)));
                                    }
                                }
                                return false;
                            }
                            gateway_chat_stream::GatewayChatStreamEvent::Error(error) => {
                                let _ = tx.send(Err(model_types::StreamError::Provider(error)));
                                return false;
                            }
                            gateway_chat_stream::GatewayChatStreamEvent::Other(_) => {}
                        }
                        true
                    },
                );

                if let Err(err) = result {
                    let _ = tx.send(Err(model_types::StreamError::Provider(err)));
                }
            });

            let s = tokio_stream::wrappers::UnboundedReceiverStream::new(rx);
            s.boxed()
        }

        #[cfg(target_arch = "wasm32")]
        {
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            let _ = tx.send(StreamChunk::error(
                "SessionLlmProvider requires gateway streaming on non-wasm targets",
            ));
            let s = tokio_stream::wrappers::UnboundedReceiverStream::new(rx).map(Ok);
            s.boxed()
        }
    }

    fn stream_chat_with_history(
        &self,
        messages: &[ChatMessage],
        model: &str,
        _temperature: f64,
        options: StreamOptions,
    ) -> stream::BoxStream<'static, model_types::StreamResult<StreamChunk>>
    {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let endpoint = Self::gateway_endpoint();
            let model = model.to_string();
            let messages = Self::build_history_messages(messages);
            let enable_count = options.count_tokens;
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();

            std::thread::spawn(move || {
                let mut projection = output::GatewayOutput::default();
                let result = gateway_chat_stream::stream_chat_blocking(
                    &endpoint,
                    None,
                    &Self::gateway_chat_request(messages, &model),
                    |event| {
                        match event {
                            gateway_chat_stream::GatewayChatStreamEvent::Delta(delta) => {
                                let delta = projection.push(&delta);
                                if delta.is_empty() {
                                    return true;
                                }
                                let chunk = if enable_count {
                                    StreamChunk::delta(delta).with_token_estimate()
                                } else {
                                    StreamChunk::delta(delta)
                                };
                                let _ = tx.send(Ok(chunk));
                            }
                            gateway_chat_stream::GatewayChatStreamEvent::Done { .. } => {
                                match projection.finish() {
                                    Ok((tail, _)) => {
                                        if !tail.is_empty() {
                                            let chunk = if enable_count {
                                                StreamChunk::delta(tail).with_token_estimate()
                                            } else {
                                                StreamChunk::delta(tail)
                                            };
                                            let _ = tx.send(Ok(chunk));
                                        }
                                        let _ = tx.send(Ok(StreamChunk::final_chunk()));
                                    }
                                    Err(error) => {
                                        let _ = tx
                                            .send(Err(model_types::StreamError::Provider(error)));
                                    }
                                }
                                return false;
                            }
                            gateway_chat_stream::GatewayChatStreamEvent::Error(error) => {
                                let _ = tx.send(Err(model_types::StreamError::Provider(error)));
                                return false;
                            }
                            gateway_chat_stream::GatewayChatStreamEvent::Other(_) => {}
                        }
                        true
                    },
                );

                if let Err(err) = result {
                    let _ = tx.send(Err(model_types::StreamError::Provider(err)));
                }
            });

            let s = tokio_stream::wrappers::UnboundedReceiverStream::new(rx);
            s.boxed()
        }

        #[cfg(target_arch = "wasm32")]
        {
            let (system, last_user) = Self::extract_system_and_last_user(messages);
            self.stream_chat_with_system(system, last_user, model, temperature, options)
        }
    }
}

#[cfg(test)]
#[path = "session_llm_tests.rs"]
mod session_llm_tests;
