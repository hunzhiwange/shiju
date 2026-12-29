use super::reasoning_selector::session_reasoning;
use crate::app::message;
use crate::app::message::chat;
use vw_api_chat_identity::ReasoningEffortDto;

fn codex_openai_draft() -> crate::app::App {
    use crate::app::state::{ModelSummary, ProviderModelsSummary};
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = None;
    app.agents_settings.config_ready = false;
    let model = ModelSummary {
        id: "gpt-6.3-astra".into(),
        name: "GPT-6.3 Astra".into(),
        enabled: true,
        toolcall: true,
        attachment: true,
        context_limit: 128_000,
        detail: serde_json::json!({
            "api": {"adapter": "openai-responses"},
            "capabilities": {"reasoning": true, "reasoning_options": [
                {"type": "effort", "values": ["low", "high", "max"]}
            ]}
        }),
    };
    app.model_settings.providers = ["openai", "other"]
        .into_iter()
        .map(|id| ProviderModelsSummary {
            id: id.into(), name: id.into(), models: vec![model.clone()],
        })
        .collect();
    let runtime = app.current_session_runtime_mut();
    runtime.acp_agent = Some("codex".into());
    runtime.model = "openai/gpt-6.3-astra".into();
    runtime.acp_model_source = vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel;
    app
}

#[test]
fn codex_openai_draft_sends_only_a_model_declared_effort() {
    use desktop_session::message::chat::{
        request::ChatSendBehavior,
        send_input::{SendInputEffect, prepare_send_input},
    };
    use vw_api_chat_identity::ReasoningEffortDto::{High, Low, Max, Medium};
    let mut app = codex_openai_draft();
    let model = "openai/gpt-6.3-astra";
    assert_eq!(
        session_reasoning(&app, model).unwrap().options,
        [None, Some(Low), Some(High), Some(Max)]
    );
    for value in [Some(Max), Some(Medium)] {
        let _ = chat::update(&mut app, message::ChatMessage::ReasoningEffortSelected(value));
        assert_eq!(session_reasoning(&app, model).unwrap().current, Some(Max));
    }
    let runtime = app.current_session_runtime_mut();
    runtime.input_editor = iced::widget::text_editor::Content::with_text("hello");
    let SendInputEffect::Send(item) =
        prepare_send_input(runtime, &mut vec![], None, None, false, ChatSendBehavior::Queue, 1)
    else {
        panic!("expected chat request");
    };
    let request = item.into_request(1, "s".into(), "hello".into(), vec![], None);
    assert_eq!(request.model.as_deref(), Some(model));
    assert_eq!(request.reasoning_effort, Some(Max));
    let _ = chat::update(&mut app, message::ChatMessage::ReasoningEffortSelected(None));
    assert_eq!(app.current_session_runtime().reasoning_effort, None);
}

#[test]
fn codex_openai_fallback_respects_source_and_advertised_effort() {
    use vw_api_acp_model::{acp_model_source::AcpModelSource, acp_session::*};
    let mut app = codex_openai_draft();
    let model = "openai/gpt-6.3-astra";
    assert!(session_reasoning(&app, "other/gpt-6.3-astra").is_none());
    app.current_session_runtime_mut().acp_model_source = AcpModelSource::CliLocal;
    assert!(session_reasoning(&app, model).is_none());
    let runtime = app.current_session_runtime_mut();
    runtime.acp_model_source = AcpModelSource::SessionModel;
    runtime.acp_agent = Some("claude".into());
    assert!(session_reasoning(&app, model).is_none());
    let runtime = app.current_session_runtime_mut();
    runtime.acp_agent = Some("codex".into());
    runtime.acp_options_state.options.options.push(AcpSessionOption {
        kind: AcpOptionKind::Config { id: "reasoning_effort".into() },
        name: "Effort".into(),
        current: "low".into(),
        choices: vec![AcpChoice { id: "low".into(), name: "Low".into() }],
    });
    assert!(session_reasoning(&app, model).is_none());
    let _ = chat::update(
        &mut app,
        message::ChatMessage::ReasoningEffortSelected(Some(ReasoningEffortDto::Max)),
    );
    assert_eq!(app.current_session_runtime().reasoning_effort, None);
}

#[test]
fn codex_effort_is_cleared_when_a_different_client_model_is_confirmed() {
    use desktop_session::message::chat::acp_options::ConfirmedSource;
    let mut app = codex_openai_draft();
    let runtime = app.current_session_runtime_mut();
    runtime.reasoning_effort = Some(ReasoningEffortDto::Max);
    runtime.confirm_acp_source_saved(ConfirmedSource {
        source: runtime.acp_model_source,
        model: Some("other/gpt-6.3-astra".into()),
    });
    assert_eq!(runtime.reasoning_effort, None);
}

#[test]
fn acp_session_options_follow_capabilities_ignore_legacy_reasoning_selection() {
    let (mut app, _task) = crate::app::App::new();
    app.session_state.active_session_id = Some("session-a".to_string());
    app.get_session_runtime_mut("session-a").acp_agent = Some("codex".to_string());
    let _ = chat::update(
        &mut app,
        message::ChatMessage::ReasoningEffortSelected(Some(ReasoningEffortDto::Xhigh)),
    );
    assert_eq!(app.get_session_runtime("session-a").reasoning_effort, None);

    app.session_state.active_session_id = Some("session-b".to_string());
    app.get_session_runtime_mut("session-b").acp_agent = Some("claude".to_string());
    let _ = chat::update(
        &mut app,
        message::ChatMessage::ReasoningEffortSelected(Some(ReasoningEffortDto::Max)),
    );

    assert_eq!(app.get_session_runtime("session-a").reasoning_effort, None);
    assert_eq!(app.get_session_runtime("session-b").reasoning_effort, None);

    assert!(session_reasoning(&app, &app.session_state.model).is_none());
}

#[test]
fn model_reasoning_effort_options_follow_configured_capability_and_provider() {
    use super::reasoning_selector::model_reasoning_effort_options;
    use crate::app::state::{ModelSummary, ProviderModelsSummary};
    let (mut app, _) = crate::app::App::new();
    app.model_settings.providers = vec![ProviderModelsSummary {
        id: "provider".into(),
        name: "Provider".into(),
        models: vec![ModelSummary {
            id: "model".into(),
            name: "Model".into(),
            enabled: true,
            toolcall: true,
            attachment: false,
            context_limit: 8192,
            detail: serde_json::json!({"api": {"id": "o3", "adapter": "openai-compatible"}, "capabilities": {"reasoning": true}}),
        }],
    }];
    let expected = [
        None,
        Some(ReasoningEffortDto::Low),
        Some(ReasoningEffortDto::Medium),
        Some(ReasoningEffortDto::High),
    ];
    assert_eq!(model_reasoning_effort_options(&app, "provider/model"), expected);
    assert_eq!(model_reasoning_effort_options(&app, "model"), expected);
    assert_eq!(model_reasoning_effort_options(&app, "other/model"), [None]);
    assert_eq!(model_reasoning_effort_options(&app, "auto"), [None]);
    app.session_state.model = "provider/model".into();
    app.session_state.active_session_id = None;
    let runtime = app.current_session_runtime_mut();
    runtime.model = "provider/model".into();
    runtime.reasoning_effort = Some(ReasoningEffortDto::High);
    let reasoning = session_reasoning(&app, "provider/model").expect("supported reasoning");
    assert_eq!(reasoning.current, Some(ReasoningEffortDto::High));
    app.model_settings.providers[0].models[0].detail["capabilities"]["reasoning"] = false.into();
    assert_eq!(model_reasoning_effort_options(&app, "provider/model"), [None]);
    assert!(session_reasoning(&app, "provider/model").is_none());
}

#[test]
fn model_change_clears_stale_reasoning_selection() {
    let (mut app, _) = crate::app::App::new();
    app.current_session_runtime_mut().acp_agent = None;
    app.current_session_runtime_mut().reasoning_effort = Some(ReasoningEffortDto::High);
    app.current_session_runtime_mut().task_mode_reasoning_effort = Some(ReasoningEffortDto::High);
    let _ =
        chat::update(&mut app, message::ChatMessage::ModelSelected("custom/unsupported".into()));
    assert_eq!(app.current_session_runtime().reasoning_effort, None);
    assert_eq!(app.current_session_runtime().task_mode_reasoning_effort, None);
}

#[test]
fn acp_session_options_follow_capabilities_before_connection() {
    let (app, _) = crate::app::App::new();
    assert!(
        session_reasoning(&app, &app.session_state.model).is_none(),
        "unconnected ACP sessions must not invent capabilities"
    );
}

#[test]
fn acp_session_options_follow_capabilities_commit_only_acknowledged_values() {
    use vw_api_acp_model::acp_session::*;
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("options-a".into());
    let options = AcpSessionOptions {
        acp_model_source: vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel,
        model_source_capabilities: Vec::new(),
        selected_model: None,
        verified_cli_release: None,
        verified_platform: None,
        access_status: None,
        connected: true,
        options: vec![AcpSessionOption {
            kind: AcpOptionKind::Mode,
            name: "模式".into(),
            current: "ask".into(),
            choices: vec![
                AcpChoice { id: "ask".into(), name: "询问".into() },
                AcpChoice { id: "code".into(), name: "编码".into() },
            ],
        }],
    };
    let runtime = app.get_session_runtime_mut("options-a");
    runtime.acp_agent = Some("fixture".into());
    runtime.acp_options_state.options = options.clone();
    runtime.full_access_enabled = false;
    let _ = chat::update(
        &mut app,
        message::ChatMessage::AcpOptionSelected(AcpSessionSelection {
            kind: AcpOptionKind::Mode,
            value: "code".into(),
        }),
    );
    assert_eq!(app.get_session_runtime("options-a").acp_options_state.options, options);
    assert!(app.get_session_runtime("options-a").acp_options_state.pending);
    let _ = chat::update(
        &mut app,
        message::ChatMessage::AcpOptionsLoaded {
            session_id: "options-a".into(),
            result: Err("backend rejected selection".into()),
        },
    );
    assert_eq!(app.get_session_runtime("options-a").acp_options_state.options, options);
    assert!(!app.get_session_runtime("options-a").acp_options_state.pending);
    let mut confirmed = options.clone();
    confirmed.options[0].current = "code".into();
    app.session_state.active_session_id = Some("options-b".into());
    let _ = chat::update(
        &mut app,
        message::ChatMessage::AcpOptionsLoaded {
            session_id: "options-a".into(),
            result: Ok(confirmed.clone()),
        },
    );
    assert_eq!(app.get_session_runtime("options-a").acp_options_state.options, confirmed);
    assert!(!app.get_session_runtime("options-a").full_access_enabled);
    assert_eq!(
        app.get_session_runtime("options-b").acp_options_state.options,
        AcpSessionOptions::default()
    );
}

#[test]
fn acp_session_options_follow_capabilities_reject_unadvertised_selection() {
    use vw_api_acp_model::acp_session::*;
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("options-unknown".into());
    app.current_session_runtime_mut().acp_agent = Some("codex".into());
    let _ = chat::update(
        &mut app,
        message::ChatMessage::AcpOptionSelected(AcpSessionSelection {
            kind: AcpOptionKind::Model,
            value: "invented".into(),
        }),
    );
    assert!(!app.current_session_runtime().acp_options_state.pending);
    assert!(app.current_session_runtime().acp_options_state.options.options.is_empty());
}

#[test]
fn reasoning_slider_keeps_popover_open_and_resets_to_default() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("reasoning-slider".into());
    app.popover_visibility.model = true;
    for value in [Some(ReasoningEffortDto::Low), Some(ReasoningEffortDto::High), None] {
        let _ = chat::update(&mut app, message::ChatMessage::ReasoningEffortSelected(value));
        assert!(app.popover_visibility.model);
        assert_eq!(app.current_session_runtime().reasoning_effort, value);
        assert_eq!(app.session_state.reasoning_effort, value);
    }
    let _ = crate::app::message::view::update(&mut app, message::ViewMessage::CloseModelPopover);
    assert!(!app.popover_visibility.model);
}
