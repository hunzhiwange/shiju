use crate::stream::*;
use session_ui_types as ui_models;

#[test]
fn tool_content_to_session_text_wraps_plain_output() {
    let text = tool_content_to_session_text("done");

    assert!(text.contains("[Tool results]"));
    assert!(text.contains("done"));
}

#[test]
fn tool_content_to_session_text_extracts_json_tool_result_and_id() {
    let text = tool_content_to_session_text(
        r#"{"tool_call_id":"call-1","content":"line one\nline two","ignored":true}"#,
    );

    assert!(text.contains(r#"<tool_result id="call-1">"#));
    assert!(text.contains("line one\nline two"));
    assert!(!text.contains("ignored"));
}

#[test]
fn tool_content_to_session_text_falls_back_to_original_json_without_string_content() {
    let input = r#"{"tool_call_id":"call-1","content":{"ok":true}}"#;
    let text = tool_content_to_session_text(input);

    assert!(text.contains(r#"<tool_result id="call-1">"#));
    assert!(text.contains(input));
}

#[test]
fn split_stream_model_ref_handles_provider_and_model() {
    let model_ref = split_stream_model_ref(Some("openai/gpt-4.1"));

    assert_eq!(model_ref.provider_id, "openai");
    assert_eq!(model_ref.model_id, "gpt-4.1");
}

#[test]
fn split_stream_model_ref_trims_empty_and_provider_only_values() {
    let empty = split_stream_model_ref(Some("  "));
    let provider_only = split_stream_model_ref(Some("anthropic"));

    assert_eq!(empty.provider_id, "");
    assert_eq!(empty.model_id, "");
    assert_eq!(provider_only.provider_id, "");
    assert_eq!(provider_only.model_id, "anthropic");
}

#[test]
fn normalize_tool_ids_drops_empty_items() {
    let ids = normalize_tool_ids(vec![" shell ".to_string(), " ".to_string()]);

    assert_eq!(ids, Some(vec!["shell".to_string()]));
}

#[test]
fn normalize_tool_ids_deduplicates_and_returns_none_when_empty() {
    let ids = normalize_tool_ids(vec![
        " shell ".to_string(),
        "shell".to_string(),
        " file_read ".to_string(),
    ]);
    let empty = normalize_tool_ids(vec![" ".to_string(), "".to_string()]);

    assert_eq!(ids, Some(vec!["shell".to_string(), "file_read".to_string()]));
    assert_eq!(empty, None);
}

#[test]
fn token_info_from_usage_maps_gateway_fields() {
    let usage = ui_models::TokenUsage {
        input_tokens: 3,
        output_tokens: 5,
        cached_tokens: 7,
        reasoning_tokens: 11,
    };
    let tokens = token_info_from_usage(&usage);

    assert_eq!(tokens.total, Some(15));
    assert_eq!(tokens.input, 3);
    assert_eq!(tokens.output, 5);
    assert_eq!(tokens.reasoning, 11);
    assert_eq!(tokens.cache.read, 7);
    assert_eq!(tokens.cache.write, 0);
}

#[test]
fn stream_turn_message_ids_new_converts_and_preserves_both_ids() {
    let ids = StreamTurnMessageIds::new(String::from("msg-assistant"), "msg-user");

    assert_eq!(ids.assistant_id, "msg-assistant");
    assert_eq!(ids.user_id, "msg-user");
}

#[test]
fn stream_empty_token_info_zeros_every_usage_field() {
    let tokens = stream_empty_token_info();

    assert_eq!(tokens.total, Some(0));
    assert_eq!(tokens.input, 0);
    assert_eq!(tokens.output, 0);
    assert_eq!(tokens.reasoning, 0);
    assert_eq!(tokens.cache.read, 0);
    assert_eq!(tokens.cache.write, 0);
}

#[test]
fn tool_content_to_session_text_extracts_json_output_without_tool_call_id() {
    let text = tool_content_to_session_text(r#"{"content":"result only"}"#);

    assert_eq!(text, "[Tool results]\n<tool_result>\nresult only\n</tool_result>");
}

#[test]
fn split_stream_model_ref_uses_model_id_when_provider_is_missing() {
    let model_ref = split_stream_model_ref(Some("claude-sonnet-4"));

    assert_eq!(model_ref.provider_id, "");
    assert_eq!(model_ref.model_id, "claude-sonnet-4");
}

#[test]
fn acp_native_05_private_options_never_reach_dispatch() {
    use serde_json::json;
    for options in [
        json!({"acp_session_config":{"sandbox":"off"}}),
        json!({"acp_session_model":"private"}),
        json!({"metadata":{"options":[{"acp_native_selection":null}]}}),
        json!({"overrides":{"acp_session_mode":"bypassPermissions"}}),
        json!({"acp_native_selection":{"backend":"local","values":[
            {"address":{"config":"elevated_level"},"value":"high"}]}}),
    ] {
        assert!(validate_public_acp_chat_options(Some(&options)).is_err());
    }
}

#[test]
fn acp_native_05_bound_source_and_lock_gate_dispatch() {
    use serde_json::json;
    use vw_api_acp_model::acp_model_source::AcpModelSource::{CliLocal, SessionModel};
    use vw_api_chat::chat::GatewayChatStreamRequest;
    let mut body = GatewayChatStreamRequest {
        acp_model_source: CliLocal,
        options: Some(json!({"acp_native_selection":{"backend":"local",
            "values":[{"address":"model","value":"组织/模型 A"}]}})),
        ..Default::default()
    };
    merge_acp_model_source(&mut body).unwrap();
    let mut calls = vec![];
    for (backend, forced, source, locked, model) in [
        (None, false, CliLocal, CliLocal, None),
        (Some("other"), false, CliLocal, CliLocal, None),
        (Some("local"), true, CliLocal, CliLocal, None),
        (Some("local"), false, SessionModel, SessionModel, None),
        (Some("local"), false, CliLocal, SessionModel, None),
        (Some("local"), false, CliLocal, CliLocal, Some("acp://native")),
        (Some("local"), false, CliLocal, CliLocal, None),
    ] {
        body.acp_model_source = source;
        body.model = model.map(str::to_owned);
        let result = validate_session_model_source(source, locked)
            .and_then(|_| validate_native_binding(&body, backend, forced))
            .map(|_| {
                calls.push(merge_gateway_request_options(
                    body.options.clone(),
                    None,
                    None,
                    None,
                    None,
                    backend.map(str::to_owned),
                    None,
                    None,
                ))
            });
        assert_eq!(
            result.is_ok(),
            backend == Some("local")
                && !forced
                && source == CliLocal
                && source == locked
                && model.is_none()
        );
    }
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["acp_native_selection"]["values"][0]["value"], "组织/模型 A");
}

#[test]
fn acp_native_05_background_source_cannot_override_selection() {
    use serde_json::json;
    use vw_api_chat::chat::{GatewayChatStreamRequest, SCHEDULER_HANDOFF_OPTION};
    let mut body = GatewayChatStreamRequest {
        acp_model_source: vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal,
        options: Some(json!({"acp_native_selection":null,
            (SCHEDULER_HANDOFF_OPTION):{"acp_model_source":"session_model"}})),
        ..Default::default()
    };
    assert!(merge_acp_model_source(&mut body).is_err());
}

#[test]
fn acp_native_05_only_admitted_handoff_can_supply_nested_selection() {
    use serde_json::json;
    use vw_api_chat::chat::{GatewayChatStreamRequest, SCHEDULER_HANDOFF_OPTION};
    let mut body = GatewayChatStreamRequest {
        acp_model_source: vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal,
        options: Some(json!({(SCHEDULER_HANDOFF_OPTION):{
            "acp_model_source":"cli_local",
            "acp_native_selection":{"backend":"local","values":[{"address":"model","value":"foo"}]}
        }})),
        ..Default::default()
    };
    assert!(validate_public_acp_chat_options(body.options.as_ref()).is_err());
    let mut conflict = body.clone();
    conflict.set_acp_native_selection(None).unwrap();
    assert!(normalize_handoff_selection(&mut conflict).is_err());
    normalize_handoff_selection(&mut body).unwrap();
    merge_acp_model_source(&mut body).unwrap();
    assert_eq!(body.acp_native_selection().unwrap().flatten().unwrap().backend, "local");
}

#[test]
fn acp_native_05_effort_is_preserved_only_for_ordinary_requests() {
    use serde_json::json;
    use vw_api_chat::chat::{GatewayChatStreamRequest, ReasoningEffortDto};
    let mut body = GatewayChatStreamRequest {
        reasoning_effort: Some(ReasoningEffortDto::High),
        ..Default::default()
    };
    merge_acp_model_source(&mut body).unwrap();
    assert_eq!(body.reasoning_effort, Some(ReasoningEffortDto::High));
    body.acp_model_source = vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal;
    body.options = Some(json!({"reasoning_effort":"low","acp_native_selection":{"backend":"local",
        "values":[{"address":{"config":"thought_level"},"value":"fast"}]}}));
    merge_acp_model_source(&mut body).unwrap();
    assert!(body.reasoning_effort.is_none());
    assert!(body.options.unwrap().get("reasoning_effort").is_none());
}

#[test]
fn serialize_chat_delta_json_matches_dom_payload_without_value_roundtrip() {
    let delta = "Hello \"quoted\"\nline 2 — 中文";
    let serialized = serialize_chat_delta_json(delta);
    let parsed: serde_json::Value = serde_json::from_str(&serialized).expect("valid delta json");
    assert_eq!(parsed, serde_json::json!({ "type": "chat.delta", "delta": delta }));
}

#[test]
fn streaming_request_signature_matches_buffered_sha256_exactly() {
    let payload = serde_json::json!({
        "project": "proj-1",
        "messages": [{"role": "user", "content": "a".repeat(4096)}],
    });
    let principal = [42_u8; 32];
    let mut buffered = serde_json::to_vec(&payload).expect("to_vec");
    buffered.extend_from_slice(&principal);

    let expected = gateway_resumable_stream::request_signature(&buffered);
    let actual =
        streaming_request_signature(&payload, Some(&principal)).expect("streaming signature");
    assert_eq!(actual, expected);
}

#[test]
fn lazy_stream_patch_recorder_skips_snapshots_for_read_only_tools() {
    assert!(is_read_only_snapshot_tool("file_read"));
    assert!(is_read_only_snapshot_tool("Grep"));
    assert!(is_read_only_snapshot_tool("glob"));
    assert!(is_read_only_snapshot_tool("web_fetch"));
    assert!(!is_read_only_snapshot_tool("edit"));
    assert!(!is_read_only_snapshot_tool("write"));
    assert!(!is_read_only_snapshot_tool("bash"));
    assert!(!is_read_only_snapshot_tool("mcp__custom__mutate"));

    let mut recorder = LazyStreamPatchRecorder::default();
    recorder.begin_step_deferred(0);
    recorder.note_tool_start("ses-1", "msg-1", "/nonexistent", "file_read");
    recorder.note_tool_start("ses-1", "msg-1", "/nonexistent", "grep");
    assert!(recorder.inner.active_step.is_none());
    recorder.finish_tool_round("ses-1", "msg-1", "/nonexistent", 0);
    assert!(recorder.take_parts().is_empty());

    recorder.begin_step_deferred(1);
    recorder.note_tool_start("ses-1", "msg-1", "/nonexistent", "edit");
    assert_eq!(recorder.inner.active_step.as_ref().map(|step| step.step_index), Some(1));
}
