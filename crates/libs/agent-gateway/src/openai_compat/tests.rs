use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    #[test]
    fn chat_completions_request_deserializes_minimal() {
        let json = r#"{"messages": [{"role": "user", "content": "Hello"}]}"#;

        let req: ChatCompletionsRequest = serde_json::from_str(json).unwrap();

        assert!(req.model.is_none());
        assert!(req.temperature.is_none());
        assert!(req.stream.is_none());

        assert_eq!(req.messages.len(), 1);
        assert_eq!(req.messages[0].role, "user");
        assert_eq!(req.messages[0].content, "Hello");
    }

    #[test]
    fn chat_completions_request_deserializes_full() {
        let json = r#"{
                "model": "anthropic/claude-sonnet-4",
                "messages": [
                    {"role": "system", "content": "You are helpful"},
                    {"role": "user", "content": "Hi"}
                ],
                "temperature": 0.5,
                "stream": true
            }"#;

        let req: ChatCompletionsRequest = serde_json::from_str(json).unwrap();

        assert_eq!(req.model.as_deref(), Some("anthropic/claude-sonnet-4"));
        assert_eq!(req.temperature, Some(0.5));
        assert_eq!(req.stream, Some(true));
        assert_eq!(req.messages.len(), 2);
    }

    #[test]
    fn chat_completions_request_rejects_missing_messages() {
        let error = serde_json::from_str::<ChatCompletionsRequest>(
            r#"{"model":"anthropic/claude-sonnet-4"}"#,
        )
        .expect_err("messages should be required");

        assert!(error.to_string().contains("missing field `messages`"));
    }

    #[test]
    fn chat_completions_request_rejects_message_without_content() {
        let error =
            serde_json::from_str::<ChatCompletionsRequest>(r#"{"messages":[{"role":"user"}]}"#)
                .expect_err("message content should be required");

        assert!(error.to_string().contains("missing field `content`"));
    }

    #[test]
    fn chat_completions_request_rejects_message_without_role() {
        let error =
            serde_json::from_str::<ChatCompletionsRequest>(r#"{"messages":[{"content":"Hello"}]}"#)
                .expect_err("message role should be required");

        assert!(error.to_string().contains("missing field `role`"));
    }

    #[test]
    fn chat_completions_request_accepts_null_optional_fields() {
        let req: ChatCompletionsRequest = serde_json::from_str(
            r#"{
                "model": null,
                "messages": [{"role": "user", "content": "Hello"}],
                "temperature": null,
                "stream": null
            }"#,
        )
        .expect("null optional fields should deserialize");

        assert!(req.model.is_none());
        assert!(req.temperature.is_none());
        assert!(req.stream.is_none());
    }

    #[test]
    fn chat_completions_request_ignores_unknown_compatibility_fields() {
        let req: ChatCompletionsRequest = serde_json::from_str(
            r#"{
                "messages": [{"role": "user", "content": "Hello", "name": "caller"}],
                "max_tokens": 64
            }"#,
        )
        .expect("unknown OpenAI-compatible fields should be ignored");

        assert_eq!(req.messages.len(), 1);
        assert_eq!(req.messages[0].role, "user");
        assert_eq!(req.messages[0].content, "Hello");
    }

    #[test]
    fn chat_completions_response_serializes() {
        let response = ChatCompletionsResponse {
            id: "chatcmpl-test".to_string(),
            object: "chat.completion",
            created: 1_234_567_890,
            model: "test-model".to_string(),
            choices: vec![ChatCompletionsChoice {
                index: 0,
                message: ChatCompletionsResponseMessage {
                    role: "assistant",
                    content: "Hello!".to_string(),
                },
                finish_reason: "stop",
            }],
            usage: ChatCompletionsUsage {
                prompt_tokens: 10,
                completion_tokens: 5,
                total_tokens: 15,
            },
        };

        let json = serde_json::to_value(response).unwrap();

        assert_eq!(
            json,
            serde_json::json!({
                "id": "chatcmpl-test",
                "object": "chat.completion",
                "created": 1_234_567_890_u64,
                "model": "test-model",
                "choices": [{
                    "index": 0,
                    "message": {"role": "assistant", "content": "Hello!"},
                    "finish_reason": "stop"
                }],
                "usage": {
                    "prompt_tokens": 10,
                    "completion_tokens": 5,
                    "total_tokens": 15
                }
            })
        );
    }

    #[test]
    fn models_response_serializes() {
        let response = ModelsResponse {
            object: "list",
            data: vec![ModelObject {
                id: "anthropic/claude-sonnet-4".to_string(),
                object: "model",
                created: 1_234_567_890,
                owned_by: "vibewindow".to_string(),
            }],
        };

        let json = serde_json::to_string(&response).unwrap();

        assert!(json.contains("\"object\":\"list\""));
        assert!(json.contains("anthropic/claude-sonnet-4"));
        assert!(json.contains("vibewindow"));
    }

    #[test]
    fn models_response_serializes_empty_data_array() {
        let response = ModelsResponse { object: "list", data: Vec::new() };

        let json = serde_json::to_value(response).unwrap();

        assert_eq!(json, serde_json::json!({"object": "list", "data": []}));
    }

    #[test]
    fn streaming_chunk_serializes() {
        let chunk = ChatCompletionsChunk {
            id: "chatcmpl-test".to_string(),
            object: "chat.completion.chunk",
            created: 1_234_567_890,
            model: "test-model".to_string(),
            choices: vec![ChunkChoice {
                index: 0,
                delta: ChunkDelta { role: Some("assistant"), content: Some("Hello".to_string()) },
                finish_reason: None,
            }],
        };

        let json = serde_json::to_string(&chunk).unwrap();

        assert!(json.contains("chat.completion.chunk"));
        assert!(json.contains("Hello"));
        assert!(json.contains("assistant"));
    }

    #[test]
    fn streaming_chunk_omits_none_fields() {
        let chunk = ChatCompletionsChunk {
            id: "chatcmpl-test".to_string(),
            object: "chat.completion.chunk",
            created: 1_234_567_890,
            model: "test-model".to_string(),
            choices: vec![ChunkChoice {
                index: 0,
                delta: ChunkDelta { role: None, content: None },
                finish_reason: None,
            }],
        };

        let json = serde_json::to_string(&chunk).unwrap();

        assert!(!json.contains("role"));
        assert!(!json.contains("content"));
    }

    #[test]
    fn streaming_chunk_omits_each_absent_delta_field_independently() {
        let role_only = ChatCompletionsChunk {
            id: "chatcmpl-role".to_string(),
            object: "chat.completion.chunk",
            created: 1_234_567_890,
            model: "test-model".to_string(),
            choices: vec![ChunkChoice {
                index: 0,
                delta: ChunkDelta { role: Some("assistant"), content: None },
                finish_reason: None,
            }],
        };
        let content_only = ChatCompletionsChunk {
            id: "chatcmpl-content".to_string(),
            object: "chat.completion.chunk",
            created: 1_234_567_890,
            model: "test-model".to_string(),
            choices: vec![ChunkChoice {
                index: 0,
                delta: ChunkDelta { role: None, content: Some("Hello".to_string()) },
                finish_reason: None,
            }],
        };

        let role_only = serde_json::to_value(role_only).unwrap();
        let content_only = serde_json::to_value(content_only).unwrap();

        assert_eq!(role_only["choices"][0]["delta"], serde_json::json!({"role": "assistant"}));
        assert_eq!(content_only["choices"][0]["delta"], serde_json::json!({"content": "Hello"}));
        assert!(role_only["choices"][0]["finish_reason"].is_null());
        assert!(content_only["choices"][0]["finish_reason"].is_null());
    }

    #[test]
    fn chunk_bytes_done_emits_json_frame_then_done_marker() {
        let bytes = chunk_bytes(
            "chatcmpl-test".to_string(),
            1_234_567_890,
            "test-model".to_string(),
            Some("assistant"),
            Some("failed".to_string()),
            Some("stop"),
            true,
        );

        let s = String::from_utf8(bytes.to_vec()).unwrap();

        let frames = s.split("\n\n").filter(|frame| !frame.is_empty()).collect::<Vec<_>>();
        assert_eq!(frames.len(), 2);
        let json = frames[0].strip_prefix("data: ").expect("first frame should contain data");
        let chunk: serde_json::Value = serde_json::from_str(json).unwrap();

        assert_eq!(chunk["object"], "chat.completion.chunk");
        assert_eq!(chunk["choices"][0]["delta"]["role"], "assistant");
        assert_eq!(chunk["choices"][0]["delta"]["content"], "failed");
        assert_eq!(chunk["choices"][0]["finish_reason"], "stop");
        assert_eq!(frames[1], "data: [DONE]");
    }

    #[test]
    fn chunk_bytes_preserves_escaped_content_in_single_sse_frame() {
        let bytes = chunk_bytes(
            "chatcmpl-test".to_string(),
            1_234_567_890,
            "test-model".to_string(),
            None,
            Some("line one\n\"quoted\"".to_string()),
            None,
            false,
        );
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        let json = text
            .strip_prefix("data: ")
            .and_then(|frame| frame.strip_suffix("\n\n"))
            .expect("chunk should be one SSE data frame");
        let chunk: serde_json::Value = serde_json::from_str(json).unwrap();

        assert_eq!(chunk["choices"][0]["delta"]["content"], "line one\n\"quoted\"");
        assert!(chunk["choices"][0]["delta"].get("role").is_none());
        assert!(chunk["choices"][0]["finish_reason"].is_null());
        assert!(!text.contains("data: [DONE]"));
    }

    #[test]
    fn unix_timestamp_is_within_call_boundaries() {
        let before =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let ts = unix_timestamp();
        let after =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();

        assert!((before..=after).contains(&ts));
    }
}
