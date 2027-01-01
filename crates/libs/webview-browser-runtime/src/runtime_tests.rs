use crate::runtime::SAFARI_USER_AGENT;
use webview_core::events::UserEvent;

#[cfg(target_os = "macos")]
#[test]
fn embedded_browser_only_stays_visible_for_its_desktop_and_visible_peers() {
    use crate::macos_visibility::should_show;

    let group = [21, 22];
    for helper in group {
        for frontmost in [10, 21, 22] {
            assert!(should_show(true, Some(frontmost), 10, helper, &group));
            assert!(!should_show(false, Some(frontmost), 10, helper, &group));
        }
        assert!(!should_show(true, Some(23), 10, helper, &group));
        assert!(!should_show(true, None, 10, helper, &group));
    }
    assert!(!should_show(true, Some(22), 10, 21, &[]));
}

#[test]
fn constants_keep_expected_defaults() {
    assert!(SAFARI_USER_AGENT.contains("Safari/605.1.15"));
}

#[test]
fn user_event_open_url_keeps_url_payload() {
    assert_eq!(
        UserEvent::OpenUrl("https://example.com".to_string()),
        UserEvent::OpenUrl("https://example.com".to_string())
    );
}
