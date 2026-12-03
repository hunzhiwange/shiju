use super::{prepare_sdk_input, rejection};
use model_protocol::responses::UpstreamBadRequest;
use serde_json::json;

#[test]
fn sdk_image_and_tool_continuation_keep_their_content_and_call_ids() {
    let user = json!({"role":"user","type":"message","content":[
        {"type":"input_image","detail":"auto","image_url":"data:image/png;base64,AAAA"},
        {"type":"input_text","text":"inspect"}
    ]});
    let call = json!({"type":"function_call","name":"read","call_id":"call_read","arguments":"{}"});
    let output = json!({"type":"function_call_output","call_id":"call_read","output":"result"});
    let parameters = json!({"type":"object","properties":{"path":{"oneOf":[{"type":"string"},{"type":"null"}]}}});
    let mut request = json!({
        "input":[{"role":"system","type":"message","content":[{"type":"input_text","text":"runtime policy"}]},
            user,call,output],
        "text":{"format":{"type":"text"},"verbosity":null},
        "tools":[{"type":"function","name":"read","strict":true,"parameters":parameters}]
    });
    request["input"][1]["content"][0]["file_id"] = serde_json::Value::Null;
    prepare_sdk_input(&mut request);
    assert!(request.get("instructions").is_none());
    assert_eq!(
        request["input"],
        json!([{"type":"message","role":"developer","content":"runtime policy"}, user, call, output])
    );
    assert_eq!(request["tools"][0]["parameters"], parameters);
    assert_eq!(request["tools"][0]["strict"], false);
    assert!(request.get("text").is_none());
}

#[test]
fn sdk_preserves_explicit_instructions_and_structured_output() {
    let text = json!({"format":{"type":"json_object"}});
    let user = json!({"role":"user","type":"message","content":[{"type":"input_text","text":"user text"}]});
    let mut request = json!({"instructions":"explicit","text":text,"input":[
        {"type":"message","role":"system","content":[{"type":"input_text","text":"additional policy"}]},user
    ]});
    prepare_sdk_input(&mut request);
    assert_eq!(request["instructions"], "explicit");
    assert_eq!(request["input"][0]["role"], "developer");
    assert_eq!(request["input"][0]["content"], "additional policy");
    assert_eq!(request["input"][1], user);
    assert_eq!(request["text"], text);
    assert!(request.get("tools").is_none());

    let mut user_only = json!({"input":[user]});
    prepare_sdk_input(&mut user_only);
    assert_eq!(user_only, json!({"input":[user]}));
}

#[test]
fn codex_free_form_rejections_use_only_fixed_error_reasons() {
    assert!(matches!(
        rejection(&json!({"detail":"Unsupported parameter: private_parameter"})),
        UpstreamBadRequest::UnsupportedParameter
    ));
    assert!(matches!(
        rejection(&json!({"error":{"message":"Invalid schema for function 'private_name'"}})),
        UpstreamBadRequest::InvalidToolSchema
    ));
    assert!(matches!(
        rejection(&json!({"detail":"other private upstream detail"})),
        UpstreamBadRequest::CodexRequestRejected
    ));
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn codex_compresses_the_complete_json_request_including_image_and_history() {
    let img = format!("data:image/png;base64,{}", "A".repeat(1024 * 1024));
    let body = json!({"stream":true,"input":[
        {"role":"user","content":[{"type":"input_image","image_url":img}]},
        {"type":"function_call","name":"read","call_id":"call1","arguments":"{}"},
        {"type":"function_call_output","call_id":"call1","output":"ok"}
    ]});
    let builder = reqwest::Client::new().post("https://chatgpt.com/backend-api/codex/responses");
    let request = super::compressed_request(builder, &body).await.unwrap().build().unwrap();
    assert_eq!(request.headers()["content-encoding"], "zstd");
    assert_eq!(request.headers()["content-type"], "application/json");
    let bytes = request.body().unwrap().as_bytes().unwrap();
    let json = zstd::stream::decode_all(bytes).unwrap();
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&json).unwrap(), body);
}
