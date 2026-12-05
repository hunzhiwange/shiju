use crate::provider_state::{ProviderSettingsState, ProviderConnectState};
use crate::state::ModelSettingsState;
use crate::provider_message::SettingsMessage;

fn update(state: &mut ProviderSettingsState, message: SettingsMessage) {
    let endpoint = gateway_endpoint::GatewayEndpoint::new("127.0.0.1", 1);
    let _ = crate::provider_update::update(state, Some(&mut ModelSettingsState::default()), endpoint.clone(), desktop_config::ConfigAccess::new(endpoint, None), false, message);
}

// 验证提供商顶层消息转发及连接状态清理。

// 编译接线：引用父模块符号，确保测试片段仍由真实模块包含。
// 该冒烟用例只承担接线职责，具体行为由同领域测试覆盖。
#[test]
fn test_module_is_wired() {
    let module = module_path!();

    assert!(module.ends_with("tests"));
}

#[test]
fn update_forwards_close_and_clears_connect_state() {
    let mut state = ProviderSettingsState {
        connect_modal: Some(ProviderConnectState::default()),
        connect_error: Some(("invalid key".to_string()).into()),
        ..Default::default()
    };

    update(&mut state, SettingsMessage::ProviderConnectClose);

    assert!(state.connect_modal.is_none());
    assert!(state.connect_error.is_none());
}

#[test]
fn update_forwards_disconnect_request_payload_unchanged() {
    let mut state = ProviderSettingsState::default();
    let provider_id = " custom-provider/测试 ".to_string();

    update(
        &mut state,
        SettingsMessage::ProviderDisconnectRequested(provider_id.clone()),
    );

    assert_eq!(
        state.disconnect_confirm_provider_id.as_deref(),
        Some(provider_id.as_str())
    );
}

#[test]
fn update_forwards_disconnect_error_and_clears_confirmation() {
    let mut state = ProviderSettingsState {
        disconnect_confirm_provider_id: Some("openai".to_string()),
        ..Default::default()
    };

    update(
        &mut state,
        SettingsMessage::ProviderDisconnectDone(None, Err("disconnect denied".to_string().into())),
    );

    assert_eq!(state.save_error.as_deref(), Some("disconnect denied"));
    assert!(state.disconnect_confirm_provider_id.is_none());
}
