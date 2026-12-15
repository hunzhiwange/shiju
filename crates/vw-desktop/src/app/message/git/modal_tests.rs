use super::{GitMessage, update};
use crate::app::App;

fn test_app() -> App {
    App::new().0
}


#[test]
fn custom_diff_result_hides_inputs_and_shows_diff_view() {
    let mut app = test_app();
    app.navigation_tabs.active_preview_path = Some("/tmp/a.rs".to_string());
    app.navigation_panels.show_diff = false;

    let _ = update(
        &mut app,
        GitMessage::OpenCustomDiffResult {
            title: "Patch".to_string(),
            before: "old".to_string(),
            after: "new".to_string(),
        },
    );

    assert!(app.git.show_git_custom_diff_modal);
    assert!(app.git.git_custom_diff_hide_inputs);
    assert_eq!(app.git.git_custom_diff_title, "Patch");
    assert_eq!(app.git.git_custom_diff_before_editor.text(), "old");
    assert_eq!(app.git.git_custom_diff_after_editor.text(), "new");
    assert_eq!(app.navigation_tabs.active_preview_path, None);
    assert!(app.navigation_panels.show_diff);
}

#[test]
fn chat_text_diff_open_and_close_update_panel_state() {
    let mut app = test_app();
    app.git.chat_text_diff = Some(crate::app::state::ChatTextDiff {
        title: "stale".to_string(),
        file: "stale.rs".to_string(),
        before: "old".to_string(),
        after: "new".to_string(),
    });
    app.navigation_tabs.active_preview_path = Some("preview.rs".to_string());

    let _ = update(
        &mut app,
        GitMessage::OpenChatTextDiff {
            title: "Chat patch".to_string(),
            file: "main.rs".to_string(),
            before: "a".to_string(),
            after: "b".to_string(),
        },
    );

    assert!(app.git.chat_text_diff.is_none());
    assert!(app.git.show_git_custom_diff_modal);
    assert!(app.git.git_custom_diff_hide_inputs);
    assert_eq!(app.git.git_custom_diff_title, "Chat patch");
    assert_eq!(app.git.git_custom_diff_file.as_deref(), Some("main.rs"));
    assert_eq!(app.git.git_custom_diff_before_editor.text(), "a");
    assert_eq!(app.git.git_custom_diff_after_editor.text(), "b");
    assert!(app.navigation_panels.show_diff);
    assert!(app.file_manager.file_manager_show_changes);
    assert!(app.navigation_tabs.active_preview_path.is_none());

    let _ = update(&mut app, GitMessage::CloseChatTextDiff);
    assert!(app.git.git_custom_diff_file.is_none());
    assert!(app.git.chat_text_diff.is_none());
    assert!(!app.git.show_git_custom_diff_modal);
    assert!(!app.git.git_custom_diff_hide_inputs);
}
