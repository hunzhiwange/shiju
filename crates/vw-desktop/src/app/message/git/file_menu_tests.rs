use super::super::update;
use super::*;
use iced::Point;

#[test]
fn patch_menu_uses_chat_directory_and_never_opens_the_rollback_menu() {
    let mut app = App::new().0;
    app.navigation_tabs.project_path = Some("/project".into());
    app.git.selected_git_worktree_directory = Some("/checkout".into());
    app.cursor_position = Point::new(102.0, 87.0);
    let _ = update(&mut app, GitMessage::OpenChatFileMenu("小说/第一 章.md".into()));
    let menu = &app.session_state.chat_context_menu;
    assert_eq!(menu.position, Some((102.0, 87.0)));
    let file = menu.file.as_ref().unwrap();
    assert_eq!(file.directory, "/project");
    assert_eq!(file.path, "小说/第一 章.md");
    assert!(target(&app.git).is_none());
    assert!(app.git.file_to_discard.is_none());
}

#[test]
fn git_menu_is_bound_to_the_selected_checkout_and_closes_after_use() {
    let mut app = App::new().0;
    app.navigation_tabs.project_path = Some("/project".into());
    app.git.selected_git_worktree_directory = Some("/checkout".into());
    app.cursor_position = Point::new(170.0, 245.0);
    let _ = update(&mut app, GitMessage::OpenDiffFileMenu("src/lib.rs".into()));
    assert_eq!(target(&app.git), Some(("src/lib.rs", None)));
    assert_eq!(app.git.file_menu_anchor, Some(("/checkout".into(), app.cursor_position)));
    app.git.selected_git_worktree_directory = Some("/other".into());
    let _ = update(&mut app, GitMessage::DiffFileAction(Action::AddToChat));
    assert!(target(&app.git).is_none());
    assert!(app.current_session_runtime().input_editor.text().is_empty());
}

#[test]
fn only_git_changes_start_a_confirmation_and_cancel_clears_the_origin() {
    let mut app = App::new().0;
    app.navigation_tabs.project_path = Some("/project".into());
    let _ = update(&mut app, GitMessage::OpenDiffFileMenu("src/lib.rs".into()));
    let _ = update(&mut app, GitMessage::RevertDiffFile("src/lib.rs".into()));
    assert!(target(&app.git).is_none());
    assert_eq!(app.git.file_to_discard.as_deref(), Some("src/lib.rs"));
    let _ = update(&mut app, GitMessage::CancelDiscardFile);
    assert!(app.git.file_to_discard.is_none());
    assert!(app.git.file_menu_anchor.is_none());

    app.git.git_repository.history = true;
    let _ = update(&mut app, GitMessage::RevertDiffFile("src/lib.rs".into()));
    assert!(app.git.file_to_discard.is_none());
}

#[test]
fn history_targets_the_selected_snapshot_and_cannot_offer_revert() {
    let mut state = State::new(true, true);
    state.git_repository.history = true;
    state.git_repository.detail = Some(vw_api_git::GitHistoryDetailDto {
        message: String::new(),
        files: vec![vw_api_git::GitHistoryFileDto {
            path: "old.md".into(),
            old_path: None,
            status: vw_api_git::GitFileStatus::Deleted,
            old_content: Some("before".into()),
            new_content: None,
            notice: None,
            insertions: 0,
            deletions: 1,
        }],
    });
    state.git_repository.file_menu = Some(0);
    assert_eq!(target(&state), Some(("old.md", Some(0))));
    state.git_repository.file_menu = Some(1);
    assert!(target(&state).is_none());
}

#[test]
fn open_editor_opens_working_tree_file_and_history_snapshot_in_standalone_editor() {
    use crate::app::Screen;
    use desktop_navigation::panel::tabs::EDITOR_TAB_ID;

    let mut app = App::new().0;
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/project".into());
    app.git.selected_git_worktree_directory = Some("/checkout".into());
    let _ = update(&mut app, GitMessage::OpenDiffFileMenu("src/lib.rs".into()));
    let _ = update(&mut app, GitMessage::DiffFileAction(Action::OpenEditor));

    let expected_path = std::path::Path::new("/checkout").join("src/lib.rs");
    let expected_path = expected_path.to_string_lossy();
    assert!(target(&app.git).is_none());
    assert_eq!(app.navigation_tabs.screen, Screen::Preview);
    assert_eq!(app.navigation_tabs.active_tab_id.as_deref(), Some(EDITOR_TAB_ID));
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some(expected_path.as_ref()));
    let tab = app
        .navigation_tabs
        .preview_tabs
        .iter()
        .find(|tab| tab.path == expected_path.as_ref())
        .unwrap();
    assert!(!tab.read_only);
    assert_eq!(tab.standalone_project_root.as_deref(), Some("/checkout"));

    app.git.git_repository.history = true;
    app.git.git_repository.repo_path = Some("/checkout".into());
    app.git.git_repository.selected = Some("1234567890abcdef".into());
    app.git.git_repository.detail = Some(vw_api_git::GitHistoryDetailDto {
        message: String::new(),
        files: vec![vw_api_git::GitHistoryFileDto {
            path: "old.md".into(),
            old_path: None,
            status: vw_api_git::GitFileStatus::Deleted,
            old_content: Some("historical snapshot".into()),
            new_content: None,
            notice: None,
            insertions: 0,
            deletions: 1,
        }],
    });
    anchor(&mut app, Source::Inline);
    app.git.git_repository.file_menu = Some(0);
    let _ = update(&mut app, GitMessage::DiffFileAction(Action::OpenEditor));

    let snapshot_key = "git-history:///checkout/1234567890abcdef/old.md";
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some(snapshot_key));
    let snapshot_tab =
        app.navigation_tabs.preview_tabs.iter().find(|tab| tab.path == snapshot_key).unwrap();
    assert!(snapshot_tab.read_only);
    assert_eq!(snapshot_tab.content, "historical snapshot");
}
