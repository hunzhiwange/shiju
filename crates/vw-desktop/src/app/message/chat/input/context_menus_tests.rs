#![allow(unused_must_use)]
use super::super::ClipboardPastePayload;
use super::{
    handle_add_context_menu_text_to_memos, handle_add_context_menu_text_to_stickies,
    handle_append_context_menu_text, handle_clipboard_paste_resolved,
    handle_close_fork_session_dialog, handle_close_input_context_menu,
    handle_close_message_context_menu, handle_close_reset_menu, handle_copy_context_menu_text,
    handle_copy_input_selection, handle_cut_input_selection, handle_open_input_context_menu,
    handle_open_message_context_menu, handle_paste_into_input,
    handle_search_context_menu_with_baidu, handle_search_context_menu_with_bing,
    handle_search_context_menu_with_google, handle_select_all_input, handle_toggle_reset_menu,
};
use crate::app::{App, Message};
use iced::widget::text_editor;

fn test_app() -> App {
    App::new().0
}

fn selected_editor(text: &str) -> text_editor::Content {
    let mut editor = text_editor::Content::with_text(text);
    editor.perform(text_editor::Action::SelectAll);
    editor
}

#[test]
fn context_menus_tests_module_is_wired() {
    assert!(module_path!().ends_with("context_menus_tests"));
}

#[test]
fn input_context_menu_open_close_and_select_all_sync_editor() {
    let mut app = test_app();
    app.current_session_runtime_mut().input_editor = text_editor::Content::with_text("select me");

    handle_open_input_context_menu(&mut app, 12.0, 24.0);

    assert!(app.session_state.input_context_menu.open);
    assert_eq!(app.session_state.input_context_menu.position, Some((12.0, 24.0)));

    handle_select_all_input(&mut app);

    assert!(!app.session_state.input_context_menu.open);
    assert_eq!(app.session_state.input_context_menu.position, None);
    assert_eq!(app.current_session_runtime().input_editor.text(), "select me");
    assert_eq!(app.session_state.input_editor.text(), "select me");

    handle_open_input_context_menu(&mut app, 1.0, 2.0);
    handle_close_input_context_menu(&mut app);

    assert!(!app.session_state.input_context_menu.open);
    assert_eq!(app.session_state.input_context_menu.position, None);
}

#[test]
fn input_context_menu_copy_cut_and_paste_handle_selection_state() {
    let mut app = test_app();
    app.current_session_runtime_mut().input_editor = selected_editor("copy me");
    handle_open_input_context_menu(&mut app, 4.0, 5.0);

    let _task = handle_copy_input_selection(&mut app);

    assert!(!app.session_state.input_context_menu.open);
    assert_eq!(app.session_state.input_context_menu.position, None);
    assert_eq!(app.current_session_runtime().input_editor.text(), "copy me");

    app.current_session_runtime_mut().input_editor = selected_editor("cut me");
    app.session_state.input_editor = text_editor::Content::with_text("stale");
    handle_open_input_context_menu(&mut app, 6.0, 7.0);

    let _task = handle_cut_input_selection(&mut app);

    assert!(!app.session_state.input_context_menu.open);
    assert_eq!(app.session_state.input_context_menu.position, None);
    assert_eq!(app.current_session_runtime().input_editor.text(), "");
    assert_eq!(app.session_state.input_editor.text(), "");

    handle_open_input_context_menu(&mut app, 8.0, 9.0);
    let _task = handle_paste_into_input(&mut app);

    assert!(!app.session_state.input_context_menu.open);
    assert_eq!(app.session_state.input_context_menu.position, None);
}





#[test]
fn clipboard_paste_resolved_updates_attachments_or_notifications() {
    let mut app = test_app();
    let image_path =
        std::env::temp_dir().join(format!("vw-desktop-clipboard-paste-{}.png", std::process::id()));
    std::fs::write(&image_path, b"image").unwrap();

    handle_clipboard_paste_resolved(
        &mut app,
        ClipboardPastePayload::AttachmentPath(image_path.to_string_lossy().to_string()),
    );

    assert_eq!(app.session_state.files.len(), 1);
    assert!(app.session_state.files[0].ends_with(".png"));
    assert!(std::path::Path::new(&app.session_state.files[0]).exists());
    let _ = std::fs::remove_file(image_path);

    handle_clipboard_paste_resolved(
        &mut app,
        ClipboardPastePayload::Error("bad paste".to_string()),
    );

    assert_eq!(app.notification_state.notifications.last().map(|item| item.message.as_str()), Some("bad paste"));

    let _task =
        handle_clipboard_paste_resolved(&mut app, ClipboardPastePayload::Text("hello".into()));
    let _task = handle_clipboard_paste_resolved(&mut app, ClipboardPastePayload::Empty);
}

#[test]
fn message_context_menu_copy_append_and_search_trim_text() {
    let mut app = test_app();

    handle_open_message_context_menu(&mut app, 42, 8.0, 9.0, "  rust lang  ".to_string());

    assert_eq!(app.session_state.chat_context_menu.target, Some(42));
    assert_eq!(app.session_state.chat_context_menu.position, Some((8.0, 9.0)));
    assert_eq!(app.session_state.chat_context_menu.text, "  rust lang  ");

    let _task = handle_copy_context_menu_text(&mut app);
    assert_eq!(app.session_state.chat_context_menu.target, None);
    assert_eq!(app.session_state.chat_context_menu.position, None);
    assert!(app.session_state.chat_context_menu.text.is_empty());

    app.session_state.chat_context_menu.text = " append me ".to_string();
    let _task = handle_append_context_menu_text(&mut app);
    assert!(app.session_state.chat_context_menu.text.is_empty());

    for (handler, expected) in [
        (
            handle_search_context_menu_with_baidu as fn(&mut App) -> iced::Task<Message>,
            "https://www.baidu.com/s?wd=",
        ),
        (handle_search_context_menu_with_google, "https://www.google.com/search?q="),
        (handle_search_context_menu_with_bing, "https://www.bing.com/search?q="),
    ] {
        app.session_state.chat_context_menu.text = "rust lang".to_string();
        let _task = handler(&mut app);
        assert!(
            app.session_state.chat_context_menu.text.is_empty(),
            "expected {expected} search to clear menu text"
        );
    }

    app.session_state.chat_context_menu.text = "   ".to_string();
    let _task = handle_copy_context_menu_text(&mut app);
    let _task = handle_append_context_menu_text(&mut app);
    app.session_state.chat_context_menu.text = "   ".to_string();
    let _task = handle_search_context_menu_with_google(&mut app);
    assert!(app.session_state.chat_context_menu.text.is_empty());
}

#[test]
fn message_context_menu_open_keeps_multiline_fallback_text() {
    let mut app = test_app();
    let fallback = "line1\nline2\nline3".to_string();

    handle_open_message_context_menu(&mut app, 42, 1.0, 2.0, fallback.clone());

    assert_eq!(app.session_state.chat_context_menu.text, fallback);
}

#[test]
fn message_context_menu_prefers_active_text_selection_over_fallback_text() {
    let mut app = test_app();
    app.chat_view.chat_message_editors.push(selected_editor("selected message"));

    handle_open_message_context_menu(&mut app, 0, 3.0, 4.0, "fallback".to_string());

    assert_eq!(app.session_state.chat_context_menu.target, Some(0));
    assert_eq!(app.session_state.chat_context_menu.position, Some((3.0, 4.0)));
    assert_eq!(app.session_state.chat_context_menu.text, "selected message");
}

#[test]
fn markdown_context_menu_copies_selected_text() {
    let mut app = test_app();
    app.chat_view.chat_message_editors.push(selected_editor("hidden markdown source"));
    app.chat_view.chat_markdown_block_editors.insert(0, selected_editor("可见选区"));

    handle_open_message_context_menu(&mut app, 0, 3.0, 4.0, "fallback".to_string());

    assert_eq!(app.session_state.chat_context_menu.text, "可见选区");
}

#[test]
fn markdown_context_menu_falls_back_to_full_visible_text() {
    let mut app = test_app();
    app.chat_view.chat_message_editors.push(text_editor::Content::with_text("# source"));
    app.chat_view.chat_markdown_block_editors.insert(0, text_editor::Content::with_text("标题"));
    let visible = "# source\n\nparagraph".to_string();

    handle_open_message_context_menu(&mut app, 0, 1.0, 2.0, visible.clone());

    assert_eq!(app.session_state.chat_context_menu.text, visible);
}

#[test]
fn message_context_menu_close_and_reset_dialog_state_are_local() {
    let mut app = test_app();

    handle_open_message_context_menu(&mut app, 7, 1.0, 2.0, "text".to_string());
    handle_close_message_context_menu(&mut app);

    assert_eq!(app.session_state.chat_context_menu.target, None);
    assert_eq!(app.session_state.chat_context_menu.position, None);
    assert!(app.session_state.chat_context_menu.text.is_empty());

    let anchor = crate::app::message::chat::ForkSessionAnchor {
        session_id: "source".into(),
        directory: "/repo".into(),
        user_message_id: "user-3".into(),
        open_generation: 0,
    };
    app.session_state.chat_fork_dialog = Some(crate::app::message::chat::ForkSessionDialog {
        anchor: anchor.clone(),
        prompt: String::new(),
        in_progress: false,
    });
    assert_eq!(app.session_state.chat_reset_menu_idx, None);

    handle_toggle_reset_menu(&mut app, 4);
    assert!(app.session_state.chat_fork_dialog.is_none());
    assert_eq!(app.session_state.chat_reset_menu_idx, Some(4));

    handle_toggle_reset_menu(&mut app, 4);
    assert_eq!(app.session_state.chat_reset_menu_idx, None);

    app.session_state.chat_fork_dialog = Some(crate::app::message::chat::ForkSessionDialog {
        anchor,
        prompt: String::new(),
        in_progress: false,
    });
    handle_close_fork_session_dialog(&mut app);
    assert!(app.session_state.chat_fork_dialog.is_none());

    app.session_state.chat_reset_menu_idx = Some(9);
    handle_close_reset_menu(&mut app);
    assert_eq!(app.session_state.chat_reset_menu_idx, None);
}

#[test]
fn message_context_menu_add_to_memos_and_stickies_closes_menu() {
    let mut app = test_app();

    handle_open_message_context_menu(&mut app, 11, 5.0, 6.0, "摘录到备忘录".to_string());
    let _task = handle_add_context_menu_text_to_memos(&mut app);
    assert_eq!(app.session_state.chat_context_menu.target, None);
    assert_eq!(app.session_state.chat_context_menu.position, None);
    assert!(app.session_state.chat_context_menu.text.is_empty());

    handle_open_message_context_menu(&mut app, 12, 7.0, 8.0, "摘录到便签".to_string());
    let _task = handle_add_context_menu_text_to_stickies(&mut app);
    assert_eq!(app.session_state.chat_context_menu.target, None);
    assert_eq!(app.session_state.chat_context_menu.position, None);
    assert!(app.session_state.chat_context_menu.text.is_empty());

    handle_open_message_context_menu(&mut app, 13, 1.0, 2.0, "   ".to_string());
    let _task = handle_add_context_menu_text_to_memos(&mut app);
    assert!(app.session_state.chat_context_menu.text.is_empty());
}

#[test]
fn clipboard_round_trip_selects_only_available_context_and_keeps_files_atomic() {
    use crate::app::state::{SkillsCatalogItem, SkillsCatalogKind};
    use desktop_chat_input::input_panel::input_menu::marked_selection;
    let mut app = test_app();
    app.agents_settings.entries.clear();
    app.agents_settings.available_tools = vec!["read".into()];
    app.agents_settings.registered_tools = None;
    app.skills_settings.catalog = vec![SkillsCatalogItem {
        id: "bundled:shiju-cli-workbench".into(),
        title: "shiju-cli-workbench".into(),
        description: String::new(),
        kind: SkillsCatalogKind::Personal,
        resource_count: 0,
        installed: true,
        enabled: true,
        source: "test".into(),
        source_path: None,
    }];
    let text =
        "[[skill:bundled:shiju-cli-workbench]]看[[tool:read]] [[tool:unknown]] @\"目录/a b.rs:3\"";
    handle_clipboard_paste_resolved(&mut app, ClipboardPastePayload::Text(text.to_owned()));
    assert!(!app.input_suggestions.show_file_search);
    handle_select_all_input(&mut app);
    let runtime = app.current_session_runtime();
    assert_eq!(runtime.input_editor.text(), "看 [[tool:unknown]] @\"目录/a b.rs:3\"");
    assert_eq!(marked_selection(&runtime.input_editor, &runtime.tool_selector), text);
    assert!(runtime.collaboration.mentions().is_empty());
    handle_cut_input_selection(&mut app);
    let runtime = app.current_session_runtime();
    assert!(runtime.input_editor.text().is_empty());
    assert!(!runtime.tool_selector.has_manual_context_selection());
}

#[test]
fn standalone_tag_can_be_selected_and_cut_without_source_text() {
    use desktop_chat_input::input_panel::input_menu::marked_selection;
    let mut app = test_app();
    app.current_session_runtime_mut().tool_selector.select_manual_skill("review");
    handle_select_all_input(&mut app);
    let runtime = app.current_session_runtime();
    assert_eq!(marked_selection(&runtime.input_editor, &runtime.tool_selector), "[[skill:review]]");
    handle_cut_input_selection(&mut app);
    assert!(!app.current_session_runtime().tool_selector.has_manual_context_selection());
}
