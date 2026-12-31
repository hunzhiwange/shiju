use super::*;
fn frame(v: Value) -> String {
    format!("data: {v}\n\n")
}
fn wire(p: P) -> String {
    match p{
        P::Messages=>[
            json!({"type":"message_start","message":{"id":"m","type":"message","role":"assistant","model":"api","usage":{"input_tokens":2,"output_tokens":0},"content":[]}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"中文"}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":3}}),
            json!({"type":"message_stop"})].into_iter().map(frame).collect(),
        P::Responses=>[
            json!({"type":"response.created","response":{"model":"api","status":"in_progress"}}),
            json!({"type":"response.output_text.delta","delta":"中文"}),
            json!({"type":"response.completed","response":{"id":"r","model":"api","status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"中文"}]}],"usage":{"input_tokens":2,"output_tokens":3}}})].into_iter().map(frame).collect(),
        P::Gemini=>[
            json!({"modelVersion":"api","candidates":[{"index":0,"content":{"role":"model","parts":[{"text":"中文"}]}}]}),
            json!({"modelVersion":"api","candidates":[{"index":0,"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":2,"candidatesTokenCount":3}})].into_iter().map(frame).collect(),
        P::Chat=>panic!("native fixture")
    }
}
#[test]
fn model_protocol_023_native_streams_emit_unicode_before_verified_terminal() {
    for p in [P::Messages, P::Responses, P::Gemini] {
        let mut d = Decoder::new(p, "bound".into());
        let mut out = String::new();
        for b in wire(p).bytes() {
            out.push_str(&d.push(&[b]).unwrap());
        }
        assert!(out.contains("中文"));
        assert!(!out.contains("[DONE]"));
        let tail = d.finish().unwrap();
        assert!(tail.contains("[DONE]"));
        assert!(tail.contains("\"total_tokens\":5"));
        let created = out
            .lines()
            .chain(tail.lines())
            .filter_map(|line| line.strip_prefix("data: "))
            .filter(|data| *data != "[DONE]")
            .map(|data| {
                let frame: Value = serde_json::from_str(data).unwrap();
                frame["created"].as_i64().expect("Chat chunk creation time")
            })
            .collect::<Vec<_>>();
        assert_eq!(created.len(), 3);
        assert!(created[0] > 0 && created.iter().all(|time| *time == created[0]));
    }
}
#[test]
fn model_protocol_023_native_truncated_streams_never_complete() {
    for p in [P::Messages, P::Responses, P::Gemini] {
        let data = wire(p);
        let last = data.rfind("data:").unwrap();
        let mut d = Decoder::new(p, "bound".into());
        d.push(&data.as_bytes()[..last]).unwrap();
        assert!(d.finish().is_err());
    }
}
#[test]
fn model_protocol_023_responses_final_text_must_match_forwarded_deltas() {
    let mut d = Decoder::new(P::Responses, "bound".into());
    d.push(wire(P::Responses).replace("\"text\":\"中文\"", "\"text\":\"different\"").as_bytes())
        .unwrap();
    assert!(d.finish().is_err());
}
#[test]
fn model_protocol_023_gemini_opaque_signature_is_never_dropped() {
    let mut d = Decoder::new(P::Gemini, "bound".into());
    let mut value = json!({"modelVersion":"api","candidates":[{"content":{"role":"model","parts":[{"text":"中文","thoughtSignature":"opaque"}]},"finishReason":"STOP"}]});
    assert!(d.push(frame(value.clone()).as_bytes()).is_err());
    value["candidates"][0]["content"]["parts"][0]["thought"] = true.into();
    assert!(Decoder::new(P::Gemini, "bound".into()).push(frame(value).as_bytes()).is_err());
}

#[tokio::test]
async fn model_protocol_023_cancelled_native_response_has_no_successful_terminal() {
    let cancel = CancellationToken::new();
    let native = reqwest::Response::from(
        axum::http::Response::builder()
            .header("content-type", "text/event-stream")
            .body(wire(P::Messages))
            .unwrap(),
    );
    let adapted =
        response(native, P::Messages, "bound".into(), true, cancel.clone()).await.unwrap();
    cancel.cancel();
    assert!(adapted.bytes().await.is_err());
}
#[tokio::test]
async fn model_protocol_023_nonstream_native_response_is_bounded_and_cancellable() {
    let cancel = CancellationToken::new();
    cancel.cancel();
    let native = reqwest::Response::from(axum::http::Response::new("{}"));
    assert_eq!(
        response(native, P::Messages, "bound".into(), false, cancel).await.unwrap_err(),
        StatusCode::REQUEST_TIMEOUT
    );
    let native = reqwest::Response::from(axum::http::Response::new(" ".repeat(LIMIT + 1)));
    assert_eq!(
        response(native, P::Messages, "bound".into(), false, CancellationToken::new())
            .await
            .unwrap_err(),
        BAD
    );
}
#[test]
fn model_protocol_023_native_stream_rejects_oversized_frames() {
    let mut decoder = Decoder::new(P::Messages, "bound".into());
    assert!(decoder.push(&vec![b'x'; LIMIT + 1]).is_err());
}

fn responses_tool_turn() -> Vec<Value> {
    let reasoning = json!({"type":"reasoning","id":"rs_1","summary":[],"encrypted_content":null});
    let message = json!({"type":"message","id":"msg_1","role":"assistant","status":"completed",
        "content":[{"type":"output_text","text":"正在查询","annotations":[],"logprobs":[]}]});
    let first = json!({"type":"function_call","id":"fc_1","call_id":"call_lookup","name":"lookup",
        "arguments":"{ \"query\":\"中文\" }","status":"completed"});
    let second = json!({"type":"function_call","id":"fc_2","call_id":"call_echo","name":"echo",
        "arguments":"{\"n\":1.00}","status":"completed"});
    let start = |call: &Value| {
        let mut item = call.clone();
        item["arguments"] = "".into();
        item["status"] = "in_progress".into();
        item
    };
    vec![
        json!({"type":"response.created","response":{"id":"resp_1","model":"api","status":"in_progress"}}),
        json!({"type":"response.output_item.added","output_index":0,"item":reasoning}),
        json!({"type":"response.output_item.done","output_index":0,"item":reasoning}),
        json!({"type":"response.output_item.added","output_index":1,"item":{"type":"message","id":"msg_1","role":"assistant","status":"in_progress","content":[]}}),
        json!({"type":"response.content_part.added","output_index":1,"item_id":"msg_1","content_index":0,"part":{"type":"output_text","text":"","annotations":[],"logprobs":[]}}),
        json!({"type":"response.output_text.delta","output_index":1,"item_id":"msg_1","content_index":0,"delta":"正在"}),
        json!({"type":"response.output_text.delta","output_index":1,"item_id":"msg_1","content_index":0,"delta":"查询"}),
        json!({"type":"response.metadata","response_id":"resp_1","metadata":{},"error":null}),
        json!({"type":"response.output_text.done","output_index":1,"item_id":"msg_1","content_index":0,"text":"正在查询"}),
        json!({"type":"response.content_part.done","output_index":1,"item_id":"msg_1","content_index":0,"part":message["content"][0]}),
        json!({"type":"response.output_item.done","output_index":1,"item":message}),
        json!({"type":"response.output_item.added","output_index":2,"item":start(&first)}),
        json!({"type":"response.output_item.added","output_index":3,"item":start(&second)}),
        json!({"type":"response.function_call_arguments.delta","output_index":2,"item_id":"fc_1","delta":"{ \"query\":"}),
        json!({"type":"response.function_call_arguments.delta","output_index":3,"item_id":"fc_2","delta":"{\"n\":1."}),
        json!({"type":"response.function_call_arguments.delta","output_index":2,"item_id":"fc_1","delta":"\"中文\" }"}),
        json!({"type":"response.function_call_arguments.delta","output_index":3,"item_id":"fc_2","delta":"00}"}),
        json!({"type":"response.function_call_arguments.done","output_index":3,"item_id":"fc_2","arguments":second["arguments"]}),
        json!({"type":"response.output_item.done","output_index":3,"item":second}),
        json!({"type":"response.function_call_arguments.done","output_index":2,"item_id":"fc_1","arguments":first["arguments"]}),
        json!({"type":"response.output_item.done","output_index":2,"item":first}),
        json!({"type":"response.completed","response":{"id":"resp_1","model":"api","status":"completed",
            "output":[reasoning,message,first,second],"usage":{"input_tokens":11,"output_tokens":7,
                "total_tokens":18,"input_tokens_details":{"cached_tokens":3},
                "output_tokens_details":{"reasoning_tokens":2}}}}),
    ]
}

fn responses_wire(events: &[Value]) -> String {
    events
        .iter()
        .enumerate()
        .map(|(sequence, event)| {
            let mut event = event.clone();
            event["sequence_number"] = sequence.into();
            format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap())
        })
        .collect()
}

async fn bridged_responses(events: &[Value]) -> (Vec<Value>, String) {
    let chunks = responses_wire(events)
        .into_bytes()
        .into_iter()
        .map(|byte| Ok::<_, std::io::Error>(Bytes::from(vec![byte])));
    let native = reqwest::Response::from(
        axum::http::Response::builder()
            .header(header::CONTENT_TYPE, "text/event-stream")
            .body(reqwest::Body::wrap_stream(futures_util::stream::iter(chunks)))
            .unwrap(),
    );
    let chat = response(native, P::Responses, "bound".into(), true, CancellationToken::new())
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let chunks = chat
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .filter(|line| *line != "[DONE]")
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    (chunks, chat)
}

#[test]
fn acp_bound_chat_responses_tool_roundtrip_preserves_cursor_opaque_history() {
    use crate::responses_history::Store;
    use model_relay_state::{ConnectionRelayIdentity, RelayIdentity};
    use std::sync::Arc;

    let binding = ConnectionRelayIdentity {
        relay: RelayIdentity {
            tenant: vw_api_transport::TenantScope::default(),
            project: "project".into(),
            session: "session:cursor".into(),
            provider: "openai".into(),
            model: "selected".into(),
            generation: 1,
        },
        connection_id: "connection".into(),
        revision: "1".into(),
    };
    let store = Arc::new(Store::default());
    let user =
        json!({"type":"message","role":"user","content":[{"type":"input_text","text":"查资料"}]});
    let mut request = json!({"input":[user]});
    let mut decoder = Decoder::new(P::Responses, "bound".into());
    decoder.inline_chat_history =
        Some(InlineChatHistory::prepare(store.clone(), &binding, &mut request, false).unwrap());

    let mut events = responses_tool_turn();
    let reasoning = json!({
        "type":"reasoning","id":"rs_1","summary":[],"encrypted_content":"fixture-opaque"
    });
    events[2]["item"] = reasoning.clone();
    events.last_mut().unwrap()["response"]["output"][0] = reasoning;
    let output = events.last().unwrap()["response"]["output"].as_array().unwrap().clone();
    let wire =
        decoder.push(responses_wire(&events).as_bytes()).unwrap() + &decoder.finish().unwrap();
    assert!(wire.ends_with("data: [DONE]\n\n"));
    assert!(!wire.contains("fixture-opaque"));
    let mut chat: Value = serde_json::from_str(
        wire.lines()
            .rev()
            .filter_map(|line| line.strip_prefix("data: ").filter(|data| *data != "[DONE]"))
            .next()
            .unwrap(),
    )
    .unwrap();
    let mut calls = chat["choices"][0]["delta"]["tool_calls"].take();
    for call in calls.as_array_mut().unwrap() {
        call.as_object_mut().unwrap().remove("index");
    }
    let mut input = vec![user];
    input.extend(
        responses_visible_items(
            &json!({"role":"assistant","content":"正在查询","tool_calls":calls}),
        )
        .unwrap(),
    );
    let results = [
        json!({"type":"function_call_output","call_id":"call_lookup","output":"找到"}),
        json!({"type":"function_call_output","call_id":"call_echo","output":"原样"}),
    ];
    input.extend(results.clone());
    let mut next = json!({"input":input});
    next["input"][2]["arguments"] =
        format!(" {} ", next["input"][2]["arguments"].as_str().unwrap()).into();
    let mut foreign = next.clone();
    let mut foreign_binding = binding.clone();
    foreign_binding.revision = "2".into();
    InlineChatHistory::prepare(store.clone(), &foreign_binding, &mut foreign, false).unwrap();
    assert_eq!(foreign, next);
    let mut changed = next.clone();
    changed["input"][0]["content"][0]["text"] = "另一条提示".into();
    InlineChatHistory::prepare(store.clone(), &binding, &mut changed, false).unwrap();
    assert_eq!(changed["input"].as_array().unwrap().len(), input.len());

    InlineChatHistory::prepare(store, &binding, &mut next, false).unwrap();
    assert_eq!(next["input"][0], input[0]);
    assert_eq!(&next["input"].as_array().unwrap()[1..1 + output.len()], output);
    assert_eq!(&next["input"].as_array().unwrap()[1 + output.len()..], &results);
}

#[tokio::test]
async fn acp_bound_chat_responses_tool_roundtrip() {
    let mut request = json!({"model":"api","stream":true,"stream_options":{"include_usage":true},
    "parallel_tool_calls":true,"messages":[{"role":"user","content":"查资料"}],"tools":[
        {"type":"function","function":{"name":"lookup","parameters":{"type":"object",
            "properties":{"query":{"type":"string"}}}}},
        {"type":"function","function":{"name":"echo","strict":true,"parameters":{
            "type":"object","properties":{"n":{"type":"number"}},"required":["n"],"additionalProperties":false}}}
    ]});
    let native = crate::protocol_bridge::request(P::Responses, &request).unwrap();
    assert_eq!(native["tools"][0]["strict"], false);
    assert_eq!(native["tools"][1]["strict"], true);
    assert_eq!(native["parallel_tool_calls"], true);
    assert_eq!(native["store"], false);

    let events = responses_tool_turn();
    let (chunks, wire) = bridged_responses(&events).await;
    let completion_id = chunks[0]["id"].clone();
    assert!(chunks.iter().all(|chunk| chunk["id"] == completion_id));
    let text: String = chunks
        .iter()
        .filter_map(|chunk| chunk["choices"][0]["delta"]["content"].as_str())
        .collect();
    assert_eq!(text, "正在查询");
    assert!(chunks.iter().all(|chunk| chunk["model"] == "bound"));
    let terminal = chunks.last().unwrap();
    assert_eq!(terminal["choices"][0]["finish_reason"], "tool_calls");
    assert_eq!(
        terminal["usage"],
        json!({"prompt_tokens":11,"completion_tokens":7,"total_tokens":18,
        "prompt_tokens_details":{"cached_tokens":3},"completion_tokens_details":{"reasoning_tokens":2}})
    );
    assert!(wire.ends_with("data: [DONE]\n\n"));
    let mut calls = terminal["choices"][0]["delta"]["tool_calls"].as_array().unwrap().clone();
    for (index, call) in calls.iter_mut().enumerate() {
        let item = &events.last().unwrap()["response"]["output"][index + 2];
        assert_eq!(call["index"], json!(index));
        assert_eq!(call["id"], item["call_id"]);
        assert_eq!(call["function"]["arguments"], item["arguments"]);
        call.as_object_mut().unwrap().remove("index");
    }
    request["messages"].as_array_mut().unwrap().extend([
        json!({"role":"assistant","content":text,"tool_calls":calls}),
        json!({"role":"tool","tool_call_id":"call_echo","content":"原样"}),
        json!({"role":"tool","tool_call_id":"call_lookup","content":"找到"}),
    ]);
    let next = crate::protocol_bridge::request(P::Responses, &request).unwrap();
    assert_eq!(next["input"][1]["role"], "assistant");
    assert_eq!(next["input"][1]["content"], "正在查询");
    assert_eq!(next["input"][2]["arguments"], "{ \"query\":\"中文\" }");
    assert_eq!(next["input"][3]["arguments"], "{\"n\":1.00}");
    assert_eq!(next["input"][2]["call_id"], next["input"][5]["call_id"]);
    assert_eq!(next["input"][3]["call_id"], next["input"][4]["call_id"]);
    assert_eq!(next["input"][4]["output"], "原样");
    assert_eq!(next["input"][5]["output"], "找到");

    let (chunks, wire) = bridged_responses(&[
        json!({"type":"response.created","response":{"id":"resp_2","model":"api","status":"in_progress"}}),
        json!({"type":"response.output_text.delta","output_index":0,"item_id":"msg_2","content_index":0,"delta":"已找到资料"}),
        json!({"type":"response.completed","response":{"id":"resp_2","model":"api","status":"completed",
            "output":[{"type":"message","id":"msg_2","role":"assistant","status":"completed",
                "content":[{"type":"output_text","text":"已找到资料","annotations":[]}]}],
            "usage":{"input_tokens":18,"output_tokens":4,"total_tokens":22}}}),
    ]).await;
    assert!(wire.contains("已找到资料"));
    assert_ne!(chunks[0]["id"], completion_id);
    assert_eq!(chunks.last().unwrap()["choices"][0]["finish_reason"], "stop");
    assert_eq!(chunks.last().unwrap()["usage"]["total_tokens"], 22);
    assert!(wire.ends_with("data: [DONE]\n\n"));
}

#[test]
fn acp_bound_chat_responses_tool_roundtrip_rejects_unverified_calls() {
    let events = responses_tool_turn();
    let mut wrong_fragment = events.clone();
    wrong_fragment
        .iter_mut()
        .find(|event| event["type"] == "response.function_call_arguments.delta")
        .unwrap()["item_id"] = "fc_2".into();
    let mut wrong_delta = events.clone();
    wrong_delta
        .iter_mut()
        .find(|event| event["type"] == "response.function_call_arguments.delta")
        .unwrap()["delta"] = "{ \"changed\":".into();
    let mut wrong_terminal = events.clone();
    wrong_terminal.last_mut().unwrap()["response"]["output"][2]["call_id"] = "changed".into();
    let mut wrong_arguments = events.clone();
    wrong_arguments.last_mut().unwrap()["response"]["output"][3]["arguments"] = "{\"n\":1}".into();
    let mut open_tool = events.clone();
    open_tool.remove(open_tool.len() - 2);
    let mut partial_call = events.clone();
    partial_call.last_mut().unwrap()["response"]["output"][2]["status"] = "incomplete".into();
    let mut wrong_usage = events.clone();
    wrong_usage.last_mut().unwrap()["response"]["usage"]["total_tokens"] = 19.into();
    let mut trailing = events.clone();
    trailing.push(events[1].clone());
    let mut foreign_metadata = events.clone();
    foreign_metadata.iter_mut().find(|event| event["type"] == "response.metadata").unwrap()["response_id"] =
        "another-response".into();
    let mut metadata_error = events.clone();
    metadata_error.iter_mut().find(|event| event["type"] == "response.metadata").unwrap()["error"] =
        json!({"code":"server_error"});
    let truncated = events[..events.len() - 1].to_vec();
    for events in [
        wrong_fragment,
        wrong_delta,
        wrong_terminal,
        wrong_arguments,
        open_tool,
        partial_call,
        wrong_usage,
        trailing,
        foreign_metadata,
        metadata_error,
        truncated,
    ] {
        let mut decoder = Decoder::new(P::Responses, "bound".into());
        let result = decoder.push(responses_wire(&events).as_bytes()).and_then(|out| {
            assert!(!out.contains("tool_calls"));
            assert!(!out.contains("[DONE]"));
            decoder.finish()
        });
        assert_eq!(result, Err(BAD));
    }
}

#[test]
fn acp_bound_chat_responses_tool_roundtrip_rejects_state_that_chat_cannot_replay() {
    let events = responses_tool_turn();
    for item in [
        json!({"type":"reasoning","id":"rs_1","summary":[],"encrypted_content":"opaque"}),
        json!({"type":"reasoning","id":"rs_1","summary":[],"content":[{"type":"reasoning_text","text":"opaque"}]}),
        json!({"type":"reasoning","id":"rs_1","summary":[{"type":"summary_text","text":"summary"}]}),
        json!({"type":"reasoning","id":"rs_1","summary":[],"signature":"opaque"}),
        json!({"type":"web_search_call","id":"ws_1","status":"completed"}),
    ] {
        let mut streamed = events.clone();
        streamed[2]["item"] = item.clone();
        assert!(
            Decoder::new(P::Responses, "bound".into())
                .push(responses_wire(&streamed).as_bytes())
                .is_err()
        );
        let mut native = events.last().unwrap()["response"].clone();
        native["output"][0] = item;
        assert_eq!(
            crate::protocol_bridge::response(P::Responses, &native),
            Err(StatusCode::UNPROCESSABLE_ENTITY)
        );
    }
    let mut reasoning_event = events.clone();
    reasoning_event.insert(
        2,
        json!({"type":"response.reasoning_summary_text.delta","item_id":"rs_1",
        "output_index":0,"summary_index":0,"delta":"summary"}),
    );
    assert!(
        Decoder::new(P::Responses, "bound".into())
            .push(responses_wire(&reasoning_event).as_bytes())
            .is_err()
    );
    let mut request = json!({"model":"api","messages":[{"role":"user","content":"查资料"}],
        "tools":[{"type":"web_search"}]});
    assert_eq!(
        crate::protocol_bridge::request(P::Responses, &request),
        Err(StatusCode::UNPROCESSABLE_ENTITY)
    );
    request.as_object_mut().unwrap().remove("tools");
    request["messages"][0]["signature"] = "opaque".into();
    assert_eq!(
        crate::protocol_bridge::request(P::Responses, &request),
        Err(StatusCode::UNPROCESSABLE_ENTITY)
    );
}

#[test]
fn messages_5000_text_deltas_accumulate_and_preserve_observer_fields() {
    const DELTAS: usize = 5_000;
    let mut decoder = Decoder::new(P::Messages, "bound".into());
    let mut input = String::with_capacity(DELTAS * 96 + 512);
    input.push_str(&frame(json!({
        "type": "message_start",
        "message": {
            "id": "msg_5000",
            "type": "message",
            "role": "assistant",
            "model": "api",
            "usage": {"input_tokens": 17, "output_tokens": 0},
            "content": []
        }
    })));
    input.push_str(&frame(json!({
        "type": "content_block_start",
        "index": 0,
        "content_block": {"type": "text", "text": ""}
    })));
    let delta_frame = frame(json!({
        "type": "content_block_delta",
        "index": 0,
        "delta": {"type": "text_delta", "text": "x"}
    }));
    for _ in 0..DELTAS {
        input.push_str(&delta_frame);
    }
    input.push_str(&frame(json!({"type": "content_block_stop", "index": 0})));
    input.push_str(&frame(json!({
        "type": "message_delta",
        "delta": {"stop_reason": "end_turn"},
        "usage": {"output_tokens": DELTAS}
    })));
    input.push_str(&frame(json!({"type": "message_stop"})));

    let emitted = decoder.push(input.as_bytes()).expect("push 5000 text deltas");
    let tail = decoder.finish().expect("finish 5000 text deltas");

    assert_eq!(decoder.observer.actual_model(), Some("api"));
    let mut accumulated = String::new();
    for data in emitted
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .filter(|data| *data != "[DONE]")
    {
        let chunk: Value = serde_json::from_str(data).unwrap();
        if let Some(content) = chunk["choices"][0]["delta"]["content"].as_str() {
            accumulated.push_str(content);
        }
    }
    assert_eq!(accumulated.len(), DELTAS);
    assert!(accumulated.bytes().all(|byte| byte == b'x'));
    assert!(tail.ends_with("data: [DONE]\n\n"));
    let terminal: Value = serde_json::from_str(
        tail.lines()
            .filter_map(|line| line.strip_prefix("data: "))
            .find(|data| *data != "[DONE]")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(terminal["choices"][0]["finish_reason"], "stop");
    assert_eq!(
        terminal["usage"],
        json!({"prompt_tokens": 17, "completion_tokens": DELTAS, "total_tokens": 17 + DELTAS})
    );
}

#[test]
fn stream_observer_push_matches_observe_parsed_event_across_protocols() {
    use crate::stream_observer::StreamObserver;

    let chat_frames = vec![
        (
            None,
            Some(
                json!({"id":"c1","object":"chat.completion.chunk","model":"api","choices":[{"index":0,"delta":{"role":"assistant","content":"你好"}}]}),
            ),
        ),
        (
            None,
            Some(
                json!({"id":"c1","object":"chat.completion.chunk","model":"api","choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}),
            ),
        ),
        (None, None),
    ];
    let messages_frames = vec![
        (
            Some("message_start"),
            Some(
                json!({"type":"message_start","message":{"id":"m","type":"message","role":"assistant","model":"api","usage":{"input_tokens":2,"output_tokens":0},"content":[]}}),
            ),
        ),
        (
            Some("content_block_start"),
            Some(
                json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
            ),
        ),
        (
            Some("content_block_delta"),
            Some(
                json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"你好"}}),
            ),
        ),
        (Some("content_block_stop"), Some(json!({"type":"content_block_stop","index":0}))),
        (
            Some("message_delta"),
            Some(
                json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":3}}),
            ),
        ),
        (Some("message_stop"), Some(json!({"type":"message_stop"}))),
    ];
    let responses_frames = vec![
        (
            Some("response.created"),
            Some(
                json!({"type":"response.created","response":{"model":"api","status":"in_progress"}}),
            ),
        ),
        (
            Some("response.output_text.delta"),
            Some(json!({"type":"response.output_text.delta","delta":"你好"})),
        ),
        (
            Some("response.completed"),
            Some(
                json!({"type":"response.completed","response":{"id":"r","model":"api","status":"completed","output":[],"usage":{"input_tokens":2,"output_tokens":3}}}),
            ),
        ),
    ];
    let gemini_frames = vec![
        (
            None,
            Some(
                json!({"modelVersion":"api","candidates":[{"index":0,"content":{"role":"model","parts":[{"text":"你好"}]}}]}),
            ),
        ),
        (
            None,
            Some(
                json!({"modelVersion":"api","candidates":[{"index":0,"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":2,"candidatesTokenCount":3}}),
            ),
        ),
    ];

    for (protocol, frames) in [
        (P::Chat, chat_frames),
        (P::Messages, messages_frames),
        (P::Responses, responses_frames),
        (P::Gemini, gemini_frames),
    ] {
        let mut raw_wire = String::new();
        for (event_name, payload) in &frames {
            if let Some(event_name) = event_name {
                raw_wire.push_str(&format!("event: {event_name}\n"));
            }
            match payload {
                Some(value) => raw_wire.push_str(&format!("data: {value}\n\n")),
                None => raw_wire.push_str("data: [DONE]\n\n"),
            }
        }

        let mut via_push = StreamObserver::new(protocol);
        let push_update = via_push.push(raw_wire.as_bytes()).expect("push observer");
        via_push.finish().expect("push finish");

        let mut via_parsed = StreamObserver::new(protocol);
        let mut parsed_text = 0;
        let mut parsed_completed = false;
        for (event_name, payload) in &frames {
            let update = match payload {
                Some(value) => {
                    via_parsed.observe_parsed_event(*event_name, value).expect("parsed observer")
                }
                None => via_parsed.observe_done(*event_name).expect("parsed done"),
            };
            parsed_text += update.text_events;
            parsed_completed = update.completed;
        }
        via_parsed.check_trailing(false).expect("no trailing");
        via_parsed.finish().expect("parsed finish");

        assert_eq!(parsed_text, push_update.text_events, "{protocol:?}");
        assert_eq!(parsed_completed, push_update.completed, "{protocol:?}");
        assert_eq!(via_parsed.actual_model(), via_push.actual_model(), "{protocol:?}");
        assert_eq!(via_parsed.actual_model(), Some("api"));
        if protocol != P::Gemini {
            assert!(via_parsed.check_trailing(true).is_err(), "{protocol:?}");
        }
    }

    let mut observer = StreamObserver::new(P::Messages);
    assert!(
        observer
            .observe_parsed_event(
                Some("wrong_event"),
                &json!({"type":"message_start","message":{"role":"assistant","model":"api"}}),
            )
            .is_err()
    );
    assert!(observer.observe_parsed_event(Some("error"), &json!({"type":"ping"})).is_err());
}
