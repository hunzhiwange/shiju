use super::{AcpHistoryReplayMode, ChatSendBehavior};

#[test]
fn acp_history_replay_modes_expose_stable_keys() {
    let cases = [
        (AcpHistoryReplayMode::Discard, "discard"),
        (AcpHistoryReplayMode::Full, "full"),
        (AcpHistoryReplayMode::Summary, "summary"),
        (AcpHistoryReplayMode::Recent, "recent"),
    ];

    for (mode, key) in cases {
        assert_eq!(mode.as_str(), key);
    }
}

#[test]
fn acp_history_replay_mode_parsing_normalizes_input_and_rejects_unknown_values() {
    assert_eq!(AcpHistoryReplayMode::from_str(" DISCARD "), AcpHistoryReplayMode::Discard);
    assert_eq!(AcpHistoryReplayMode::from_str("Full"), AcpHistoryReplayMode::Full);
    assert_eq!(AcpHistoryReplayMode::from_str("summary"), AcpHistoryReplayMode::Summary);
    assert_eq!(AcpHistoryReplayMode::from_str("RECENT"), AcpHistoryReplayMode::Recent);
    assert_eq!(AcpHistoryReplayMode::from_str("unsupported"), AcpHistoryReplayMode::Discard);
    assert_eq!(AcpHistoryReplayMode::from_str("   "), AcpHistoryReplayMode::Discard);
}

#[test]
fn chat_send_behaviors_expose_stable_metadata() {
    let cases = [
        (ChatSendBehavior::Queue, "queue", "添加到队列", "发送到队列，保持当前排队逻辑。"),
        (
            ChatSendBehavior::StopAndSend,
            "stop_send",
            "停止并发送",
            "立刻停止当前请求，并开始发送。",
        ),
        (ChatSendBehavior::Guide, "guide", "通过消息引导", "等待当前一轮工具完成，下一轮请求前。"),
    ];

    for (behavior, key, label, description) in cases {
        assert_eq!(behavior.as_str(), key);
        assert_eq!(behavior.label(), label);
        assert_eq!(behavior.description(), description);
    }
}

#[test]
fn chat_send_behavior_parsing_accepts_stop_aliases_and_defaults_to_queue() {
    for value in ["stop_send", "stop-and-send", "stop_and_send", "stop", " STOP "] {
        assert_eq!(ChatSendBehavior::from_str(value), ChatSendBehavior::StopAndSend);
    }
    assert_eq!(ChatSendBehavior::from_str(" GUIDE "), ChatSendBehavior::Guide);
    assert_eq!(ChatSendBehavior::from_str("queue"), ChatSendBehavior::Queue);
    assert_eq!(ChatSendBehavior::from_str("unsupported"), ChatSendBehavior::Queue);
    assert_eq!(ChatSendBehavior::from_str(""), ChatSendBehavior::Queue);
}

#[test]
fn acp_native_17_first_send_carries_only_confirmed_intent_then_inherits() {
    use crate::message::chat::{
        lifecycle::send_gate,
        native::{NativeAction, NativeScope},
        send_input::{SendInputEffect, prepare_send_input},
    };
    use crate::session::agent::SessionRuntimeState;
    use vw_api_acp_model::{acp_model_source::AcpModelSource, native_options::*};

    let mut runtime = SessionRuntimeState::<()>::with_defaults("provider/other".into());
    runtime.agent = Some("writer".into());
    runtime.acp_agent = Some("local".into());
    runtime.acp_model_source = AcpModelSource::CliLocal;
    runtime.acp_options_state.native_scope = Some(NativeScope::draft(
        &gateway_endpoint::GatewayEndpoint::new("localhost", 1),
        None,
        "__empty__".into(),
        Some("p".into()),
        Some("/p".into()),
        "writer".into(),
        "local".into(),
    ));
    let model = "组织/模型 A";
    let entry = AcpNativeEntry {
        address: AcpNativeAddress::Model,
        value: AcpNativeValue::Select(model.into()),
    };
    let mut catalog = AcpNativeCatalog {
        backend: "local".into(),
        options: vec![AcpNativeOption {
            address: entry.address.clone(),
            category: Some("model".into()),
            name: "Model".into(),
            description: None,
            read_only: None,
            state: AcpNativeState::Default,
            current: None,
            kind: AcpNativeKind::Select(vec![AcpNativeChoice {
                unavailable: false,
                id: model.into(),
                name: "Model A".into(),
                group: None,
                description: None,
            }]),
        }],
    };
    let native = &mut runtime.acp_options_state.native;
    native.bind("local");
    native.start(NativeAction::Load);
    assert!(
        native.apply_native_response(
            native.generation(),
            AcpNativeResponse::Catalog(catalog.clone())
        )
    );
    assert!(native.acp_native_selection().is_none());
    native.start(NativeAction::Select(entry.clone()));
    let generation = native.generation();
    assert!(send_gate(Some(&runtime), false, false, true).is_some());
    catalog.options[0].state = AcpNativeState::Confirmed;
    catalog.options[0].current = Some(entry.value.clone());
    assert!(
        runtime
            .acp_options_state
            .native
            .apply_native_response(generation, AcpNativeResponse::Catalog(catalog))
    );
    assert!(send_gate(Some(&runtime), false, false, true).is_none());

    let send = |runtime: &mut SessionRuntimeState<()>| {
        runtime.input_editor = iced::widget::text_editor::Content::with_text("hello");
        let SendInputEffect::Send(item) =
            prepare_send_input(runtime, &mut vec![], None, None, false, ChatSendBehavior::Queue, 1)
        else {
            panic!("expected chat request")
        };
        item.into_request(1, "s".into(), "hello".into(), vec![], None)
    };
    let first = send(&mut runtime);
    assert_eq!(first.agent.as_deref(), Some("writer"));
    assert!(first.model.is_none() && first.reasoning_effort.is_none());
    assert_eq!(first.acp_native_selection.unwrap().values, vec![entry]);
    runtime.acp_options_state.native_scope.as_mut().unwrap().session = Some("s".into());
    assert!(send(&mut runtime).acp_native_selection.is_none());
}

#[test]
fn collab_29_queue_keeps_each_binding_and_rejects_conflicts_before_consuming_files() {
    use crate::message::chat::send_input::{SendInputEffect, prepare_send_input};
    use crate::session::agent::SessionRuntimeState;
    use session_ui_types::{CollaborationDraft, CollaborationDraftSnapshot};
    let mut runtime = SessionRuntimeState::<()>::with_defaults("model".into());
    let mut queue = vec![];
    for key in ["review", "build"] {
        runtime.input_editor = iced::widget::text_editor::Content::with_text("请@甲 看图");
        runtime.collaboration = CollaborationDraft::restore(CollaborationDraftSnapshot {
            body: runtime.input_editor.text(),
            mentions: vec![vw_api_session::CollaborationMention {
                key: key.into(),
                label: "@甲".into(),
                start: 3,
                end: 7,
            }],
            ..Default::default()
        })
        .unwrap();
        let mut files = vec!["图.png".to_string()];
        let send = |r: &mut SessionRuntimeState<()>, files: &mut Vec<String>| {
            prepare_send_input(r, files, Some("/p".into()), None, false, ChatSendBehavior::Queue, 1)
        };
        runtime.workflow_mode_enabled = true;
        assert!(matches!(
            send(&mut runtime, &mut files),
            SendInputEffect::Rejected("mode_conflict")
        ));
        assert_eq!(files.len(), 1);
        runtime.workflow_mode_enabled = false;
        let SendInputEffect::Send(item) = send(&mut runtime, &mut files) else { panic!() };
        assert!(!item.goal_mode_enabled);
        queue.push(item);
        runtime.clear_input();
    }
    let second =
        queue.pop().unwrap().into_request(1, "s".into(), "请@甲 看图".into(), vec![], None);
    let first = queue.pop().unwrap().into_request(1, "s".into(), "请@甲 看图".into(), vec![], None);
    assert_ne!(first, second);
    assert_eq!(first.collaboration.unwrap().draft.mentions[0].key, "review");
    assert_eq!(second.collaboration.unwrap().draft.mentions[0].key, "build");
}

#[test]
fn collab_29_direct_requires_bound_tags_and_pasted_text_is_plain() {
    use crate::message::chat::send_input::collaboration_mode;
    use crate::session::agent::SessionRuntimeState;
    let mut runtime = SessionRuntimeState::<()>::new();
    runtime.collaboration.paste("@甲 参考文件").unwrap();
    assert_eq!(collaboration_mode(&runtime, false), Ok(None));
    let prefix = "/collab --direct ";
    let body = format!("{prefix}@甲 执行");
    runtime.collaboration = session_ui_types::CollaborationDraft::restore(
        session_ui_types::CollaborationDraftSnapshot {
            body,
            mentions: vec![vw_api_session::CollaborationMention {
                key: "a".into(),
                label: "@甲".into(),
                start: prefix.len(),
                end: prefix.len() + "@甲".len(),
            }],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        collaboration_mode(&runtime, false),
        Ok(Some(vw_api_session::CollaborationMode::Direct))
    );
    assert_eq!(collaboration_mode(&runtime, true), Err("mode_conflict"));
}
