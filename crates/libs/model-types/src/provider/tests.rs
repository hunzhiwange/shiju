use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    struct CapabilityMockProvider;

    #[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
    #[cfg_attr(not(target_arch = "wasm32"), async_trait)]
    impl Provider for CapabilityMockProvider {
        fn capabilities(&self) -> ProviderCapabilities {
            ProviderCapabilities {
                native_tool_search: false,
                native_tool_calling: true,
                vision: true,
            }
        }

        async fn chat_with_system(
            &self,
            _system_prompt: Option<&str>,
            _message: &str,
            _model: &str,
            _temperature: f64,
        ) -> anyhow::Result<String> {
            Ok("ok".into())
        }
    }

    #[test]
    fn chat_message_constructors() {
        let sys = ChatMessage::system("Be helpful");
        assert_eq!(sys.role, "system");
        assert_eq!(sys.content, "Be helpful");

        let user = ChatMessage::user("Hello");
        assert_eq!(user.role, "user");

        let asst = ChatMessage::assistant("Hi there");
        assert_eq!(asst.role, "assistant");

        let tool = ChatMessage::tool("{}");
        assert_eq!(tool.role, "tool");
    }

    #[test]
    fn chat_response_helpers() {
        let empty =
            ChatResponse { text: None, tool_calls: vec![], usage: None, reasoning_content: None };
        assert!(!empty.has_tool_calls());
        assert_eq!(empty.text_or_empty(), "");

        let with_tools = ChatResponse {
            text: Some("Let me check".into()),
            tool_calls: vec![ToolCall {
                kind: Default::default(),
                namespace: None,
                id: "1".into(),
                name: "shell".into(),
                arguments: "{}".into(),
            }],
            usage: None,
            reasoning_content: None,
        };
        assert!(with_tools.has_tool_calls());
        assert_eq!(with_tools.text_or_empty(), "Let me check");
    }

    #[test]
    fn token_usage_default_is_none() {
        let usage = TokenUsage::default();
        assert!(usage.input_tokens.is_none());
        assert!(usage.output_tokens.is_none());
        assert!(usage.cached_tokens.is_none());
        assert!(usage.reasoning_tokens.is_none());
    }

    #[test]
    fn chat_response_with_usage() {
        let resp = ChatResponse {
            text: Some("Hello".into()),
            tool_calls: vec![],
            usage: Some(TokenUsage {
                input_tokens: Some(100),
                output_tokens: Some(50),
                cached_tokens: Some(10),
                reasoning_tokens: Some(5),
            }),
            reasoning_content: None,
        };
        assert_eq!(resp.usage.as_ref().unwrap().input_tokens, Some(100));
        assert_eq!(resp.usage.as_ref().unwrap().output_tokens, Some(50));
        assert_eq!(resp.usage.as_ref().unwrap().cached_tokens, Some(10));
        assert_eq!(resp.usage.as_ref().unwrap().reasoning_tokens, Some(5));
    }

    #[test]
    fn tool_call_serialization() {
        let tc = ToolCall {
            kind: Default::default(),
            namespace: None,
            id: "call_123".into(),
            name: "file_read".into(),
            arguments: r#"{"path":"test.txt"}"#.into(),
        };
        let json = serde_json::to_string(&tc).unwrap();
        assert!(json.contains("call_123"));
        assert!(json.contains("file_read"));
    }

    #[test]
    fn conversation_message_variants() {
        let chat = ConversationMessage::Chat(ChatMessage::user("hi"));
        let json = serde_json::to_string(&chat).unwrap();
        assert!(json.contains("\"type\":\"Chat\""));

        let tool_result = ConversationMessage::ToolResults(vec![ToolResultMessage {
            tool_call_id: "1".into(),
            content: "done".into(),
        }]);
        let json = serde_json::to_string(&tool_result).unwrap();
        assert!(json.contains("\"type\":\"ToolResults\""));
    }

    #[test]
    fn provider_capabilities_default() {
        let caps = ProviderCapabilities::default();
        assert!(!caps.native_tool_calling);
        assert!(!caps.vision);
    }

    #[test]
    fn provider_capabilities_equality() {
        let caps1 = ProviderCapabilities {
            native_tool_search: false,
            native_tool_calling: true,
            vision: false,
        };
        let caps2 = ProviderCapabilities {
            native_tool_search: false,
            native_tool_calling: true,
            vision: false,
        };
        let caps3 = ProviderCapabilities {
            native_tool_search: false,
            native_tool_calling: false,
            vision: false,
        };

        assert_eq!(caps1, caps2);
        assert_ne!(caps1, caps3);
    }

    #[test]
    fn supports_native_tools_reflects_capabilities_default_mapping() {
        let provider = CapabilityMockProvider;
        assert!(provider.supports_native_tools());
    }

    #[test]
    fn supports_vision_reflects_capabilities_default_mapping() {
        let provider = CapabilityMockProvider;
        assert!(provider.supports_vision());
    }

    #[test]
    fn tools_payload_variants() {
        let gemini = ToolsPayload::Gemini {
            function_declarations: vec![serde_json::json!({"name": "test"})],
        };
        assert!(matches!(gemini, ToolsPayload::Gemini { .. }));

        let anthropic =
            ToolsPayload::Anthropic { tools: vec![serde_json::json!({"name": "test"})] };
        assert!(matches!(anthropic, ToolsPayload::Anthropic { .. }));

        let openai = ToolsPayload::OpenAI { tools: vec![serde_json::json!({"type": "function"})] };
        assert!(matches!(openai, ToolsPayload::OpenAI { .. }));

        let prompt_guided = ToolsPayload::PromptGuided { instructions: "Use tools...".to_string() };
        assert!(matches!(prompt_guided, ToolsPayload::PromptGuided { .. }));
    }

    #[test]
    fn build_tool_instructions_text_format() {
        let tools = vec![
            ToolSpec::new(
                "shell",
                "Execute commands",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "command": {"type": "string"}
                    }
                }),
            ),
            ToolSpec::new(
                "file_read",
                "Read files",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "path": {"type": "string"}
                    }
                }),
            ),
        ];

        let instructions = build_tool_instructions_text(&tools);

        assert!(instructions.contains("Tool Use Protocol"));
        assert!(instructions.contains("<tool_call>"));
        assert!(instructions.contains("</tool_call"));

        assert!(instructions.contains("**shell**"));
        assert!(instructions.contains("Execute commands"));
        assert!(instructions.contains("**file_read**"));
        assert!(instructions.contains("Read files"));

        assert!(instructions.contains("Parameters:"));
        assert!(instructions.contains(r#""type":"object""#));
    }

    #[test]
    fn build_tool_instructions_text_empty() {
        let instructions = build_tool_instructions_text(&[]);

        assert!(instructions.contains("Tool Use Protocol"));

        assert!(instructions.contains("Available Tools"));
    }

    struct MockProvider {
        supports_native: bool,
    }

    #[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
    #[cfg_attr(not(target_arch = "wasm32"), async_trait)]
    impl Provider for MockProvider {
        fn supports_native_tools(&self) -> bool {
            self.supports_native
        }

        async fn chat_with_system(
            &self,
            _system: Option<&str>,
            _message: &str,
            _model: &str,
            _temperature: f64,
        ) -> anyhow::Result<String> {
            Ok("response".to_string())
        }
    }

    #[test]
    fn provider_convert_tools_default() {
        let provider = MockProvider { supports_native: false };

        let tools =
            vec![ToolSpec::new("test_tool", "A test tool", serde_json::json!({"type": "object"}))];

        let payload = provider.convert_tools(&tools);

        assert!(matches!(payload, ToolsPayload::PromptGuided { .. }));

        if let ToolsPayload::PromptGuided { instructions } = payload {
            assert!(instructions.contains("test_tool"));
            assert!(instructions.contains("A test tool"));
        }
    }

    #[tokio::test]
    async fn provider_chat_prompt_guided_fallback() {
        let provider = MockProvider { supports_native: false };

        let tools =
            vec![ToolSpec::new("shell", "Run commands", serde_json::json!({"type": "object"}))];

        let request = ChatRequest { messages: &[ChatMessage::user("Hello")], tools: Some(&tools) };

        let response = provider.chat(request, "model", 0.7).await.unwrap();

        assert!(response.text.is_some());
    }

    #[tokio::test]
    async fn provider_chat_without_tools() {
        let provider = MockProvider { supports_native: true };

        let request = ChatRequest { messages: &[ChatMessage::user("Hello")], tools: None };

        let response = provider.chat(request, "model", 0.7).await.unwrap();

        assert!(response.text.is_some());
    }

    struct EchoSystemProvider {
        supports_native: bool,
    }

    #[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
    #[cfg_attr(not(target_arch = "wasm32"), async_trait)]
    impl Provider for EchoSystemProvider {
        fn supports_native_tools(&self) -> bool {
            self.supports_native
        }

        async fn chat_with_system(
            &self,
            system: Option<&str>,
            _message: &str,
            _model: &str,
            _temperature: f64,
        ) -> anyhow::Result<String> {
            Ok(system.unwrap_or_default().to_string())
        }
    }

    struct CustomConvertProvider;

    #[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
    #[cfg_attr(not(target_arch = "wasm32"), async_trait)]
    impl Provider for CustomConvertProvider {
        fn supports_native_tools(&self) -> bool {
            false
        }

        fn convert_tools(&self, _tools: &[ToolSpec]) -> ToolsPayload {
            ToolsPayload::PromptGuided { instructions: "CUSTOM_TOOL_INSTRUCTIONS".to_string() }
        }

        async fn chat_with_system(
            &self,
            system: Option<&str>,
            _message: &str,
            _model: &str,
            _temperature: f64,
        ) -> anyhow::Result<String> {
            Ok(system.unwrap_or_default().to_string())
        }
    }

    struct InvalidConvertProvider;

    #[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
    #[cfg_attr(not(target_arch = "wasm32"), async_trait)]
    impl Provider for InvalidConvertProvider {
        fn supports_native_tools(&self) -> bool {
            false
        }

        fn convert_tools(&self, _tools: &[ToolSpec]) -> ToolsPayload {
            ToolsPayload::OpenAI { tools: vec![serde_json::json!({"type": "function"})] }
        }

        async fn chat_with_system(
            &self,
            _system: Option<&str>,
            _message: &str,
            _model: &str,
            _temperature: f64,
        ) -> anyhow::Result<String> {
            Ok("should_not_reach".to_string())
        }
    }

    #[tokio::test]
    async fn provider_chat_prompt_guided_preserves_existing_system_not_first() {
        let provider = EchoSystemProvider { supports_native: false };

        let tools =
            vec![ToolSpec::new("shell", "Run commands", serde_json::json!({"type": "object"}))];

        let request = ChatRequest {
            messages: &[ChatMessage::user("Hello"), ChatMessage::system("BASE_SYSTEM_PROMPT")],
            tools: Some(&tools),
        };

        let response = provider.chat(request, "model", 0.7).await.unwrap();
        let text = response.text.unwrap_or_default();

        assert!(text.contains("BASE_SYSTEM_PROMPT"));
        assert!(text.contains("Tool Use Protocol"));
    }

    #[tokio::test]
    async fn provider_chat_prompt_guided_uses_convert_tools_override() {
        let provider = CustomConvertProvider;

        let tools =
            vec![ToolSpec::new("shell", "Run commands", serde_json::json!({"type": "object"}))];

        let request = ChatRequest {
            messages: &[ChatMessage::system("BASE"), ChatMessage::user("Hello")],
            tools: Some(&tools),
        };

        let response = provider.chat(request, "model", 0.7).await.unwrap();
        let text = response.text.unwrap_or_default();

        assert!(text.contains("BASE"));
        assert!(text.contains("CUSTOM_TOOL_INSTRUCTIONS"));
    }

    #[tokio::test]
    async fn provider_chat_prompt_guided_rejects_non_prompt_payload() {
        let provider = InvalidConvertProvider;

        let tools =
            vec![ToolSpec::new("shell", "Run commands", serde_json::json!({"type": "object"}))];

        let request = ChatRequest { messages: &[ChatMessage::user("Hello")], tools: Some(&tools) };

        let err = provider.chat(request, "model", 0.7).await.unwrap_err();
        let message = err.to_string();

        assert!(message.contains("non-prompt-guided"));
    }

    #[tokio::test]
    async fn provider_chat_prompt_guided_prepends_missing_system_message() {
        let provider = EchoSystemProvider { supports_native: false };
        let tools =
            vec![ToolSpec::new("shell", "Run commands", serde_json::json!({"type": "object"}))];
        let request = ChatRequest { messages: &[ChatMessage::user("Hello")], tools: Some(&tools) };

        let response = provider.chat(request, "model", 0.7).await.unwrap();
        let text = response.text.unwrap_or_default();

        assert!(text.starts_with("## Tool Use Protocol"));
        assert!(text.contains("**shell**: Run commands"));
    }

    #[tokio::test]
    async fn provider_chat_prompt_guided_fills_empty_system_without_separator() {
        let provider = CustomConvertProvider;
        let tools =
            vec![ToolSpec::new("shell", "Run commands", serde_json::json!({"type": "object"}))];
        let request = ChatRequest {
            messages: &[ChatMessage::system(""), ChatMessage::user("Hello")],
            tools: Some(&tools),
        };

        let response = provider.chat(request, "model", 0.7).await.unwrap();

        assert_eq!(response.text_or_empty(), "CUSTOM_TOOL_INSTRUCTIONS");
    }

    #[tokio::test]
    async fn provider_chat_with_native_tools_bypasses_prompt_injection() {
        let provider = EchoSystemProvider { supports_native: true };
        let tools =
            vec![ToolSpec::new("shell", "Run commands", serde_json::json!({"type": "object"}))];
        let request = ChatRequest {
            messages: &[ChatMessage::system("BASE"), ChatMessage::user("Hello")],
            tools: Some(&tools),
        };

        let response = provider.chat(request, "model", 0.7).await.unwrap();

        assert_eq!(response.text_or_empty(), "BASE");
        assert!(!response.has_tool_calls());
        assert!(response.usage.is_none());
        assert!(response.reasoning_content.is_none());
    }
}

struct HistoryEchoProvider;

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Provider for HistoryEchoProvider {
    async fn chat_with_system(
        &self,
        system: Option<&str>,
        message: &str,
        _model: &str,
        _temperature: f64,
    ) -> anyhow::Result<String> {
        Ok(format!("system={}; message={message}", system.unwrap_or("")))
    }
}

struct StreamEchoProvider;

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Provider for StreamEchoProvider {
    async fn chat_with_system(
        &self,
        _system: Option<&str>,
        _message: &str,
        _model: &str,
        _temperature: f64,
    ) -> anyhow::Result<String> {
        Ok(String::new())
    }

    fn stream_chat_with_system(
        &self,
        system_prompt: Option<&str>,
        message: &str,
        model: &str,
        temperature: f64,
        options: StreamOptions,
    ) -> stream::BoxStream<'static, StreamResult<StreamChunk>> {
        let summary = format!(
            "system={}; message={message}; model={model}; temperature={temperature}; enabled={}; count_tokens={}",
            system_prompt.unwrap_or(""),
            options.enabled,
            options.count_tokens
        );
        Box::pin(stream::iter([Ok(StreamChunk::delta(summary))]))
    }
}

#[tokio::test]
async fn default_history_and_tool_chat_use_system_and_last_user() {
    let provider = HistoryEchoProvider;
    let messages = vec![
        ChatMessage::system("sys"),
        ChatMessage::user("first"),
        ChatMessage::assistant("assistant"),
        ChatMessage::user("last"),
    ];

    let text = provider.chat_with_history(&messages, "model", 0.0).await.unwrap();
    assert_eq!(text, "system=sys; message=last");

    let response = provider.chat_with_tools(&messages, &[], "model", 0.0).await.unwrap();
    assert_eq!(response.text_or_empty(), "system=sys; message=last");
    assert!(!response.has_tool_calls());
}

#[tokio::test]
async fn default_history_handles_empty_messages_and_uses_first_system() {
    let provider = HistoryEchoProvider;

    let empty = provider.chat_with_history(&[], "model", 0.0).await.unwrap();
    assert_eq!(empty, "system=; message=");

    let messages = [
        ChatMessage::system("first-system"),
        ChatMessage::system("second-system"),
        ChatMessage::assistant("no user message"),
    ];
    let without_user = provider.chat_with_history(&messages, "model", 0.0).await.unwrap();
    assert_eq!(without_user, "system=first-system; message=");
}

#[test]
fn provider_default_capabilities_reject_optional_features() {
    let provider = HistoryEchoProvider;

    assert_eq!(provider.capabilities(), ProviderCapabilities::default());
    assert!(!provider.supports_native_tools());
    assert!(!provider.supports_vision());
}

#[tokio::test]
async fn simple_chat_delegates_without_system_prompt_and_warmup_is_noop() {
    let provider = HistoryEchoProvider;
    assert_eq!(
        provider.simple_chat("hello", "model", 0.0).await.unwrap(),
        "system=; message=hello"
    );
    provider.warmup().await.unwrap();
}

#[tokio::test]
async fn chat_with_empty_tools_uses_plain_history_path() {
    let provider = HistoryEchoProvider;
    let messages = [ChatMessage::user("plain")];
    let tools: Vec<ToolSpec> = Vec::new();

    let response = provider
        .chat(ChatRequest { messages: &messages, tools: Some(&tools) }, "model", 0.0)
        .await
        .unwrap();

    assert_eq!(response.text_or_empty(), "system=; message=plain");
}

#[test]
fn stream_chunks_and_options_helpers_are_stable() {
    let chunk = StreamChunk::delta("abcdef").with_token_estimate();
    assert_eq!(chunk.delta, "abcdef");
    assert_eq!(chunk.token_count, 2);
    assert!(!chunk.is_final);

    let final_chunk = StreamChunk::final_chunk();
    assert!(final_chunk.is_final);
    assert!(final_chunk.delta.is_empty());

    let error = StreamChunk::error("boom");
    assert!(error.is_final);
    assert_eq!(error.delta, "boom");

    let options = StreamOptions::new(true).with_token_count();
    assert!(options.enabled);
    assert!(options.count_tokens);
}

#[test]
fn stream_token_estimate_rounds_up_at_four_character_boundaries() {
    for (text, expected) in [("", 0), ("a", 1), ("abcd", 1), ("abcde", 2)] {
        assert_eq!(StreamChunk::delta(text).with_token_estimate().token_count, expected);
    }

    let defaults = StreamOptions::default();
    assert!(!defaults.enabled);
    assert!(!defaults.count_tokens);
}

#[tokio::test]
async fn default_streaming_returns_empty_stream() {
    use futures_util::StreamExt;

    let provider = HistoryEchoProvider;
    let messages = [ChatMessage::user("hi")];
    let mut stream =
        provider.stream_chat_with_history(&messages, "model", 0.0, StreamOptions::new(true));

    assert!(stream.next().await.is_none());
    assert!(!provider.supports_streaming());
}

#[tokio::test]
async fn stream_history_forwards_first_system_last_user_and_options() {
    use futures_util::StreamExt;

    let provider = StreamEchoProvider;
    let messages = [
        ChatMessage::user("first"),
        ChatMessage::system("first-system"),
        ChatMessage::system("second-system"),
        ChatMessage::user("last"),
    ];
    let options = StreamOptions::new(true).with_token_count();
    let mut stream = provider.stream_chat_with_history(&messages, "model", 0.25, options);

    let chunk = stream.next().await.unwrap().unwrap();

    assert_eq!(
        chunk.delta,
        "system=first-system; message=last; model=model; temperature=0.25; enabled=true; count_tokens=true"
    );
    assert!(stream.next().await.is_none());

    let mut empty_stream =
        provider.stream_chat_with_history(&[], "empty-model", 0.0, StreamOptions::default());
    let empty_chunk = empty_stream.next().await.unwrap().unwrap();
    assert_eq!(
        empty_chunk.delta,
        "system=; message=; model=empty-model; temperature=0; enabled=false; count_tokens=false"
    );
}

#[test]
fn conversation_messages_round_trip_all_tagged_variants() {
    let messages = [
        ConversationMessage::Chat(ChatMessage::assistant("answer")),
        ConversationMessage::AssistantToolCalls {
            text: Some("calling".to_string()),
            tool_calls: vec![ToolCall {
                kind: Default::default(),
                namespace: None,
                id: "call-1".to_string(),
                name: "lookup".to_string(),
                arguments: r#"{"query":"rust"}"#.to_string(),
            }],
            reasoning_content: Some("reasoning".to_string()),
        },
        ConversationMessage::ToolResults(vec![ToolResultMessage {
            tool_call_id: "call-1".to_string(),
            content: "result".to_string(),
        }]),
    ];

    for message in messages {
        let json = serde_json::to_string(&message).unwrap();
        let decoded: ConversationMessage = serde_json::from_str(&json).unwrap();

        match decoded {
            ConversationMessage::Chat(chat) => {
                assert_eq!(chat.role, "assistant");
                assert_eq!(chat.content, "answer");
            }
            ConversationMessage::AssistantToolCalls { text, tool_calls, reasoning_content } => {
                assert_eq!(text.as_deref(), Some("calling"));
                assert_eq!(tool_calls.len(), 1);
                assert_eq!(tool_calls[0].id, "call-1");
                assert_eq!(tool_calls[0].name, "lookup");
                assert_eq!(tool_calls[0].arguments, r#"{"query":"rust"}"#);
                assert_eq!(reasoning_content.as_deref(), Some("reasoning"));
            }
            ConversationMessage::ToolResults(results) => {
                assert_eq!(results.len(), 1);
                assert_eq!(results[0].tool_call_id, "call-1");
                assert_eq!(results[0].content, "result");
            }
        }
    }
}

#[test]
fn capability_error_and_stream_errors_display_context() {
    let err = ProviderCapabilityError {
        provider: "p".to_string(),
        capability: "vision".to_string(),
        message: "disabled".to_string(),
    };
    assert!(err.to_string().contains("provider=p"));
    assert!(StreamError::Provider("bad".to_string()).to_string().contains("bad"));
    assert!(StreamError::InvalidSse("line".to_string()).to_string().contains("line"));

    let json_error = serde_json::from_str::<serde_json::Value>("{").unwrap_err();
    assert!(StreamError::Json(json_error).to_string().contains("JSON parse error"));

    let io_error = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
    assert!(StreamError::from(io_error).to_string().contains("denied"));

    let http_error = reqwest::Client::new().get("\n").build().unwrap_err();
    assert!(StreamError::Http(http_error).to_string().contains("HTTP error"));
}
