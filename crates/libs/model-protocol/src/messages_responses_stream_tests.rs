use super::messages_responses_stream::{Decoder, response_body};
use super::{messages_responses_request::to_responses, messages_responses_result::from_responses};
use axum::{
    body::{Body, Bytes, to_bytes},
    http::StatusCode,
    response::Response,
};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

fn created() -> Value {
    json!({"type":"response.created","response":{"id":"resp_43"}})
}
fn terminal(output: Value) -> Value {
    json!({"type":"response.completed","response":{"id":"resp_43","model":"upstream","status":"completed",
        "output":output,"usage":{"input_tokens":12,"output_tokens":4}}})
}
fn message(text: &str) -> Value {
    json!({"type":"message","id":"msg","role":"assistant","status":"completed",
        "content":[{"type":"output_text","text":text,"annotations":[]}]})
}
fn tool() -> Value {
    json!({"type":"function_call","id":"fc","call_id":"call_43","name":"lookup",
        "arguments":"{\"x\":1}","status":"completed"})
}
fn frame(decoder: &mut Decoder, value: Value) -> Vec<Value> {
    events(&decoder.frame(&value.to_string()).unwrap())
}
fn events(s: &str) -> Vec<Value> {
    s.lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|data| serde_json::from_str(data).unwrap())
        .collect()
}
fn wire(value: Value) -> String {
    format!("data: {value}\n\n")
}

async fn converted_events(frames: impl IntoIterator<Item = Value>) -> Vec<Value> {
    let upstream = frames
        .into_iter()
        .map(|frame| format!("event: {}\r\ndata: {frame}\r\n\r\n", frame["type"].as_str().unwrap()))
        .collect::<String>();
    let chunks = upstream
        .as_bytes()
        .chunks(17)
        .map(|chunk| Ok::<_, std::io::Error>(Bytes::copy_from_slice(chunk)))
        .collect::<Vec<_>>();
    let response = Response::builder()
        .header("content-type", "text/event-stream")
        .body(Body::from_stream(futures_util::stream::iter(chunks)))
        .unwrap();
    let response =
        response_body(response, "selected".into(), CancellationToken::new()).await.unwrap();
    let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
    events(std::str::from_utf8(&bytes).unwrap())
}

#[tokio::test]
async fn response_metadata_does_not_interrupt_messages_stream() {
    let metadata = json!({
        "type": "response.metadata",
        "response_id": "resp_43",
        "metadata": {},
        "error": null,
    });
    let events =
        converted_events([created(), metadata, terminal(json!([message("answer")]))]).await;
    assert_eq!(events.last().unwrap()["type"], "message_stop");
    assert_eq!(assistant_blocks(&events)[0]["text"], "answer");

    let mut decoder = Decoder::new("selected".into());
    frame(&mut decoder, created());
    for invalid in [
        json!({"type":"response.metadata","response_id":"other"}),
        json!({"type":"response.metadata","response_id":"resp_43","error":{"code":"server_error"}}),
    ] {
        assert_eq!(decoder.frame(&invalid.to_string()), Err(StatusCode::BAD_GATEWAY));
    }
}

fn assistant_blocks(events: &[Value]) -> Vec<Value> {
    let mut content = Vec::<Value>::new();
    let mut arguments = Vec::<String>::new();
    let mut closed = Vec::<bool>::new();
    for event in events {
        match event["type"].as_str().unwrap() {
            "message_start" | "message_delta" | "message_stop" => {}
            "content_block_start" => {
                assert_eq!(event["index"], content.len());
                content.push(event["content_block"].clone());
                arguments.push(String::new());
                closed.push(false);
            }
            kind => {
                let index = event["index"].as_u64().unwrap() as usize;
                assert!(!closed[index]);
                let block = &mut content[index];
                if kind == "content_block_stop" {
                    if block["type"] == "tool_use" {
                        block["input"] = serde_json::from_str(&arguments[index]).unwrap();
                    }
                    closed[index] = true;
                    continue;
                }
                assert_eq!(kind, "content_block_delta");
                let delta = &event["delta"];
                match delta["type"].as_str().unwrap() {
                    "text_delta" => {
                        block["text"] = format!(
                            "{}{}",
                            block["text"].as_str().unwrap(),
                            delta["text"].as_str().unwrap()
                        )
                        .into();
                    }
                    "thinking_delta" => {
                        block["thinking"] = delta["thinking"].clone();
                    }
                    "signature_delta" => {
                        assert!(block["signature"].is_null() || block["signature"] == "");
                        block["signature"] = delta["signature"].clone();
                    }
                    "input_json_delta" => {
                        arguments[index].push_str(delta["partial_json"].as_str().unwrap());
                    }
                    other => panic!("unexpected delta {other}"),
                }
            }
        }
    }
    assert!(closed.into_iter().all(|block| block));
    content
}

#[tokio::test]
async fn acp_bound_messages_responses_tool_roundtrip() {
    let mut messages = json!({
        "model":"selected","max_tokens":128,"stream":true,
        "system":[{"type":"text","text":"x-anthropic-billing-header: fixture\n\nFollow rules"},
            {"type":"text","text":"Use the available tools.","cache_control":{"type":"ephemeral"}}],
        "tools":[{"name":"lookup","description":"Read a value","input_schema":{"type":"object"}}],
        "tool_choice":{"type":"auto"},
        "messages":[{"role":"user","content":[{"type":"text","text":"Find the values."}]}]
    });
    let initial = to_responses(&messages).unwrap();
    assert_eq!(initial["instructions"], "Follow rules\nUse the available tools.");
    assert_eq!(initial["max_output_tokens"], 128);
    assert_eq!(initial["model"], "selected");
    assert_eq!(initial["stream"], true);
    assert_eq!(initial["store"], false);
    assert_eq!(initial["tools"][0]["type"], "function");

    let reasoning = json!({"type":"reasoning","id":"rs_fixture","status":"completed",
        "summary":[{"type":"summary_text","text":"检查"}],"encrypted_content":"opaque-fixture"});
    let mut second_tool = tool();
    second_tool["id"] = json!("fc_next");
    second_tool["call_id"] = json!("call_next");
    second_tool["arguments"] = json!("{\"x\":2}");
    let first_terminal = terminal(json!([message("I will look."), tool(), reasoning, second_tool]));
    let first = converted_events([
        created(),
        json!({"type":"response.output_item.added","output_index":0,
            "item":{"type":"message","id":"msg","role":"assistant","status":"in_progress","content":[]}}),
        json!({"type":"response.output_text.delta","item_id":"msg","output_index":0,
            "content_index":0,"delta":"I will "}),
        json!({"type":"response.output_item.done","output_index":0,"item":message("I will look.")}),
        json!({"type":"response.output_item.added","output_index":1,
            "item":{"type":"function_call","id":"fc","call_id":"call_43","name":"lookup","arguments":"","status":"in_progress"}}),
        json!({"type":"response.function_call_arguments.delta","output_index":1,
            "item_id":"fc","delta":"{\"x\":"}),
        json!({"type":"response.function_call_arguments.delta","output_index":1,
            "item_id":"fc","delta":"1}"}),
        json!({"type":"response.output_item.done","output_index":1,"item":tool()}),
        json!({"type":"response.output_item.added","output_index":2,
            "item":{"type":"reasoning","id":"rs_fixture","summary":[]}}),
        json!({"type":"response.reasoning_summary_text.delta","output_index":2,
            "item_id":"rs_fixture","summary_index":0,"delta":"检查"}),
        json!({"type":"response.output_item.done","output_index":2,"item":reasoning}),
        first_terminal.clone(),
    ]).await;
    assert_eq!(first[0]["message"]["model"], "selected");
    assert_eq!(first[first.len() - 2]["delta"]["stop_reason"], "tool_use");
    assert_eq!(first.last().unwrap()["type"], "message_stop");
    let assistant = assistant_blocks(&first);
    let one_shot = from_responses(&first_terminal["response"], "selected").unwrap();
    assert_eq!(json!(assistant), one_shot["content"]);
    assert_eq!(assistant[1]["id"], "call_43");
    assert_eq!(assistant[2]["thinking"], "检查");
    assert!(assistant[2]["signature"].is_string());
    assert_eq!(assistant[3]["id"], "call_next");

    messages["messages"].as_array_mut().unwrap().extend([
        json!({"role":"assistant","content":assistant}),
        json!({"role":"user","content":[
            {"type":"tool_result","tool_use_id":"call_43","content":[{"type":"text","text":"value 1"}]},
            {"type":"tool_result","tool_use_id":"call_next","content":"value 2"},
            {"type":"text","text":"Summarize the values."}
        ]}),
    ]);
    let continuation = to_responses(&messages).unwrap();
    let input = continuation["input"].as_array().unwrap();
    assert_eq!(continuation["instructions"], initial["instructions"]);
    assert_eq!(continuation["max_output_tokens"], initial["max_output_tokens"]);
    assert_eq!(
        &input[..2],
        &[
            initial["input"][0].clone(),
            json!({"type":"message","role":"assistant","content":"I will look."}),
        ]
    );
    assert_eq!(input[2]["call_id"], "call_43");
    assert_eq!(input[2]["arguments"], "{\"x\":1}");
    assert_eq!(
        input[3],
        json!({"type":"reasoning","id":"rs_fixture",
        "summary":[{"type":"summary_text","text":"检查"}],"encrypted_content":"opaque-fixture"})
    );
    assert_eq!(input[4]["call_id"], "call_next");
    assert_eq!(input[4]["arguments"], "{\"x\":2}");
    assert_eq!(
        &input[5..7],
        &[
            json!({"type":"function_call_output","call_id":"call_43","output":"value 1"}),
            json!({"type":"function_call_output","call_id":"call_next","output":"value 2"}),
        ]
    );
    assert_eq!(input[7]["content"][0]["text"], "Summarize the values.");
    assert_eq!(input.len(), 8);

    let mut end = terminal(
        json!([{"type":"message","id":"msg_next","role":"assistant","status":"incomplete",
        "content":[{"type":"output_text","text":"值一"},{"type":"output_text","text":"、值二"}]}]),
    );
    end["type"] = json!("response.incomplete");
    end["response"]["id"] = json!("resp_next");
    end["response"]["status"] = json!("incomplete");
    end["response"]["incomplete_details"] = json!({"reason":"max_output_tokens"});
    let second =
        converted_events([json!({"type":"response.created","response":{"id":"resp_next"}}), end])
            .await;
    assert_eq!(second[second.len() - 2]["delta"]["stop_reason"], "max_tokens");
    assert_eq!(second.last().unwrap()["type"], "message_stop");
    assert_eq!(
        assistant_blocks(&second),
        [json!({"type":"text","text":"值一"}), json!({"type":"text","text":"、值二"}),]
    );

    let mut invalid = messages.clone();
    invalid["messages"][2]["content"][1]["tool_use_id"] = json!("unrelated_call");
    assert_eq!(to_responses(&invalid), Err(StatusCode::BAD_REQUEST));
    messages["messages"][1]["content"][2]["signature"] = json!("unknown-native-signature");
    assert_eq!(to_responses(&messages), Err(StatusCode::UNPROCESSABLE_ENTITY));
    let failure = converted_events([
        created(),
        json!({"type":"response.failed","response":{"id":"resp_43","status":"failed",
            "error":{"code":"server_error","message":"private upstream payload"}}}),
    ])
    .await;
    assert_eq!(failure.last().unwrap()["type"], "error");
    assert!(!failure.iter().any(|event| event["type"] == "message_stop"));
    assert!(!json!(failure).to_string().contains("private upstream payload"));
}

#[test]
fn cc_route_043_messages_responses_stream_expected_behavior() {
    let mut d = Decoder::new("client".into());
    let start = frame(&mut d, created());
    assert_eq!(start[0]["message"]["model"], "client");
    frame(
        &mut d,
        json!({"type":"response.output_item.added","output_index":0,
        "item":{"type":"message","id":"msg","role":"assistant","content":[]}}),
    );
    let delta = frame(
        &mut d,
        json!({"type":"response.output_text.delta","output_index":0,
        "content_index":0,"item_id":"msg","delta":"你"}),
    );
    assert_eq!(delta[0]["type"], "content_block_start");
    // Text waits for the authoritative snapshot, which owns URL citations.
    assert_eq!(delta.len(), 1);
    let end = frame(&mut d, terminal(json!([message("你好")])));
    assert_eq!(end[0]["delta"]["text"], "你好");
    assert_eq!(end[1], json!({"type":"content_block_stop","index":0}));
    assert_eq!(end[2]["delta"]["stop_reason"], "end_turn");
    assert_eq!(end[2]["usage"], json!({"input_tokens":12,"output_tokens":4}));
    assert_eq!(end[3]["type"], "message_stop");
    assert!(d.done);
}

#[test]
fn cc_route_043_parallel_tool_and_reasoning_indices_remain_stable() {
    let mut d = Decoder::new("client".into());
    frame(&mut d, created());
    // Arrival order differs from output order, and output indices are not Messages indices.
    let mut added_tool = tool();
    added_tool["arguments"] = json!("");
    added_tool["status"] = json!("in_progress");
    let mut out = frame(
        &mut d,
        json!({"type":"response.output_item.added","output_index":1,"item":added_tool}),
    );
    assert_eq!(out[0]["content_block"]["id"], "call_43");
    let reasoning = json!({"type":"reasoning","id":"r","encrypted_content":"opaque-fixture",
        "summary":[{"type":"summary_text","text":"think"}]});
    frame(
        &mut d,
        json!({"type":"response.output_item.added","output_index":0,
        "item":{"type":"reasoning","id":"r","summary":[]}}),
    );
    out.extend(frame(
        &mut d,
        json!({"type":"response.reasoning_summary_text.delta",
        "output_index":0,"summary_index":0,"delta":"think"}),
    ));
    out.extend(frame(
        &mut d,
        json!({"type":"response.function_call_arguments.delta",
        "output_index":1,"delta":"{\"x\":"}),
    ));
    out.extend(frame(
        &mut d,
        json!({"type":"response.function_call_arguments.delta",
        "output_index":1,"delta":"1}"}),
    ));
    // No arguments.done or output_item.done: terminal must close every open block.
    out.extend(frame(&mut d, terminal(json!([reasoning, tool()]))));
    let starts: Vec<_> = out.iter().filter(|e| e["type"] == "content_block_start").collect();
    assert_eq!(starts.len(), 2);
    assert_eq!(starts[0]["index"], 0);
    assert_eq!(starts[1]["index"], 1);
    assert_eq!(starts[1]["content_block"]["type"], "thinking");
    for delta in out.iter().filter(|e| e["delta"]["type"] == "input_json_delta") {
        assert_eq!(delta["index"], 0);
    }
    let stops: Vec<_> = out.iter().filter(|e| e["type"] == "content_block_stop").collect();
    assert_eq!(stops.len(), 2);
    assert!(stops.iter().any(|e| e["index"] == 0));
    assert!(stops.iter().any(|e| e["index"] == 1));
    assert_eq!(out[out.len() - 2]["delta"]["stop_reason"], "tool_use");
}

#[test]
fn cc_route_043_done_snapshots_do_not_duplicate_or_reopen_blocks() {
    let mut d = Decoder::new("m".into());
    frame(&mut d, created());
    frame(
        &mut d,
        json!({"type":"response.output_item.added","output_index":0,"item":{
        "type":"function_call","id":"fc","call_id":"call_43","name":"lookup","arguments":""}}),
    );
    let done = frame(
        &mut d,
        json!({"type":"response.function_call_arguments.done","output_index":0,"arguments":"{\"x\":1}"}),
    );
    assert_eq!(done.len(), 2);
    assert_eq!(done[1]["type"], "content_block_stop");
    assert!(
        frame(&mut d, json!({"type":"response.output_item.done","output_index":0,"item":tool()}))
            .is_empty()
    );
    let end = frame(&mut d, terminal(json!([tool()])));
    assert_eq!(end.len(), 2);
}

#[test]
fn cc_route_043_only_emits_reasoning_with_replayable_ciphertext() {
    let unsigned = json!({"type":"reasoning","id":"r","summary":[
        {"type":"summary_text","text":"public summary"}
    ]});
    let response = terminal(json!([unsigned, message("answer")]));
    let out = frame(&mut Decoder::new("m".into()), response.clone());
    let expected = json!([{"type":"text","text":"answer"}]);
    assert_eq!(json!(assistant_blocks(&out)), expected);
    assert_eq!(from_responses(&response["response"], "m").unwrap()["content"], expected);

    let signed = json!({"type":"reasoning","id":"r","summary":[],
        "encrypted_content":"opaque-fixture"});
    let mut decoder = Decoder::new("m".into());
    frame(&mut decoder, created());
    let out = frame(
        &mut decoder,
        json!({"type":"response.output_item.done","output_index":0,"item":signed}),
    );
    let content = assistant_blocks(&out);
    assert_eq!(content[0]["thinking"], "");
    assert!(content[0]["signature"].as_str().is_some_and(|signature| !signature.is_empty()));
    let mut changed = signed;
    changed["encrypted_content"] = json!("changed");
    assert_eq!(
        decoder.frame(&terminal(json!([changed, message("answer")])).to_string()),
        Err(StatusCode::BAD_GATEWAY),
    );
}

#[test]
fn cc_route_043_incomplete_and_failed_have_distinct_endings() {
    let mut value = terminal(json!([message("partial")]));
    value["type"] = json!("response.incomplete");
    value["response"]["status"] = json!("incomplete");
    value["response"]["output"][0]["status"] = json!("incomplete");
    value["response"]["incomplete_details"] = json!({"reason":"max_output_tokens"});
    let end = frame(&mut Decoder::new("m".into()), value.clone());
    assert_eq!(end[end.len() - 2]["delta"]["stop_reason"], "max_tokens");
    value["response"]["incomplete_details"]["reason"] = json!("content_filter");
    assert_eq!(Decoder::new("m".into()).frame(&value.to_string()), Err(StatusCode::BAD_GATEWAY));
    for ty in ["response.failed", "error", "response.cancelled"] {
        assert!(
            Decoder::new("m".into())
                .frame(&json!({"type":ty,"error":{"message":"private"}}).to_string())
                .is_err()
        );
    }
}

#[test]
fn cc_route_043_malformed_tools_and_conflicting_snapshots_fail_closed() {
    for arguments in ["{", "[]", "null"] {
        let mut bad = tool();
        bad["arguments"] = json!(arguments);
        assert!(Decoder::new("m".into()).frame(&terminal(json!([bad])).to_string()).is_err());
    }
    let mut partial = tool();
    partial["status"] = json!("incomplete");
    let mut partial_decoder = Decoder::new("m".into());
    frame(&mut partial_decoder, created());
    assert_eq!(
        partial_decoder.frame(
            &json!({"type":"response.output_item.done","output_index":0,"item":partial})
                .to_string()
        ),
        Err(StatusCode::BAD_GATEWAY),
    );
    let mut d = Decoder::new("m".into());
    frame(&mut d, created());
    frame(
        &mut d,
        json!({"type":"response.output_item.added","output_index":0,
        "item":{"type":"message","id":"msg","content":[]}}),
    );
    frame(
        &mut d,
        json!({"type":"response.output_text.delta","output_index":0,"content_index":0,"delta":"first"}),
    );
    assert!(d.frame(&terminal(json!([message("different")])).to_string()).is_err());
    assert!(d.frame(&json!({"type":"response.output_text.delta","output_index":0,"content_index":0,"item_id":"wrong","delta":"x"}).to_string()).is_err());
}

#[test]
fn cc_route_043_fragmented_utf8_and_terminal_trailing_bytes() {
    let wire = wire(terminal(json!([message("你好")])));
    let mut d = Decoder::new("m".into());
    let mut out = String::new();
    for byte in wire.as_bytes() {
        out.push_str(&d.push(&[*byte]).unwrap());
    }
    assert!(d.done);
    assert!(out.contains("你好"));
    assert!(d.push(b"\xff\n").unwrap().is_empty());
}

#[tokio::test]
async fn cc_route_043_disconnect_and_failure_emit_error_without_success() {
    for wire in [
        wire(created()),
        wire(created())
            + &wire(
                json!({"type":"response.failed","response":{"error":{"message":"private upstream payload"}}}),
            ),
    ] {
        let response = Response::builder()
            .header("content-type", "text/event-stream")
            .body(Body::from(wire))
            .unwrap();
        let response = response_body(response, "m".into(), CancellationToken::new()).await.unwrap();
        let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
        let out = std::str::from_utf8(&bytes).unwrap();
        let events = events(out);
        assert_eq!(events.last().unwrap()["type"], "error");
        assert!(!events.iter().any(|e| e["type"] == "message_stop"));
        assert!(!out.contains("private upstream payload"));
    }
}

#[test]
fn cc_route_043_terminal_only_refusal_and_cache_accounting() {
    let mut end = terminal(json!([{"type":"message","role":"assistant","content":[
        {"type":"refusal","refusal":"declined"}]}]));
    end["response"]["usage"]["input_tokens_details"] =
        json!({"cached_tokens":5,"cache_write_tokens":2});
    let out = frame(&mut Decoder::new("client".into()), end);
    assert_eq!(out[2]["delta"]["text"], "declined");
    assert_eq!(
        out[out.len() - 2]["usage"],
        json!({"input_tokens":5,"output_tokens":4,
        "cache_read_input_tokens":5,"cache_creation_input_tokens":2})
    );
}

#[tokio::test]
async fn cc_route_043_successful_response_body_and_cancellation() {
    let response = Response::builder()
        .header("content-type", "text/event-stream")
        .body(Body::from(wire(created()) + &wire(terminal(json!([message("answer")])))))
        .unwrap();
    let converted =
        response_body(response, "client".into(), CancellationToken::new()).await.unwrap();
    let bytes = to_bytes(converted.into_body(), 65536).await.unwrap();
    let out = events(std::str::from_utf8(&bytes).unwrap());
    assert_eq!(out.first().unwrap()["type"], "message_start");
    assert_eq!(out.last().unwrap()["type"], "message_stop");
    assert!(!out.iter().any(|event| event["type"] == "error"));

    let cancel = CancellationToken::new();
    cancel.cancel();
    let response = Response::builder()
        .header("content-type", "text/event-stream")
        .body(Body::from_stream(futures_util::stream::pending::<
            Result<axum::body::Bytes, std::io::Error>,
        >()))
        .unwrap();
    let converted = response_body(response, "client".into(), cancel).await.unwrap();
    assert!(to_bytes(converted.into_body(), 65536).await.unwrap().is_empty());
}
