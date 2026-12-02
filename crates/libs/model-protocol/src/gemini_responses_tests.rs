use super::{gemini, gemini_stream, protocol_bridge, protocol_bridge_stream};
use axum::{body::to_bytes, http::StatusCode};
use futures_util::StreamExt;
use model_protocols::ModelProtocol;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const MODEL: &str = "bound-model";

fn request(body: &Value) -> Result<Value, StatusCode> {
    let chat = gemini::to_chat(body)?;
    protocol_bridge::request(ModelProtocol::Responses, &chat)
}

fn first_request() -> Value {
    json!({
        "model": MODEL, "stream": true,
        "systemInstruction":{"parts":[{"text":"Use "},{"text":"the lookup tool."}]},
        "contents":[{"role":"user","parts":[{"text":"查询杭州和上海。"}]}],
        "tools":[{"functionDeclarations":[{"name":"lookup","parameters":{
            "type":"OBJECT","properties":{"city":{"type":"STRING"}},"required":["city"]
        }}]}],
        "toolConfig":{"functionCallingConfig":{"mode":"ANY","allowedFunctionNames":["lookup"]}}
    })
}

fn message(text: &str) -> Value {
    json!({"type":"message","id":"msg_fixture","status":"completed","role":"assistant",
        "content":[{"type":"output_text","text":text,"annotations":[],"logprobs":[]}]})
}

fn final_response(output: Vec<Value>) -> Value {
    json!({"id":"resp_fixture","model":"upstream-model","status":"completed",
        "output":output,"usage":{"input_tokens":8,"output_tokens":5,"total_tokens":13}})
}

fn tool_response() -> Value {
    final_response(vec![
        message("正在查询。"),
        json!({"type":"function_call","status":"completed","id":"fc_a","call_id":"call_a",
            "name":"lookup","arguments":r#"{"city":"杭州"}"#}),
        json!({"type":"function_call","status":"completed","id":"fc_b","call_id":"call_b",
            "name":"lookup","arguments":r#"{"city":"上海"}"#}),
    ])
}

fn created() -> Value {
    json!({"type":"response.created","response":{"model":"upstream-model","status":"in_progress"}})
}

fn text_output(text: &str) -> [Value; 6] {
    let item = message(text);
    [
        json!({"type":"response.output_item.added","output_index":0,"item":{
            "type":"message","id":"msg_fixture","status":"in_progress","role":"assistant","content":[]
        }}),
        json!({"type":"response.content_part.added","item_id":"msg_fixture","output_index":0,
            "content_index":0,"part":{"type":"output_text","text":"","annotations":[],"logprobs":[]}}),
        json!({"type":"response.output_text.delta","item_id":"msg_fixture","output_index":0,
            "content_index":0,"delta":text,"logprobs":[]}),
        json!({"type":"response.output_text.done","item_id":"msg_fixture","output_index":0,
            "content_index":0,"text":text,"logprobs":[]}),
        json!({"type":"response.content_part.done","item_id":"msg_fixture","output_index":0,
            "content_index":0,"part":item["content"][0]}),
        json!({"type":"response.output_item.done","output_index":0,"item":item}),
    ]
}

fn tool_output(reply: &Value) -> Vec<Value> {
    let mut wire = vec![created()];
    wire.extend(text_output("正在查询。"));
    wire.extend([
        json!({"type":"response.output_item.added","output_index":1,"item":{
            "type":"function_call","status":"in_progress","id":"fc_a","call_id":"call_a","name":"lookup","arguments":""
        }}),
        json!({"type":"response.function_call_arguments.delta","item_id":"fc_a","output_index":1,"delta":"{\"city\":"}),
        json!({"type":"response.output_item.added","output_index":2,"item":{
            "type":"function_call","status":"in_progress","id":"fc_b","call_id":"call_b","name":"lookup","arguments":""
        }}),
        json!({"type":"response.function_call_arguments.delta","item_id":"fc_b","output_index":2,"delta":r#"{"city":"上海"}"#}),
        json!({"type":"response.function_call_arguments.delta","item_id":"fc_a","output_index":1,"delta":r#""杭州"}"#}),
    ]);
    for index in [2_usize, 1] {
        let item = &reply["output"][index];
        wire.push(json!({"type":"response.function_call_arguments.done","item_id":item["id"],
            "output_index":index,"arguments":item["arguments"],"name":item["name"]}));
        wire.push(json!({"type":"response.output_item.done","output_index":index,"item":item}));
    }
    wire
}

fn terminal(response: Value) -> Value {
    json!({"type":format!("response.{}", response["status"].as_str().unwrap()),"response":response})
}

async fn stream(frames: Vec<Value>, cancel: CancellationToken) -> axum::response::Response {
    let wire: String = frames
        .into_iter()
        .enumerate()
        .map(|(sequence, mut frame)| {
            frame["sequence_number"] = sequence.into();
            format!("event: {}\r\ndata: {frame}\r\n\r\n", frame["type"].as_str().unwrap())
        })
        .collect();
    let chunks = wire
        .into_bytes()
        .into_iter()
        .map(|byte| Ok::<_, std::io::Error>(axum::body::Bytes::copy_from_slice(&[byte])));
    let upstream = reqwest::Response::from(
        axum::http::Response::builder()
            .header("content-type", "text/event-stream")
            .body(reqwest::Body::wrap_stream(futures_util::stream::iter(chunks)))
            .unwrap(),
    );
    let chat = protocol_bridge_stream::response(
        upstream,
        ModelProtocol::Responses,
        MODEL.into(),
        true,
        cancel.clone(),
    )
    .await
    .unwrap();
    gemini_stream::response(chat, MODEL.into(), true, false, cancel).await.unwrap()
}

async fn frames(response: axum::response::Response) -> Vec<Value> {
    let wire = to_bytes(response.into_body(), 65536).await.unwrap();
    std::str::from_utf8(&wire)
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|data| serde_json::from_str(data).unwrap())
        .collect()
}

#[tokio::test]
async fn acp_bound_gemini_responses_tool_roundtrip() {
    let mut initial = first_request();
    let outgoing = request(&initial).unwrap();
    assert_eq!(outgoing["model"], MODEL);
    assert_eq!(outgoing["stream"], true);
    assert_eq!(outgoing["store"], false);
    assert_eq!(
        outgoing["input"],
        json!([
            {"type":"message","role":"system","content":[{"type":"input_text","text":"Use the lookup tool."}]},
            {"type":"message","role":"user","content":[{"type":"input_text","text":"查询杭州和上海。"}]}
        ])
    );
    assert_eq!(outgoing["tools"][0]["parameters"]["properties"]["city"]["type"], "string");
    assert_eq!(outgoing["tool_choice"], json!({"type":"function","name":"lookup"}));

    let reply = tool_response();
    let mut wire = tool_output(&reply);
    wire.push(terminal(reply.clone()));
    let output = frames(stream(wire, CancellationToken::new()).await).await;
    assert_eq!(output.len(), 2);
    let candidate = &output[1]["candidates"][0];
    let parts = &candidate["content"]["parts"];
    assert_eq!(output[0]["candidates"][0]["content"]["parts"], json!([{"text":"正在查询。"}]));
    assert!(output[0]["candidates"][0].get("finishReason").is_none());
    assert_eq!(candidate["finishReason"], "STOP");
    assert_eq!(output[1]["modelVersion"], MODEL);
    assert_eq!(
        output[1]["usageMetadata"],
        json!({"promptTokenCount":8,"candidatesTokenCount":5,"totalTokenCount":13})
    );
    assert_eq!(
        parts,
        &json!([
            {"functionCall":{"id":"call_a","name":"lookup","args":{"city":"杭州"}}},
            {"functionCall":{"id":"call_b","name":"lookup","args":{"city":"上海"}}}
        ])
    );
    let chat = protocol_bridge::response(ModelProtocol::Responses, &reply).unwrap();
    let json_reply = gemini::from_chat(&chat, MODEL).unwrap();
    assert_eq!(
        &json_reply["candidates"][0]["content"]["parts"].as_array().unwrap()[1..],
        parts.as_array().unwrap().as_slice()
    );

    let history = initial["contents"].as_array_mut().unwrap();
    let mut model_parts = vec![output[0]["candidates"][0]["content"]["parts"][0].clone()];
    model_parts.extend(parts.as_array().unwrap().iter().cloned());
    history.push(json!({"role":"model","parts":model_parts}));
    let shanghai = json!({"result":{"temperature":18}});
    let hangzhou = json!({"result":{"temperature":19}});
    history.push(json!({"role":"user","parts":[
        {"functionResponse":{"id":"call_b","name":"lookup","response":shanghai}},
        {"functionResponse":{"id":"call_a","name":"lookup","response":hangzhou}},
        {"text":"总结结果。"}
    ]}));
    initial.as_object_mut().unwrap().remove("toolConfig");
    let replay = request(&initial).unwrap();
    assert_eq!(replay["input"].as_array().unwrap().len(), 8);
    assert_eq!(replay["input"][2]["role"], "assistant");
    assert_eq!(gemini::to_chat(&initial).unwrap()["messages"][2]["content"], "正在查询。");
    assert_eq!(
        replay["input"][3],
        json!({"type":"function_call","call_id":"call_a","name":"lookup",
        "arguments":r#"{"city":"杭州"}"#})
    );
    assert_eq!(
        replay["input"][4],
        json!({"type":"function_call","call_id":"call_b","name":"lookup",
        "arguments":r#"{"city":"上海"}"#})
    );
    assert_eq!(
        replay["input"][5],
        json!({"type":"function_call_output","call_id":"call_b","output":shanghai.to_string()})
    );
    assert_eq!(
        replay["input"][6],
        json!({"type":"function_call_output","call_id":"call_a","output":hangzhou.to_string()})
    );
    assert_eq!(replay["input"][7]["content"][0]["text"], "总结结果。");

    let mut wire = vec![created()];
    wire.extend(text_output("查询完成。"));
    wire.push(terminal(final_response(vec![message("查询完成。")])));
    let output = frames(stream(wire, CancellationToken::new()).await).await;
    assert_eq!(output[0]["candidates"][0]["content"]["parts"][0]["text"], "查询完成。");
    assert_eq!(output[1]["candidates"][0]["finishReason"], "STOP");
}

#[test]
fn acp_bound_gemini_responses_tool_roundtrip_legacy_ids() {
    let mut input = first_request();
    let history = input["contents"].as_array_mut().unwrap();
    history.push(json!({"role":"model","parts":[
        {"functionCall":{"name":"lookup"}},
        {"functionCall":{"id":"gemini_call_0","name":"other"}}
    ]}));
    history.push(json!({"role":"user","parts":[
        {"functionResponse":{"name":"lookup","response":{}}},
        {"functionResponse":{"id":"gemini_call_0","name":"other","response":{}}}
    ]}));
    let outgoing = request(&input).unwrap();
    let items = outgoing["input"].as_array().unwrap();
    assert_eq!(items[3]["call_id"], "gemini_call_0");
    assert_ne!(items[2]["call_id"], items[3]["call_id"]);
    assert_eq!(items[4]["call_id"], items[2]["call_id"]);
    assert_eq!(items[5]["call_id"], items[3]["call_id"]);

    input["contents"][2]["parts"][0]["functionResponse"]["id"] = items[2]["call_id"].clone();
    assert_eq!(request(&input), Err(StatusCode::BAD_REQUEST));

    input["contents"][1]["parts"][1]["functionCall"] = json!({"name":"lookup"});
    input["contents"][2]["parts"][0]["functionResponse"] = json!({"name":"lookup","response":{}});
    assert_eq!(request(&input), Err(StatusCode::UNPROCESSABLE_ENTITY));
}

#[test]
fn acp_bound_gemini_responses_tool_roundtrip_rejects_unrepresentable_history() {
    for part in [
        json!({"inlineData":{"mimeType":"image/png","data":"AA=="}}),
        json!({"fileData":{"mimeType":"audio/wav","fileUri":"files/example"}}),
        json!({"text":"thought","thought":true}),
    ] {
        let mut input = first_request();
        input["contents"][0]["parts"][0] = part;
        assert_eq!(request(&input), Err(StatusCode::UNPROCESSABLE_ENTITY));
    }

    let mut input = first_request();
    let history = input["contents"].as_array_mut().unwrap();
    history.push(json!({"role":"model","parts":[
        {"functionCall":{"id":"call_a","name":"lookup","args":{}}},
        {"functionCall":{"id":"call_b","name":"lookup","args":{}}}
    ]}));
    history.push(json!({"role":"user","parts":[
        {"functionResponse":{"id":"call_b","name":"lookup","response":{}}},
        {"functionResponse":{"id":"call_a","name":"lookup","response":{}}}
    ]}));
    assert!(request(&input).is_ok());

    let mut signed = input.clone();
    signed["contents"][1]["parts"][0]["thoughtSignature"] = "opaque-fixture".into();
    assert_eq!(request(&signed), Err(StatusCode::UNPROCESSABLE_ENTITY));

    let mut mixed = input.clone();
    mixed["contents"][1]["parts"]
        .as_array_mut()
        .unwrap()
        .insert(1, json!({"text":"between calls"}));
    assert_eq!(request(&mixed), Err(StatusCode::UNPROCESSABLE_ENTITY));

    let mut media = input.clone();
    media["contents"][2]["parts"][0]["functionResponse"]["parts"] = json!([
        {"inlineData":{"mimeType":"image/png","data":"AA=="}}
    ]);
    assert_eq!(request(&media), Err(StatusCode::UNPROCESSABLE_ENTITY));

    let mut missing = input.clone();
    missing["contents"][2]["parts"][1]["functionResponse"].as_object_mut().unwrap().remove("id");
    assert_eq!(request(&missing), Err(StatusCode::UNPROCESSABLE_ENTITY));
    missing["contents"][2]["parts"].as_array_mut().unwrap().pop();
    assert_eq!(request(&missing), Err(StatusCode::BAD_REQUEST));

    input["contents"][2]["parts"][0]["functionResponse"]["id"] = "foreign".into();
    assert_eq!(request(&input), Err(StatusCode::BAD_REQUEST));
    input["contents"][2]["parts"][0]["functionResponse"]["id"] = "call_b".into();
    input["contents"][2]["parts"][0]["functionResponse"]["name"] = "different".into();
    assert_eq!(request(&input), Err(StatusCode::BAD_REQUEST));
}

#[tokio::test]
async fn acp_bound_gemini_responses_tool_roundtrip_terminal() {
    let empty_calls =
        json!({"choices":[{"message":{"role":"assistant"},"finish_reason":"tool_calls"}]});
    assert_eq!(gemini::from_chat(&empty_calls, MODEL), Err(StatusCode::BAD_GATEWAY));

    let mut incomplete = tool_response();
    incomplete["status"] = "incomplete".into();
    incomplete["incomplete_details"] = json!({"reason":"max_output_tokens"});
    let result = protocol_bridge::response(ModelProtocol::Responses, &incomplete)
        .and_then(|chat| gemini::from_chat(&chat, MODEL));
    assert!(result.is_err());

    let mut signed = tool_response();
    signed["output"].as_array_mut().unwrap().push(json!({
        "type":"reasoning","id":"rs_fixture","summary":[],"encrypted_content":"opaque-fixture"
    }));
    for tail in [
        vec![],
        vec![terminal(incomplete)],
        vec![terminal(signed)],
        vec![json!({"type":"response.failed","response":{"status":"failed"}})],
    ] {
        let mut upstream = tool_output(&tool_response());
        upstream.extend(tail);
        let output = frames(stream(upstream, CancellationToken::new()).await).await;
        assert_eq!(output.len(), 2);
        assert!(output[0]["candidates"][0].get("finishReason").is_none());
        assert_eq!(output[1]["error"]["code"], 502);
        assert!(output[1].get("candidates").is_none());
    }

    let mut text_only = final_response(vec![message("部分结果")]);
    text_only["status"] = "incomplete".into();
    text_only["incomplete_details"] = json!({"reason":"max_output_tokens"});
    let mut wire = vec![created()];
    wire.extend(text_output("部分结果"));
    wire.push(terminal(text_only));
    let output = frames(stream(wire, CancellationToken::new()).await).await;
    assert_eq!(output[1]["candidates"][0]["finishReason"], "MAX_TOKENS");
}

#[tokio::test]
async fn acp_bound_gemini_responses_tool_roundtrip_cancel() {
    let cancel = CancellationToken::new();
    let response = tool_response();
    let mut wire = tool_output(&response);
    wire.push(terminal(response));
    let reply = stream(wire, cancel.clone()).await;
    let mut body = reply.into_body().into_data_stream();
    let first = body.next().await.unwrap().unwrap();
    let first = std::str::from_utf8(&first).unwrap();
    assert!(first.contains("正在查询。"));
    assert!(!first.contains("finishReason"));
    cancel.cancel();
    assert!(body.next().await.unwrap().is_err());
    assert!(body.next().await.is_none());
}
