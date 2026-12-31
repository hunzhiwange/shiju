use super::{Lines, normalize, responses_chat_stream};
use serde_json::{Value, json};

#[test]
fn aionrs_split_reasoning_preserves_the_answer_and_tool_delta() {
    let mut lines = Lines::default();
    let mut state = responses_chat_stream::State::default();
    let tool_calls =
        json!([{"index":0,"id":"call_1","type":"function","function":{"name":"Read"}}]);
    let inputs = [
        json!({"content":"<thi"}),
        json!({"content":"nk>internal</th"}),
        json!({"content":"ink>MCP_NOT_AVAILABLE"}),
        json!({"tool_calls":tool_calls}),
    ];
    let mut answer = String::new();
    let mut reasoning = String::new();
    let mut actual_calls = Value::Null;
    for delta in inputs {
        let frame = format!(
            "data: {}\n\n",
            json!({
                "choices":[{"index":0,"delta":delta,"finish_reason":null}]
            })
        );
        let (first, second) = frame.as_bytes().split_at(10);
        assert!(normalize(&mut lines, &mut state, first).unwrap().is_empty());
        let output = normalize(&mut lines, &mut state, second).unwrap();
        let line = output.trim().strip_prefix("data: ").unwrap();
        let event: Value = serde_json::from_str(line).unwrap();
        let delta = &event["choices"][0]["delta"];
        answer.push_str(delta["content"].as_str().unwrap_or_default());
        reasoning.push_str(delta["reasoning_content"].as_str().unwrap_or_default());
        if let Some(calls) = delta.get("tool_calls") {
            actual_calls = calls.clone();
        }
    }
    assert_eq!(answer, "MCP_NOT_AVAILABLE");
    assert_eq!(reasoning, "internal");
    assert_eq!(actual_calls, tool_calls);
}

#[test]
fn aionrs_normalizer_fast_path_matches_slow_path_for_plain_and_think_streams() {
    use super::{AionrsStreamNormalizer, FastPathDecision, InlineFastPhase, classify_fast_path};

    // Plain chunk hits zero-DOM passthrough and settles straight to PlainText.
    let plain_payload =
        r#"{"choices":[{"index":0,"delta":{"content":"Hello world"},"finish_reason":null}]}"#;
    assert_eq!(
        classify_fast_path(plain_payload, InlineFastPhase::Detecting),
        FastPathDecision::PassthroughAndSettle
    );
    assert_eq!(
        classify_fast_path(plain_payload, InlineFastPhase::PlainText),
        FastPathDecision::Passthrough
    );
    // `content: null` falls back to slow path so it is normalized to `""`.
    assert_eq!(
        classify_fast_path(
            r#"{"choices":[{"index":0,"delta":{"content":null},"finish_reason":null}]}"#,
            InlineFastPhase::PlainText,
        ),
        FastPathDecision::SlowPath
    );

    // Full equivalence check across a plain stream + a `<think>` stream.
    let streams = [
        vec![
            r#"data: {"choices":[{"index":0,"delta":{"content":"Hello "},"finish_reason":null}]}"#,
            r#"data: {"choices":[{"index":0,"delta":{"content":"world!"},"finish_reason":null}]}"#,
            r#"data: {"choices":[{"index":0,"delta":{"content":null},"finish_reason":"stop"}]}"#,
            "data: [DONE]",
        ],
        vec![
            r#"data: {"choices":[{"index":0,"delta":{"content":"<thi"},"finish_reason":null}]}"#,
            r#"data: {"choices":[{"index":0,"delta":{"content":"nk>plan"},"finish_reason":null}]}"#,
            r#"data: {"choices":[{"index":0,"delta":{"content":" step</think>\nFinal "},"finish_reason":null}]}"#,
            r#"data: {"choices":[{"index":0,"delta":{"content":"answer"},"finish_reason":null}]}"#,
            r#"data: {"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}"#,
        ],
    ];

    for frames in streams {
        let mut slow_lines = Lines::default();
        let mut slow_state = responses_chat_stream::State::default();
        let mut fast = AionrsStreamNormalizer::default();

        for line in frames {
            let chunk = format!("{line}\n\n");
            let slow_out = normalize(&mut slow_lines, &mut slow_state, chunk.as_bytes()).unwrap();
            let fast_out = fast.push(chunk.as_bytes()).unwrap();

            let slow_data = slow_out.trim().strip_prefix("data: ").unwrap();
            let fast_data = fast_out.trim().strip_prefix("data: ").unwrap();
            if slow_data == "[DONE]" {
                assert_eq!(fast_data, "[DONE]");
            } else {
                let slow_val: Value = serde_json::from_str(slow_data).unwrap();
                let fast_val: Value = serde_json::from_str(fast_data).unwrap();
                assert_eq!(fast_val, slow_val);
            }
        }
    }
}
