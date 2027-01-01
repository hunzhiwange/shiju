use super::*;
use models::ChatRole;

fn message(role: ChatRole, content: &str) -> models::ChatMessage {
    models::ChatMessage {
        role,
        content: content.into(),
        model: None,
        think_timing: vec![],
        processing_timing: None,
    }
}

#[test]
fn search_finds_literal_occurrences_and_ignores_internal_messages() {
    let messages = [
        message(ChatRole::System, "A+B"),
        message(ChatRole::User, "中文a+b A+B"),
        message(ChatRole::Assistant, "<think>A+B</think>结果"),
        message(ChatRole::Tool, "A+B"),
    ];
    assert_eq!(matches(&messages, "A+B"), [(1, 6..9), (1, 10..13)]);
    assert_eq!(matches(&messages, "中文"), [(1, 0..6)]);
    assert_eq!(matches(&messages, "结果").len(), 1);
    assert!(matches(&messages, "").is_empty());
}

#[test]
fn prepending_history_preserves_the_selected_message_and_searches_earlier_on_request() {
    let mut app = App::new().0;
    app.session_state.active_session_id = Some("a".into());
    app.chat_view.chat = vec![message(ChatRole::User, "test")];
    let _ = open(&mut app, "a".into());
    let _ = query(&mut app, "test".into());
    app.chat_view.chat.insert(0, message(ChatRole::User, "test"));
    let _ = prepended(&mut app, 1);
    assert_eq!(highlighted(&app), Some(1));
    app.navigation_sidebar.session_find.as_mut().unwrap().earlier = true;
    app.chat_view.chat.insert(0, message(ChatRole::User, "test"));
    let _ = prepended(&mut app, 1);
    assert_eq!(highlighted(&app), Some(0));
    let _ = step(&mut app, false);
    assert_eq!(highlighted(&app), Some(2));
    app.session_state.active_session_id = Some("b".into());
    assert!(highlighted(&app).is_none());
    assert!(bar(&app).is_none());
}
