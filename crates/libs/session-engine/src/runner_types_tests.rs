//! 验证会话处理请求类型的默认状态、引用保留与可靠性快照契约。
//! 重点确认默认构造不会凭空创建后台子会话，解析结果仍保留完整模型引用。

#[test]
fn types_tests_module_is_wired() {
    let marker = String::from("types_tests");
    assert_eq!(marker.as_str(), "types_tests");
}

#[test]
fn tool_session_state_defaults_without_background_children() {
    let state = super::ToolSessionState::default();

    assert!(state.agent_background_children.is_empty());
}

#[test]
fn computer_control_stops_after_repeated_input_failures_despite_successful_observations() {
    let mut state = super::ToolSessionState::default();
    let input = r#"{"target":{"bundle_id":"com.apple.calculator"},"action":{"action":"native_input","input":{"kind":"click"}}}"#;
    let observe = r#"{"target":{"bundle_id":"com.apple.calculator"},"action":{"action":"native_observe"}}"#;
    let activate = r#"{"target":{"bundle_id":"com.apple.calculator"},"action":{"action":"native_input","input":{"kind":"activate"}}}"#;
    for _ in 0..2 {
        state.record_computer_control(input, false);
        state.record_computer_control(observe, true);
        state.record_computer_control(activate, true);
        assert!(!state.computer_control_stalled());
    }
    state.record_computer_control(input, true);
    for _ in 0..2 {
        state.record_computer_control(input, false);
        assert!(!state.computer_control_stalled());
    }
    state.record_computer_control(input, false);
    assert!(state.computer_control_stalled());
}

#[test]
fn resolved_request_model_keeps_full_reference_and_limit() {
    let resolved = super::ResolvedRequestModel::new(
        "provider/model".to_string(),
        model_types::ModelLimit {
            context: 16_384,
            input: None,
            output: 4_096,
        },
    );

    assert_eq!(resolved.model, "provider/model");
    assert_eq!(resolved.limit.context, 16_384);
}

#[test]
fn request_keeps_strongly_typed_reliability_snapshot() {
    let mut request: super::Request<(), ()> = super::Request {
        stream: 1,
        session: "reliability-snapshot".to_string(),
        query: String::new(),
        root: None,
        model: None,
        reliability: agent_config::runtime::ReliabilityConfig::default(),
        options: serde_json::json!({}),
        approval: None,
        channel_name: None,
        non_cli_approval_context: None,
        assistant_message_id: None,
        history: Vec::new(),
        persist_app_session_artifacts: false,
        app_session_scope: None,
        abort_token: None,
        session_tools: tool_assembly::runtime::SessionToolset::default(),
        session_skills: Default::default(),
    };
    request.reliability.provider_retries = 9;
    request.reliability.provider_backoff_ms = 2_500;

    let cloned = request.clone();
    assert_eq!(cloned.reliability.provider_retries, 9);
    assert_eq!(cloned.reliability.provider_backoff_ms, 2_500);
}
