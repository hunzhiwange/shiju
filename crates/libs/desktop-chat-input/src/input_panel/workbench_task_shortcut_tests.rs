use super::*;

#[test]
fn collab_33_explicit_entry_is_distinct_from_prompt_modes() {
    assert!(matches!(
        collaborate(),
        Message::WorkbenchTaskSchedulerPageChanged(Some(Page::Collaboration))
    ));
    for mode in Mode::ALL {
        assert!(matches!(open_agents(mode), Message::WorkbenchTaskSchedulerPageChanged(
            Some(Page::Agents { mode: selected, .. })) if mode == selected));
    }
}
