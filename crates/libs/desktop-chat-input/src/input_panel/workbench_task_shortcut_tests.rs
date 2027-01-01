use super::*;

#[test]
fn scheduler_opens_each_supported_mode() {
    assert_eq!(Mode::ALL, [Mode::CLIENT_ACP, Mode::NATIVE_ACP, Mode::Tui]);
    for mode in Mode::ALL {
        assert!(matches!(open_agents(mode), Message::WorkbenchTaskSchedulerPageChanged(
            Some(Page::Agents { mode: selected, .. })) if mode == selected));
    }
}
