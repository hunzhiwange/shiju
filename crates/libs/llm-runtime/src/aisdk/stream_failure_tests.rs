use std::collections::HashMap;
use std::pin::Pin;

use aisdk::Error as AiError;
use aisdk::core::DynamicModel;
use aisdk::core::capabilities::ToolCallSupport;
use aisdk::core::language_model::{
    LanguageModelStreamChunk as AiStreamChunk, LanguageModelStreamChunkType, ReasoningEffort,
};
use aisdk::core::Message;
use aisdk::providers::{AlibabaCn, OpenAICompatible};
use serde_json::{Value, json};

use crate::{Error, StreamEvent};
use message_types::AssistantError;
use tool_types as tools;

use super::stream_chunk_tests::support::{FakeModel, run_fake_stream};

struct StreamHost;
impl super::super::host::Host for StreamHost {
    fn begin_usage(&self, _: &str, _: &str) -> Option<agent_usage::native::NativeRequest> {
        None
    }
    fn authorize_model_request<'a>(
        &'a self,
        _: &'a str,
    ) -> Pin<Box<dyn std::future::Future<Output = anyhow::Result<bool>> + Send + 'a>> {
        Box::pin(async { Ok(false) })
    }
}

#[expect(clippy::too_many_arguments, reason = "Mirror the library stream test interface")]
async fn do_stream_request_aisdk_with_model<
    M: aisdk::core::language_model::LanguageModel + ToolCallSupport,
>(
    provider_id: String,
    model: M,
    request_url: String,
    enforce_strict_tool_schema: bool,
    native_tool_search: bool,
    messages: Vec<aisdk::core::Message>,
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
    super::do_stream_request_aisdk_with_model(&StreamHost, provider_id, model, request_url, enforce_strict_tool_schema, native_tool_search, messages, wire_messages, tools, temperature, top_p, max_output_tokens, merged_options, retries, abort, on_event).await
}

#[tokio::test]
async fn request_options_scale_values_use_stop_fallback_and_ignore_wrong_types() {
    let (model, captured) = FakeModel::with_items(vec![]);
    let mut events = Vec::new();
    let options = json!({
        "presence_penalty": "0.25",
        "frequency_penalty": true,
        "seed": -1,
        "top_k": 1.5,

        "stop": " END "
    });

    let result = do_stream_request_aisdk_with_model(
        "openai".to_string(),
        model,
        "https://api.openai.com/v1/chat/completions".to_string(),
        false,
        false,
        vec![Message::User("hello".into())],
        None,
        &HashMap::new(),
        Some(0.555),
        Some(0.444),
        None,
        &options,
        7,
        None,
        &mut |event| events.push(event),
    )
    .await;

    assert!(result.is_ok());
    assert!(matches!(events.as_slice(), [StreamEvent::Done { .. }]));

    let captured =
        captured.lock().expect("capture lock").clone().expect("stream options should be captured");
    assert_eq!(captured.temperature, Some(56));
    assert_eq!(captured.top_p, Some(44));
    assert_eq!(captured.max_retries, Some(7));
    assert_eq!(captured.max_output_tokens, None);
    assert_eq!(captured.presence_penalty, None);
    assert_eq!(captured.frequency_penalty, None);
    assert_eq!(captured.seed, None);
    assert_eq!(captured.top_k, None);
    assert!(captured.reasoning_effort.is_none());
    assert_eq!(captured.stop_sequences, Some(vec!["END".to_string()]));
}

#[tokio::test]
async fn stop_sequences_field_prevents_fallback_to_stop_when_empty() {
    let (model, captured) = FakeModel::with_items(vec![]);
    let mut events = Vec::new();

    let result = do_stream_request_aisdk_with_model(
        "openai".to_string(),
        model,
        "https://api.openai.com/v1/chat/completions".to_string(),
        false,
        false,
        vec![Message::User("hello".into())],
        None,
        &HashMap::new(),
        None,
        None,
        None,
        &json!({ "stop_sequences": [], "stop": "fallback" }),
        0,
        None,
        &mut |event| events.push(event),
    )
    .await;

    assert!(result.is_ok());
    let captured =
        captured.lock().expect("capture lock").clone().expect("stream options should be captured");
    assert_eq!(captured.stop_sequences, None);
}

#[tokio::test]
async fn tool_definitions_are_added_in_sorted_key_order() {
    let (model, captured) = FakeModel::with_items(vec![]);
    let tools = HashMap::from([
        (
            "z-key".to_string(),
            tools::ToolSpec::new("zeta", "Zeta tool", json!({ "type": "object" })),
        ),
        (
            "a-key".to_string(),
            tools::ToolSpec::new("alpha", "Alpha tool", json!({ "type": "object" })),
        ),
    ]);
    let mut events = Vec::new();

    let result = do_stream_request_aisdk_with_model(
        "openai".to_string(),
        model,
        "https://api.openai.com/v1/chat/completions".to_string(),
        false,
        false,
        vec![Message::User("hello".into())],
        None,
        &tools,
        None,
        None,
        None,
        &Value::Null,
        0,
        None,
        &mut |event| events.push(event),
    )
    .await;

    assert!(result.is_ok());
    let captured =
        captured.lock().expect("capture lock").clone().expect("stream options should be captured");
    let debug = format!("{captured:?}");
    let alpha = debug.find("alpha").expect("alpha tool should be present");
    let zeta = debug.find("zeta").expect("zeta tool should be present");
    assert!(alpha < zeta, "tools were not sorted: {debug}");
}

#[tokio::test]
async fn dashscope_reasoning_option_is_sent_in_extra_body() {
    let (model, captured) = FakeModel::with_items(vec![]);
    let mut events = Vec::new();

    let result = do_stream_request_aisdk_with_model(
        "alibaba-cn".to_string(),
        model,
        "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions".to_string(),
        false,
        false,
        vec![Message::User("hello".into())],
        None,
        &HashMap::new(),
        None,
        None,
        None,
        &json!({ "reasoning_effort": "low" }),
        0,
        None,
        &mut |event| events.push(event),
    )
    .await;

    assert!(result.is_ok());
    assert!(matches!(
        events.as_slice(),
        [StreamEvent::Done { finish_reason, .. }] if finish_reason.as_deref() == Some("stop")
    ));

    let captured =
        captured.lock().expect("capture lock").clone().expect("stream options should be captured");
    assert_eq!(captured.reasoning_effort, Some(ReasoningEffort::Low));
    assert_eq!(
        captured.body.as_ref().and_then(|body| body.get("enable_thinking")),
        Some(&json!(true))
    );
}

#[tokio::test]
async fn stream_open_failure_maps_aisdk_error() {
    let model = FakeModel::with_open_error(AiError::MissingField("api_key".to_string()));

    let (result, events) = run_fake_stream(
        "openai",
        "https://api.openai.com/v1/chat/completions",
        model,
        &json!({}),
        None,
    )
    .await;

    assert!(events.is_empty());
    assert!(matches!(
        result,
        Err(Error::Api(AssistantError::ProviderAuthError { provider_id, message }))
            if provider_id == "openai" && message == "api_key"
    ));
}

#[tokio::test]
async fn dynamic_provider_stream_open_failures_execute_stream_setup() {
    let openai_model = OpenAICompatible::<DynamicModel>::builder()
        .provider_name("openai")
        .api_key("test-token")
        .model_name("gpt-test")
        .base_url("http://127.0.0.1:9/v1")
        .build()
        .expect("openai compatible model");
    let alibaba_model = AlibabaCn::<DynamicModel>::builder()
        .provider_name("alibaba-cn")
        .api_key("test-token")
        .model_name("gpt-test")
        .base_url("http://127.0.0.1:9/compatible-mode/v1")
        .build()
        .expect("alibaba model");

    let mut events = Vec::new();
    let openai_result = do_stream_request_aisdk_with_model(
        "openai".to_string(),
        openai_model,
        "http://127.0.0.1:9/v1/chat/completions".to_string(),
        false,
        false,
        vec![Message::User("hello".into())],
        None,
        &HashMap::new(),
        Some(0.2),
        Some(0.8),
        Some(16),
        &json!({ "reasoning_effort": "low" }),
        0,
        None,
        &mut |event| events.push(event),
    )
    .await;
    assert!(matches!(openai_result, Err(Error::Api(_))));

    let alibaba_result = do_stream_request_aisdk_with_model(
        "alibaba-cn".to_string(),
        alibaba_model,
        "http://127.0.0.1:9/compatible-mode/v1/chat/completions".to_string(),
        false,
        false,
        vec![Message::User("hello".into())],
        None,
        &HashMap::new(),
        Some(0.2),
        Some(0.8),
        Some(16),
        &json!({ "reasoning_effort": "low" }),
        0,
        None,
        &mut |event| events.push(event),
    )
    .await;
    assert!(matches!(alibaba_result, Err(Error::Api(_))));
    assert!(events.is_empty());
}

#[tokio::test]
async fn stream_read_failure_maps_aisdk_api_error() {
    let (model, _) = FakeModel::with_items(vec![Err(AiError::ApiError {
        details: "read failed".to_string(),
        status_code: Some(reqwest::StatusCode::INTERNAL_SERVER_ERROR),
    })]);

    let (result, events) = run_fake_stream(
        "openai",
        "https://api.openai.com/v1/chat/completions",
        model,
        &json!({}),
        None,
    )
    .await;

    assert!(events.is_empty());
    assert!(matches!(
        result,
        Err(Error::Api(AssistantError::APIError {
            message,
            status_code: Some(500),
            is_retryable: true,
            ..
        })) if message == "read failed"
    ));
}

#[tokio::test]
async fn stream_chunk_failure_variants_return_api_errors() {
    for (chunk, expected_kind, expected_message) in [
        (LanguageModelStreamChunkType::Failed("failed".to_string()), "failed", "failed"),
        (
            LanguageModelStreamChunkType::Incomplete("incomplete".to_string()),
            "incomplete",
            "incomplete",
        ),
        (
            LanguageModelStreamChunkType::NotSupported("unsupported".to_string()),
            "not_supported",
            "unsupported",
        ),
    ] {
        let (model, _) = FakeModel::with_items(vec![Ok(vec![AiStreamChunk::Delta(chunk.clone())])]);

        let (result, events) = run_fake_stream(
            "openai",
            "https://api.openai.com/v1/chat/completions",
            model,
            &json!({}),
            None,
        )
        .await;

        assert!(events.is_empty());
        match result {
            Err(Error::Api(AssistantError::APIError { message, metadata, .. })) => {
                assert_eq!(message, expected_message);
                assert_eq!(
                    metadata
                        .as_ref()
                        .and_then(|map| map.get("stream_failure_kind"))
                        .map(String::as_str),
                    Some(expected_kind)
                );
            }
            other => panic!("unexpected result: {other:?}"),
        }
    }
}

#[test]
fn codex_content_part_done_handles_rust_debug_unicode_escapes() {
    let url = "https://chatgpt.com/backend-api/codex/responses";
    let mut frame = json!({
        "type":"response.content_part.done", "sequence_number":279,
        "item_id":"msg_1", "output_index":0, "content_index":0,
        "part":{"type":"output_text", "text":"已将 `A\u{200b}` 写入\n\\u{200b} 🧑‍💻"}
    });
    let encoded = format!("{:?}", frame.to_string());
    assert_eq!(super::decode_aisdk_event(&encoded), Some(frame.to_string()));
    let message = format!("NotSupported({encoded})");
    assert!(super::is_responses_stream_metadata(url, &message));
    assert!(!super::is_responses_stream_metadata("/chat/completions", &message));

    frame["type"] = json!("response.failed");
    let failure = format!("NotSupported({:?})", frame.to_string());
    assert!(!super::is_responses_stream_metadata(url, &failure));
}

#[test]
fn responses_metadata_requires_a_bound_id_and_object() {
    let url = "http://127.0.0.1/v1/responses";
    let payload = |id: Value, metadata: Value| {
        let frame = json!({"type":"response.metadata", "response_id":id,
            "sequence_number":4, "metadata":metadata});
        format!("NotSupported({:?})", frame.to_string())
    };
    assert!(super::is_responses_stream_metadata(url, &payload(json!("resp_1"), json!({}))));
    assert!(!super::is_responses_stream_metadata(url, &payload(json!(""), json!({}))));
    assert!(!super::is_responses_stream_metadata(url, &payload(json!("resp_1"), Value::Null)));
}

#[tokio::test]
async fn stream_returns_aborted_when_abort_flag_is_already_set() {
    let (model, _) = FakeModel::with_items(vec![Ok(vec![AiStreamChunk::Delta(
        LanguageModelStreamChunkType::TextDelta("never emitted".to_string()),
    )])]);
    let (_tx, rx) = tokio::sync::watch::channel(true);

    let (result, events) = run_fake_stream(
        "openai",
        "https://api.openai.com/v1/chat/completions",
        model,
        &json!({}),
        Some(&rx),
    )
    .await;

    assert!(matches!(result, Err(Error::Aborted)));
    assert!(events.is_empty());
}

#[tokio::test]
async fn abort_change_interrupts_a_pending_stream() {
    let model = FakeModel::with_pending_stream();
    let (tx, rx) = tokio::sync::watch::channel(false);
    let options = Value::Null;

    let request = run_fake_stream(
        "openai",
        "https://api.openai.com/v1/chat/completions",
        model,
        &options,
        Some(&rx),
    );
    let trigger_abort = async move {
        tokio::task::yield_now().await;
        tx.send(true)
    };

    let ((result, events), send_result) = tokio::join!(request, trigger_abort);

    assert!(send_result.is_ok());
    assert!(matches!(result, Err(Error::Aborted)));
    assert!(events.is_empty());
}

#[path = "truncation_tests.rs"]
mod truncation_tests;
