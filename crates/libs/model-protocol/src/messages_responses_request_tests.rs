use super::messages_responses_request::to_responses;
use axum::http::StatusCode;
use serde_json::json;

#[test]
fn cc_route_041_messages_responses_request_expected_behavior() {
    let body = json!({"model":"selected","max_tokens":64,"stream":true,
        "system":[{"type":"text","text":"x-anthropic-billing-header: private\n\nFollow rules"}],
        "tools":[{"name":"lookup","description":"Find a value","input_schema":{"type":"object","properties":{}}}],
        "tool_choice":{"type":"tool","name":"lookup","disable_parallel_tool_use":true},
        "messages":[{"role":"user","content":"Find it"},
            {"role":"assistant","content":[{"type":"tool_use","id":"call_1","name":"lookup","input":{"key":"a"}}]},
            {"role":"user","content":[{"type":"tool_result","tool_use_id":"call_1","content":"value"}]}]});
    let result = to_responses(&body).unwrap();
    assert_eq!(result["instructions"], "Follow rules");
    assert_eq!(result["model"], "selected");
    assert_eq!(result["max_output_tokens"], 64);
    assert_eq!(result["stream"], true);
    assert_eq!(result["store"], false);
    assert_eq!(result["parallel_tool_calls"], false);
    assert_eq!(result["tool_choice"], json!({"type":"function","name":"lookup"}));
    assert_eq!(result["tools"][0]["name"], "lookup");
    assert_eq!(result["input"][0]["role"], "user");
    assert_eq!(result["input"][1]["type"], "function_call");
    assert_eq!(result["input"][1]["call_id"], "call_1");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(
            result["input"][1]["arguments"].as_str().unwrap()
        )
        .unwrap(),
        json!({"key":"a"})
    );
    assert_eq!(
        result["input"][2],
        json!({"type":"function_call_output","call_id":"call_1","output":"value"})
    );
    assert!(result.get("messages").is_none());
    assert!(result.get("stream_options").is_none());
}

#[test]
fn cc_route_041_rejects_orphan_outputs_and_unsupported_controls() {
    let mut body =
        json!({"model":"m","max_tokens":1,"messages":[{"role":"user","content":"hello"}]});
    assert_eq!(to_responses(&body).unwrap()["max_output_tokens"], 1);
    body["stop_sequences"] = json!(["STOP"]);
    assert_eq!(to_responses(&body), Err(StatusCode::UNPROCESSABLE_ENTITY));
    body.as_object_mut().unwrap().remove("stop_sequences");
    body["messages"] = json!([{"role":"user","content":[{"type":"tool_result","tool_use_id":"unknown","content":"value"}]}]);
    assert_eq!(to_responses(&body), Err(StatusCode::BAD_REQUEST));
}

#[test]
fn cc_route_041_rejects_destination_fields_and_preserves_old_relay_policy() {
    let mut body = json!({"model":"m","max_tokens":16,"tool_choice":"auto","messages":[{"role":"user","content":"hello"}]});
    assert!(to_responses(&body).is_ok());
    assert!(super::messages::to_chat(&body).is_err());
    body["api_key"] = json!("fixture");
    assert_eq!(to_responses(&body), Err(StatusCode::UNPROCESSABLE_ENTITY));
}

#[test]
fn cc_route_041_projects_sampling_and_rejects_native_controls_without_an_equivalent() {
    let body = json!({"model":"m","max_tokens":128,"temperature":0.25,"top_p":0.95,
        "thinking":{"type":"disabled"},"messages":[{"role":"user","content":"hello"}]});
    let result = to_responses(&body).unwrap();
    assert_eq!(result["temperature"], body["temperature"]);
    assert_eq!(result["top_p"], body["top_p"]);
    assert_eq!(result["reasoning"], json!({"effort":"none"}));
    assert!(result.get("thinking").is_none());

    for patch in [
        json!({"thinking":{"type":"enabled","budget_tokens":1024},"max_tokens":2048}),
        json!({"thinking":{"type":"adaptive"}}),
        json!({"output_config":{"effort":"high"}}),
        json!({"context_management":{"edits":[{"type":"clear_tool_uses_20250919"}]}}),
        json!({"tools":[{"type":"web_search_20260209","name":"web_search"}]}),
    ] {
        let mut unsupported = body.clone();
        unsupported.as_object_mut().unwrap().extend(patch.as_object().unwrap().clone());
        assert_eq!(to_responses(&unsupported), Err(StatusCode::UNPROCESSABLE_ENTITY), "{patch}");
    }
    for bound in [json!(0), json!(-1), json!(1.5), json!("128")] {
        let mut malformed = body.clone();
        malformed["max_tokens"] = bound;
        assert_eq!(to_responses(&malformed), Err(StatusCode::BAD_REQUEST));
    }
}

#[test]
fn cc_route_041_replays_only_encrypted_bridge_thinking_and_preserves_hosted_search_fields() {
    let mut body = json!({"model":"m","max_tokens":128,"stream":true,
        "tools":[{"type":"web_search_20250305","name":"search","max_uses":2}],
        "tool_choice":{"type":"tool","name":"search"},
        "messages":[{"role":"user","content":"first turn"},
            {"role":"assistant","content":[{"type":"redacted_thinking","data":"placeholder"}]},
            {"role":"user","content":"continue"}]});
    let reasoning = json!({"type":"reasoning","id":"rs_history","summary":[],
        "encrypted_content":"opaque-fixture"});
    body["messages"][1]["content"][0]["data"] =
        super::reasoning_bridge::encode_openai_reasoning_item(&reasoning).unwrap().into();
    let result = to_responses(&body).unwrap();
    assert_eq!(result["input"][1], reasoning);
    assert_eq!(result["tools"], json!([{"type":"web_search"}]));
    assert_eq!(result["tool_choice"], json!({"type":"web_search"}));
    assert_eq!(result["max_tool_calls"], 2);
    assert_eq!(result["include"], json!(["web_search_call.action.sources"]));

    let no_ciphertext = json!({"type":"reasoning","id":"rs_history","summary":[]});
    body["messages"][1]["content"][0]["data"] =
        super::reasoning_bridge::encode_openai_reasoning_item(&no_ciphertext).unwrap().into();
    assert_eq!(to_responses(&body), Err(StatusCode::UNPROCESSABLE_ENTITY));
    body["messages"][1]["content"] = json!([{"type":"server_tool_use","id":"ws_fixture",
        "name":"search","input":{"query":"first turn"}}]);
    assert_eq!(to_responses(&body), Err(StatusCode::UNPROCESSABLE_ENTITY));
}
