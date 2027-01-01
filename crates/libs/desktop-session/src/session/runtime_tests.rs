use super::runtime::*;

#[test]
fn sorted_unique_tools_trims_drops_blanks_sorts_and_deduplicates() {
    let tools = vec![
        " write ".to_string(),
        String::new(),
        "read".to_string(),
        "  ".to_string(),
        "write".to_string(),
    ];

    assert_eq!(sorted_unique_tools(tools), vec!["read", "write"]);
}

#[test]
fn intersect_tools_preserves_left_order_and_duplicates() {
    let left = vec!["write".to_string(), "read".to_string(), "write".to_string()];
    let right = vec!["read".to_string(), "write".to_string()];

    assert_eq!(intersect_tools(&left, &right), left);
    assert!(intersect_tools(&left, &["shell".to_string()]).is_empty());
}

#[test]
fn request_allowed_tools_from_inventory_uses_filtered_tools() {
    let mut runtime = desktop_chat_tools::state::SessionToolSelectorState::default();
    let inventory = SessionToolInventory {
        base_tools: vec!["file_read".to_string(), "file_write".to_string()],
        restricts_tools: false,
    };

    assert_eq!(request_allowed_tools_from_inventory(&runtime, &inventory), None);

    runtime.toggle_tool(&inventory.base_tools, "file_write");

    assert_eq!(
        request_allowed_tools_from_inventory(&runtime, &inventory),
        Some(vec!["file_read".to_string()])
    );
}

#[test]
fn request_allowed_tools_from_inventory_preserves_agent_restriction() {
    let runtime = desktop_chat_tools::state::SessionToolSelectorState::default();
    let inventory = SessionToolInventory {
        base_tools: vec!["file_read".to_string()],
        restricts_tools: true,
    };

    assert_eq!(
        request_allowed_tools_from_inventory(&runtime, &inventory),
        Some(vec!["file_read".to_string()])
    );
}

#[test]
fn request_allowed_tools_from_inventory_preserves_empty_restriction() {
    let runtime = desktop_chat_tools::state::SessionToolSelectorState::default();
    let inventory = SessionToolInventory {
        base_tools: vec![String::new(), "  ".to_string()],
        restricts_tools: true,
    };

    assert_eq!(request_allowed_tools_from_inventory(&runtime, &inventory), Some(vec![]));
}

#[test]
fn native_reset_without_connection_only_clears_draft_intent() {
    use crate::message::chat::native::{Native, NativeAction, NativeReply, NativeScope};
    use vw_api_acp_model::native_options::*;
    let mut scope = NativeScope::draft(
        &gateway_endpoint::GatewayEndpoint::new("localhost", 1),
        None,
        "chat".into(),
        Some("p".into()),
        Some("/repo".into()),
        "acp-trae".into(),
        "trae".into(),
    );
    for session in [None, Some("live".to_owned())] {
        scope.session = session;
        let mut state = Native::default();
        state.restore_native(Some(AcpNativeSelection {
            backend: "trae".into(),
            values: vec![AcpNativeEntry {
                address: AcpNativeAddress::Model,
                value: AcpNativeValue::Select("saved".into()),
            }],
        }));
        state.start(NativeAction::Reset);
        let reply = NativeReply {
            scope: scope.clone(),
            generation: state.generation(),
            response: AcpNativeResponse::Failed(AcpNativeError::ConnectionRequired),
        };
        assert!(state.apply_reply(&scope, reply));
        assert_eq!(state.acp_native_selection().is_none(), scope.session.is_none());
        assert_eq!(state.ready("trae"), scope.session.is_none());
        state.start(NativeAction::Retry);
        let retry = state.take_native_request().unwrap();
        assert_eq!(
            retry.action,
            if scope.session.is_none() { NativeAction::Retry } else { NativeAction::Reset }
        );
    }
}

#[test]
fn acp_native_17_preset_is_draft_intent_only() {
    use crate::message::chat::native::{Native, NativeAction, NativeReply, NativeScope};
    use vw_api_acp_model::native_options::*;
    let mut scope = NativeScope::draft(
        &gateway_endpoint::GatewayEndpoint::new("localhost", 1),
        None,
        "chat".into(),
        Some("p".into()),
        Some("/repo".into()),
        "acp-claude".into(),
        "claude".into(),
    );
    let entry = AcpNativeEntry {
        address: AcpNativeAddress::Config("model".into()),
        value: AcpNativeValue::Select("opus".into()),
    };
    let catalog = |current| {
        AcpNativeResponse::Catalog(AcpNativeCatalog {
            backend: "claude".into(),
            options: vec![AcpNativeOption {
                address: entry.address.clone(),
                category: Some("model".into()),
                name: "Model".into(),
                description: None,
                current,
                state: AcpNativeState::Preset,
                read_only: None,
                kind: AcpNativeKind::Select(vec![AcpNativeChoice {
                    unavailable: false,
                    id: "opus".into(),
                    name: "Opus".into(),
                    description: None,
                    group: None,
                }]),
            }],
        })
    };
    let mut state = Native::default();
    state.bind("claude");
    for (action, selected) in [
        (NativeAction::Load, false),
        (NativeAction::Select(entry.clone()), true),
        (NativeAction::Retry, true),
        (NativeAction::Reset, false),
    ] {
        state.start(action);
        let request = state.take_native_request().unwrap();
        assert_eq!(request.acp_native_selection.is_some(), selected);
        assert!(!state.ready("claude"));
        let reply = NativeReply {
            scope: scope.clone(),
            generation: request.generation,
            response: catalog(selected.then(|| entry.value.clone())),
        };
        assert!(state.apply_reply(&scope, reply));
        assert!(state.ready("claude"));
        assert_eq!(state.acp_native_selection().is_some(), selected);
    }
    scope.session = Some("live".into());
    state.refresh_live();
    let reply = NativeReply {
        scope: scope.clone(),
        generation: state.generation(),
        response: catalog(Some(entry.value.clone())),
    };
    assert!(state.apply_reply(&scope, reply));
    assert_eq!(state.native_error(), Some(AcpNativeError::Stale));
    assert!(state.acp_native_selection().is_none());
    assert!(!state.ready("claude"));
}

#[test]
fn acp_native_17_window_form_step_and_agent_isolate_live_readback() {
    use crate::message::chat::native::{Native, NativeAction, NativeReply, NativeScope};
    use vw_api_acp_model::native_options::*;
    let mut scope = NativeScope::draft(
        &gateway_endpoint::GatewayEndpoint::new("localhost", 1),
        Some(iced::window::Id::unique()),
        "form".into(),
        Some("p".into()),
        Some("/repo".into()),
        "writer".into(),
        "local".into(),
    );
    scope.step = Some("one".into());
    scope.session = Some("s".into());
    let mut first = Native::default();
    first.bind("local");
    let mut second = first.clone();
    for state in [&mut first, &mut second] {
        state.start(NativeAction::Load);
    }
    let reply = NativeReply {
        scope: scope.clone(),
        generation: first.generation(),
        response: AcpNativeResponse::Catalog(AcpNativeCatalog {
            backend: "local".into(),
            options: [("fast", AcpNativeState::Confirmed), ("other", AcpNativeState::Default)]
                .into_iter()
                .map(|(id, state)| AcpNativeOption {
                    address: AcpNativeAddress::Config(id.into()),
                    category: None,
                    name: id.into(),
                    description: None,
                    read_only: None,
                    state,
                    kind: AcpNativeKind::Boolean,
                    current: Some(AcpNativeValue::Boolean(true)),
                })
                .collect(),
        }),
    };
    assert!(!second.apply_reply(&scope, reply.clone()));
    for changed in [
        NativeScope { window: Some(iced::window::Id::unique()), ..scope.clone() },
        NativeScope { project: Some("q".into()), ..scope.clone() },
        NativeScope { form: "other".into(), ..scope.clone() },
        NativeScope { step: Some("two".into()), ..scope.clone() },
        NativeScope { agent: "reviewer".into(), ..scope.clone() },
    ] {
        assert!(!first.apply_reply(&changed, reply.clone()));
    }
    assert!(first.apply_reply(&scope, reply.clone()));
    assert_eq!(
        first.acp_native_selection().unwrap().values,
        vec![AcpNativeEntry {
            address: AcpNativeAddress::Config("fast".into()),
            value: AcpNativeValue::Boolean(true),
        }]
    );
    assert!(first.ready("local"));
    assert!(second.acp_native_selection().is_none());
    second.cancel_load();
    assert!(!second.native_pending());
    first.start(NativeAction::Select(AcpNativeEntry {
        address: AcpNativeAddress::Config("fast".into()),
        value: AcpNativeValue::Boolean(false),
    }));
    assert!(!first.apply_reply(&scope, reply));
    assert!(first.apply_native_response(
        first.generation(),
        AcpNativeResponse::Failed(AcpNativeError::Busy)
    ));
    assert!(!first.ready("local"));
}

#[test]
fn acp_native_17_unstarted_fork_and_source_change_cancel_preview() {
    use crate::message::chat::{acp_options::ConfirmedSource, native::NativeAction};
    use vw_api_acp_model::{acp_model_source::AcpModelSource, native_options::AcpNativeResponse};
    let mut runtime = crate::session::agent::SessionRuntimeState::<()>::default();
    runtime.fork_execution_started = Some(false);
    runtime.acp_model_source = AcpModelSource::CliLocal;
    runtime.acp_agent = Some("local".into());
    assert!(runtime.acp_draft("fork"));
    runtime.acp_options_state.native.bind("local");
    runtime.acp_options_state.native.start(NativeAction::Load);
    let old = runtime.acp_options_state.native.generation();
    assert!(runtime.native_blocked());
    runtime.confirm_acp_source_saved(ConfirmedSource {
        source: AcpModelSource::SessionModel,
        model: Some("provider/model".into()),
    });
    assert!(
        !runtime
            .acp_options_state
            .native
            .apply_native_response(old, AcpNativeResponse::NoCapability)
    );
    assert_eq!(runtime.model, "provider/model");
    assert!(!runtime.native_blocked());
}
