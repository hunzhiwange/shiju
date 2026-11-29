//! 智能体系统提示词编辑器。

use super::identity_view as view;

#[test]
fn identity_view_builds_system_prompt_panel() {
    let app = crate::agents_state::AgentsSettingsState::default();
    let entry = app
        .entries
        .iter()
        .find(|entry| entry.key == app.selected_agent)
        .expect("selected agent should exist");

    let element = view(entry);

    assert_eq!(element.as_widget().children().len(), 1);
}
