use super::*;

#[test]
fn to_session_history_preserves_tool_role() {
    let turns = vec![ChatMessage {
        role: "tool".to_string(),
        content: "tool shell\npwd\n/Users/demo\n".to_string(),
    }];

    let history = channel_support::session_events::to_session_history(&turns);

    assert_eq!(history.len(), 1);
    assert_eq!(history[0].role, session_port::ui_types::ChatRole::Tool);
    assert_eq!(history[0].content, turns[0].content);
}
