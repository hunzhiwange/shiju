use super::*;
use iced::{Point, widget::text_editor};

#[test]
fn file_menu_replaces_text_menu_and_appends_quoted_reference_once() {
    let mut app = App::new().0;
    let root = std::env::temp_dir().join("menu-project");
    app.navigation_tabs.project_path = Some(root.to_string_lossy().into_owned());
    app.current_session_runtime_mut().input_editor = text_editor::Content::with_text("请检查");
    app.session_state.chat_context_menu.open(42, 1.0, 2.0, "old selection".into());
    let _ = open(
        &mut app,
        FileMenuRequest {
            path: root.join("小说/第一 章.md").to_string_lossy().into_owned(),
            point: Point::new(23.0, 35.0),
        },
    );
    let menu = &app.session_state.chat_context_menu;
    assert!(menu.target.is_none());
    assert!(menu.text.is_empty());
    assert_eq!(menu.position, Some((23.0, 35.0)));
    let _ = apply(&mut app, Action::AddToChat);
    let _ = apply(&mut app, Action::AddToChat);
    assert_eq!(app.current_session_runtime().input_editor.text(), "请检查 @\"小说/第一 章.md\" ");
    assert!(app.session_state.chat_context_menu.file.is_none());
    assert!(app.session_state.chat_context_menu.position.is_none());
}

#[test]
fn relative_and_absolute_paths_refer_to_the_same_worktree_file() {
    let root = std::env::temp_dir().join("worktree");
    let directory = root.to_str().unwrap();
    let path = root.join("src").join("界面.rs");
    let absolute = path.to_str().unwrap();
    let expected = (absolute.to_owned(), "src/界面.rs".to_owned());
    assert_eq!(file_paths(directory, absolute), expected);
    assert_eq!(file_paths(directory, "src/界面.rs").1, expected.1);
    assert_eq!(file_paths(directory, "tests/界面.rs").1, "tests/界面.rs");
}

#[test]
fn file_events_omit_contents_and_paths_from_debug_logs() {
    let event = ChatMessage::FileMenuFinished(0, Outcome::Text("private content".into()));
    assert!(!format!("{event:?}").contains("private content"));
    let request = FileMenuRequest { path: "private path".into(), point: Point::ORIGIN };
    assert!(!format!("{request:?}").contains("private path"));
}
