use super::{AuxiliaryRequests, Case, TOOL_COMMAND, TOOL_PROMPT, Value, json};

fn fixture() -> Value {
    serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/acp-model-connections/macos/goose.json"
    )))
    .unwrap()
}

#[test]
fn goose_fixture_tool_call_matches_the_one_time_approval() {
    let fixture = fixture();
    let turn =
        &fixture["hosts"]["aarch64-apple-darwin"]["scenario"]["cases"][0]["expected"]["turns"][0];
    let function =
        &turn["requests"][0]["frames"][0]["choices"][0]["delta"]["tool_calls"][0]["function"];
    assert_eq!(turn["prompt"], TOOL_PROMPT);
    assert_eq!(function["name"], "shell");
    let arguments: Value = serde_json::from_str(function["arguments"].as_str().unwrap()).unwrap();
    assert_eq!(arguments, json!({"command": TOOL_COMMAND}));
}

#[test]
fn goose_fixture_auxiliary_replies_require_the_same_chat_model_and_authentication() {
    let case: Case = serde_json::from_value(
        fixture()["hosts"]["aarch64-apple-darwin"]["scenario"]["cases"][0].clone(),
    )
    .unwrap();
    let capture = AuxiliaryRequests::default();
    let (mut request, _) =
        axum::http::Request::post("/v1/chat/completions").body(()).unwrap().into_parts();
    let mut body = json!({"model":"fixture-goose-model", "messages":[
        {"role":"system","content":"Summarize this tool call in a short lowercase phrase"},
        {"role":"user","content":"Tool: shell"}
    ]});
    assert!(capture.respond(&case, &request, &body).is_none());

    request
        .headers
        .insert("authorization", format!("Bearer {}", super::super::KEY).parse().unwrap());
    body["model"] = "wrong-model".into();
    assert!(capture.respond(&case, &request, &body).is_none());

    body["model"] = "fixture-goose-model".into();
    assert!(capture.respond(&case, &request, &body).is_some());
    body["stream"] = true.into();
    assert!(capture.respond(&case, &request, &body).is_some());
    assert_eq!(capture.count(), 2);
}
