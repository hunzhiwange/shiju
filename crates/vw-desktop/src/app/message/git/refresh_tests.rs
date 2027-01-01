use crate::app::message::git::GitMessage;
use crate::app::state::GitWorktreeOption;

#[test]
fn refresh_worktree_options_for_non_git_project_clears_state_without_error() {
    let temp = tempfile::TempDir::new().expect("tempdir");
    let project_path = temp.path().to_string_lossy().to_string();
    let (mut app, _task) = crate::app::App::new();
    app.navigation_tabs.project_path = Some(project_path.clone());
    app.git.git_worktree_options = vec![GitWorktreeOption {
        directory: "/old".to_string(),
        label: "old".to_string(),
        branch: Some("main".to_string()),
    }];
    app.git.selected_git_worktree_directory = Some("/old".to_string());
    app.git.git_worktree_options_loading = true;
    app.git.git_worktree_options_project_path = Some(project_path);
    app.git.git_worktree_menu_open = true;

    let _task = super::refresh::update(&mut app, GitMessage::RefreshWorktreeOptions);

    assert!(app.git.git_worktree_options.is_empty());
    assert_eq!(app.git.selected_git_worktree_directory, None);
    assert!(!app.git.git_worktree_options_loading);
    assert_eq!(app.git.git_worktree_options_project_path, None);
    assert!(!app.git.git_worktree_menu_open);
    assert_eq!(app.input_feedback.error_message, None);
}

#[test]
fn worktree_options_ready_error_resets_options_and_reports_error() {
    let (mut app, _task) = crate::app::App::new();
    app.git.git_worktree_options_project_path = Some("/project".to_string());
    app.git.git_worktree_options_loading = true;
    app.git.git_worktree_menu_open = true;
    app.git.git_worktree_options = vec![GitWorktreeOption {
        directory: "/old".to_string(),
        label: "old".to_string(),
        branch: None,
    }];

    let _task = super::refresh::update(
        &mut app,
        GitMessage::WorktreeOptionsReady {
            project_path: "/project".to_string(),
            result: Err("boom".to_string()),
        },
    );

    assert!(app.git.git_worktree_options.is_empty());
    assert_eq!(app.git.selected_git_worktree_directory, None);
    assert!(!app.git.git_worktree_menu_open);
    assert_eq!(app.input_feedback.error_message.as_deref(), Some("读取 Git worktree 失败: boom"));
}

#[test]
fn changed_files_ready_updates_files_and_clears_selection() {
    let (mut app, _task) = crate::app::App::new();
    app.git.git_changed_files_repo_path = Some("/repo".to_string());
    app.git.git_changed_files_loading = true;
    app.file_manager.file_manager_changes_refreshing = true;
    app.git.git_diff_selected_lines.push(crate::app::state::GitDiffSelectedLine {
        file: "old.rs".to_string(),
        line: 1,
        is_old: false,
        text: "x".to_string(),
    });
    app.git.git_diff_selected_range = Some(crate::app::state::GitDiffLineRange {
        file: "old.rs".to_string(),
        start: 2,
        end: 1,
        is_old: false,
    });
    app.git.git_diff_comment_draft = Some(crate::app::state::GitDiffCommentDraft {
        range: crate::app::state::GitDiffLineRange {
            file: "old.rs".to_string(),
            start: 1,
            end: 1,
            is_old: false,
        },
        editor: iced::widget::text_editor::Content::with_text("draft"),
    });

    let _task = super::refresh::update(
        &mut app,
        GitMessage::ChangedFilesReady {
            repo_path: Some("/repo".to_string()),
            files: vec!["src/main.rs".to_string()],
        },
    );

    assert_eq!(app.git.git_changed_files, vec!["src/main.rs"]);
    assert!(!app.git.git_changed_files_loading);
    assert!(!app.file_manager.file_manager_changes_refreshing);
    assert!(app.git.git_diff_selected_lines.is_empty());
    assert!(app.git.git_diff_selected_range.is_none());
    assert!(app.git.git_diff_comment_draft.is_none());
    assert_eq!(
        app.toast_state.active_toast.as_ref().map(|toast| toast.message.as_str()),
        Some("Git 更改已刷新")
    );
}

#[test]
fn changed_files_ready_expands_new_dirs_and_preserves_manual_collapse() {
    use crate::app::message::project::ProjectMessage;
    use crate::app::Message;

    let (mut app, _task) = crate::app::App::new();
    app.git.git_changed_files_repo_path = Some("/repo".to_string());
    app.file_manager.file_manager_show_changes = true;
    app.file_manager.file_manager_changes_refreshing = false;

    let _task = super::refresh::update(
        &mut app,
        GitMessage::ChangedFilesReady {
            repo_path: Some("/repo".to_string()),
            files: vec!["src/nested/lib.rs".to_string(), "README.md".to_string()],
        },
    );

    assert!(app.workspace_state.file_tree_expanded.contains(&"chg:src".to_string()));
    assert!(app.workspace_state.file_tree_expanded.contains(&"chg:src/nested".to_string()));
    assert!(!app.workspace_state.file_tree_expanded.contains(&"src".to_string()));

    let _ = app.update(Message::Project(Box::new(ProjectMessage::ToggleTreeDir(
        "chg:src/nested".into(),
    ))));
    let _ = super::refresh::update(
        &mut app,
        GitMessage::ChangedFilesReady {
            repo_path: Some("/repo".into()),
            files: vec!["src/nested/lib.rs".into(), "src/new/file.rs".into()],
        },
    );

    assert!(app.is_file_tree_dir_expanded("chg:src"));
    assert!(!app.is_file_tree_dir_expanded("chg:src/nested"));
    assert!(app.is_file_tree_dir_expanded("chg:src/new"));
}

#[test]
fn changed_files_ready_without_manual_refresh_does_not_create_toast() {
    let (mut app, _task) = crate::app::App::new();
    app.git.git_changed_files_repo_path = Some("/repo".to_string());
    app.file_manager.file_manager_changes_refreshing = false;
    app.toast_state.active_toast = None;

    let _task = super::refresh::update(
        &mut app,
        GitMessage::ChangedFilesReady {
            repo_path: Some("/repo".to_string()),
            files: vec!["README.md".to_string()],
        },
    );

    assert_eq!(app.git.git_changed_files, vec!["README.md"]);
    assert!(app.toast_state.active_toast.is_none());
}
