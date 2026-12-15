use crate::git_panel::diff_view::GitDiffCommentDraft;
use crate::git_panel::diff_view::GitDiffContextMenuState;
use crate::git_panel::diff_view::GitDiffLineRange;
use crate::git_panel::{ops::DiffFileMeta, utils::FileStatus};
use crate::message_git::messages::GitMessage;
use crate::state::State as Fixture;
use desktop_workspace::workspace_state::GitDiffSelectedLine;
fn test_app() -> Fixture {
    Fixture::default()
}
fn update(app: &mut Fixture, message: GitMessage) {
    let _ = crate::message_git::controller::diff::update(
        app,
        &Default::default(),
        &mut Vec::new(),
        message,
    );
}
fn selected(file: &str, line: usize, is_old: bool, text: &str) -> GitDiffSelectedLine {
    GitDiffSelectedLine { file: file.to_string(), line, is_old, text: text.to_string() }
}
fn range(file: &str, start: usize, end: usize, is_old: bool) -> GitDiffLineRange {
    GitDiffLineRange { file: file.to_string(), start, end, is_old }
}

fn app_with_selected_text_file() -> Fixture {
    let mut app = Fixture {
        git_diff_file_metas: vec![DiffFileMeta {
            path: "src/main.rs".into(),
            status: FileStatus::Modified,
            submodule_needs_commit: false,
            #[cfg(not(target_arch = "wasm32"))]
            old_oid: None,
            old_size: 9,
            new_size: 15,
            new_exists: true,
            insertions: 2,
            deletions: 1,
        }],
        staged_files_selected: vec!["src/main.rs".into(), "image.png".into()],
        staged_hunks_selected: vec![("src/main.rs".into(), 0)],
        ..Default::default()
    };
    app.git_diff_contents.insert(
        "src/main.rs".into(),
        ("same\nold\n".into(), "same\nnew\nadded\n".into()),
    );
    app
}

#[test]
fn unchecking_a_line_preserves_the_rest_of_a_selected_file() {
    let mut app = app_with_selected_text_file();

    let _ = crate::message_git::controller::update(
        &mut app,
        &Default::default(),
        &mut Vec::new(),
        GitMessage::ToggleStageLine("src/main.rs".into(), 1, false),
    );

    assert_eq!(app.staged_files_selected, ["image.png"]);
    assert!(app.staged_hunks_selected.is_empty());
    assert_eq!(app.staged_old_lines_selected, [("src/main.rs".to_owned(), 1)]);
    assert_eq!(app.staged_lines_selected, [("src/main.rs".to_owned(), 2)]);
}

#[test]
fn clearing_an_old_line_from_the_context_menu_keeps_new_lines_selected() {
    let mut app = app_with_selected_text_file();
    app.git_diff_context_menu = Some(GitDiffContextMenuState {
        file: "src/main.rs".into(),
        line: 1,
        is_old: true,
        x: 0.0,
        y: 0.0,
    });

    update(&mut app, GitMessage::ClearDiffContextStageLines);

    assert_eq!(app.staged_files_selected, ["image.png"]);
    assert!(app.staged_hunks_selected.is_empty());
    assert!(app.staged_old_lines_selected.is_empty());
    assert_eq!(
        app.staged_lines_selected,
        [("src/main.rs".to_owned(), 1), ("src/main.rs".to_owned(), 2)]
    );
    assert!(app.git_diff_context_menu.is_none());
}

#[test]
fn toggle_diff_line_selection_adds_and_removes_same_line() {
    let mut app = test_app();

    update(
        &mut app,
        GitMessage::ToggleDiffLineSelection(
            "src/main.rs".to_string(),
            4,
            false,
            "+new".to_string(),
        ),
    );
    assert_eq!(app.git_diff_selected_lines.len(), 1);
    assert_eq!(app.git_diff_selected_lines[0].text, "+new");

    update(
        &mut app,
        GitMessage::ToggleDiffLineSelection(
            "src/main.rs".to_string(),
            4,
            false,
            "+new".to_string(),
        ),
    );
    assert_eq!(app.git_diff_selected_lines.len(), 0);
}
#[test]
fn toggle_diff_line_selection_clears_range_and_distinguishes_diff_side() {
    let mut app = test_app();
    app.git_diff_selected_range = Some(range("src/main.rs", 4, 6, false));
    app.git_diff_selected_lines = vec![selected("src/main.rs", 4, true, "-old")];

    update(
        &mut app,
        GitMessage::ToggleDiffLineSelection(
            "src/main.rs".to_string(),
            4,
            false,
            "+new".to_string(),
        ),
    );

    assert!(app.git_diff_selected_range.is_none());
    assert_eq!(app.git_diff_selected_lines.len(), 2);
    assert!(app.git_diff_selected_lines.iter().any(|line| line.is_old));
    assert!(app.git_diff_selected_lines.iter().any(|line| !line.is_old));
}
#[test]
fn drag_select_start_clears_transient_selection_state() {
    let mut app = test_app();
    app.git_diff_comment_draft = Some(GitDiffCommentDraft {
        range: range("old.rs", 1, 1, true),
        editor: iced::widget::text_editor::Content::new(),
    });
    app.git_diff_context_menu = Some(GitDiffContextMenuState {
        file: "old.rs".to_string(),
        line: 1,
        is_old: true,
        x: 1.0,
        y: 2.0,
    });
    app.git_diff_selected_range = Some(range("old.rs", 1, 2, true));

    update(
        &mut app,
        GitMessage::DiffDragSelectStart("new.rs".to_string(), 7, false, "+line".to_string()),
    );

    assert!(app.git_diff_comment_draft.is_none());
    assert!(app.git_diff_context_menu.is_none());
    assert!(app.git_diff_selected_range.is_none());
    assert!(app.git_diff_dragging);
    assert_eq!(app.git_diff_drag_start_text.as_deref(), Some("+line"));
    let drag_range = app.git_diff_drag_range.as_ref().expect("drag range should be initialized");
    assert_eq!(drag_range.file, "new.rs");
    assert_eq!((drag_range.start, drag_range.end), (7, 7));
    assert!(!drag_range.is_old);
}
#[test]
fn drag_select_end_without_range_stops_dragging_and_consumes_start_text() {
    let mut app = test_app();
    app.git_diff_dragging = true;
    app.git_diff_drag_start_text = Some("unused".to_string());

    update(&mut app, GitMessage::DiffDragSelectEnd);

    assert!(!app.git_diff_dragging);
    assert!(app.git_diff_drag_start_text.is_none());
    assert!(app.git_diff_selected_range.is_none());
}
#[test]
fn drag_select_multiple_lines_normalizes_reverse_range_and_closes_comment() {
    let mut app = test_app();
    app.git_diff_comment_draft = Some(GitDiffCommentDraft {
        range: range("src/main.rs", 1, 1, false),
        editor: iced::widget::text_editor::Content::new(),
    });

    update(
        &mut app,
        GitMessage::DiffDragSelectStart("src/main.rs".to_string(), 8, false, "+eight".to_string()),
    );
    update(&mut app, GitMessage::DiffDragSelectHover("src/main.rs".to_string(), 3, false));
    update(&mut app, GitMessage::DiffDragSelectEnd);

    let selected_range = app.git_diff_selected_range.as_ref().expect("range should be selected");
    assert_eq!(selected_range.file, "src/main.rs");
    assert_eq!((selected_range.start, selected_range.end), (3, 8));
    assert!(!selected_range.is_old);
    assert!(app.git_diff_comment_draft.is_none());
    assert!(!app.git_diff_dragging);
    assert!(app.git_diff_drag_range.is_none());
}
#[test]
fn drag_select_single_line_toggles_selection_and_double_click_opens_comment_draft() {
    let mut app = test_app();

    update(
        &mut app,
        GitMessage::DiffDragSelectStart("src/main.rs".to_string(), 10, false, "+line".to_string()),
    );
    update(&mut app, GitMessage::DiffDragSelectEnd);
    assert_eq!(app.git_diff_selected_lines.len(), 1);
    assert!(app.git_diff_selected_range.is_none());

    update(
        &mut app,
        GitMessage::DiffDragSelectStart("src/main.rs".to_string(), 10, false, "+line".to_string()),
    );
    update(&mut app, GitMessage::DiffDragSelectEnd);
    assert_eq!(app.git_diff_selected_lines.len(), 1);
    assert!(app.git_diff_comment_draft.is_some());
}
#[test]
fn drag_hover_only_updates_matching_active_range() {
    let mut app = test_app();

    update(
        &mut app,
        GitMessage::DiffDragSelectStart("src/main.rs".to_string(), 2, false, "+a".to_string()),
    );
    update(&mut app, GitMessage::DiffDragSelectHover("src/lib.rs".to_string(), 9, false));
    assert_eq!(app.git_diff_drag_range.as_ref().map(|value| value.end), Some(2));

    update(&mut app, GitMessage::DiffDragSelectHover("src/main.rs".to_string(), 5, false));
    assert_eq!(app.git_diff_drag_range.as_ref().map(|value| value.end), Some(5));
}

#[test]
fn readonly_diff_actions_reject_queued_and_direct_writes() {
    use crate::message_git::controller;
    use GitMessage::*;
    let mut app = app_with_selected_text_file();
    let file = "src/main.rs".to_owned();
    let queued = DiscardFile(file.clone());
    app.git_repository.history = true;
    app.git_diff_selected_lines.push(selected(&file, 1, false, "new"));
    app.git_diff_context_menu = Some(GitDiffContextMenuState {
        file: file.clone(), line: 1, is_old: false, x: 0.0, y: 0.0,
    });
    for message in [
        queued,
        ToggleDiffHighlight(true),
        OpenDiffCommentDraft,
        DiffCommentSubmit,
        InsertDiffSelectionToChat,
        InsertDiffSelectionComment,
        RevertDiffFile(file.clone()),
        ConfirmDiscardFile(file.clone()),
        DiscardHunk(file.clone(), 0),
        RevertLineDelete(file.clone(), 1),
        RevertLineRestore(file.clone(), 1, 1),
        DiscardDiffSelection,
        SelectDiffContextStageLines,
        ClearDiffContextStageLines,
        ToggleStageFile(file.clone(), false),
        ToggleStageHunk(file.clone(), 0, false),
        ToggleStageLine(file.clone(), 1, false),
        ToggleStageOldLine(file.clone(), 1, false),
        SelectAllFileLines(file.clone()),
        ClearAllFileLines(file.clone()),
        SelectAllVisibleFileLines(vec![file.clone()]),
        InvertVisibleFileLines(vec![file.clone()]),
        SetVisibleFilesSelected { files: vec![file.clone()], selected: false },
        StageAll,
        CommitSelected,
        CommitAll,
    ] {
        let mut effects = Vec::new();
        let _ = controller::update(&mut app, &Default::default(), &mut effects, message);
        assert!(effects.is_empty());
        assert!(app.file_to_discard.is_none());
        assert!(!app.git_commit_in_progress);
        assert_eq!(app.staged_files_selected, ["src/main.rs", "image.png"]);
        assert_eq!(app.staged_hunks_selected, [(file.clone(), 0)]);
        assert!(app.staged_lines_selected.is_empty() && app.staged_old_lines_selected.is_empty());
        assert!(app.git_diff_context_menu.is_some());
        assert_eq!(app.git_diff_selected_lines.len(), 1);
    }

    app.git_repository.history = false;
    let mut effects = Vec::new();
    let _ = controller::update(&mut app, &Default::default(), &mut effects, DiscardFile(file.clone()));
    assert!(matches!(effects.first(), Some(controller::Effect::Discard(
        super::DiscardAction::File(path)
    )) if path == &file));
}

#[test]
fn readonly_diff_actions_preserve_selection_copy_fold_and_scroll() {
    use crate::message_git::controller;
    let mut app = test_app();
    app.git_repository.history = true;
    let file = "history/abc/file.rs".to_owned();
    update(&mut app, GitMessage::ToggleDiffLineSelection(file.clone(), 0, false, "line".into()));
    update(&mut app, GitMessage::ToggleExpandHunk(file.clone(), 2));
    update(&mut app, GitMessage::DiffScrollChanged { offset_y: 0.42, viewport_h: 100.0 });
    let mut effects = Vec::new();
    let _ = controller::update(
        &mut app, &Default::default(), &mut effects, GitMessage::CopyDiffSelection,
    );
    assert!(matches!(effects.as_slice(), [controller::Effect::CopyCode(text)] if text == "line"));
    assert_eq!(app.expanded_hunks, [(file, 2)]);
    assert_eq!(app.git_diff_scroll_offset_y, 0.42);
}

#[test]
fn history_allows_remote_toolbar_requests_without_leaving_history() {
    use crate::git_panel::repository_ops::RemoteAction;
    use crate::message_git::repository::{self, RepositoryMessage};
    for action in [RemoteAction::Fetch, RemoteAction::Pull, RemoteAction::Push] {
        let mut app = test_app();
        app.git_repository.history = true;
        let mut effects = Vec::new();
        let _ = repository::update(
            &mut app.git_repository, &mut None, Some("repo".into()), false,
            Err("unused gateway".into()), &mut effects, RepositoryMessage::RunRemote(action),
        );
        assert!(app.git_repository.history);
        assert!(app.git_repository.remote_busy);
        assert_eq!(app.git_repository.remote_action, Some(action));
        assert!(matches!(effects.as_slice(), [repository::Effect::ScheduleAnimationTick]));
    }
}

#[test]
fn readonly_diff_actions_drag_uses_snapshot_and_cannot_discard_after_switch() {
    let mut app = app_with_selected_text_file();
    app.git_repository.history = true;
    app.git_repository.selected = Some("abc".into());
    app.git_repository.detail = Some(vw_api_git::GitHistoryDetailDto {
        message: String::new(),
        files: vec![vw_api_git::GitHistoryFileDto {
            path: "src/main.rs".into(),
            old_path: None,
            status: vw_api_git::GitFileStatus::Modified,
            old_content: Some("old\n".into()),
            new_content: Some("first\nsecond\n".into()),
            notice: None,
            insertions: 2,
            deletions: 1,
        }],
    });
    let key = "history/abc/src/main.rs".to_owned();
    update(&mut app, GitMessage::DiffDragSelectStart(key.clone(), 1, false, "second".into()));
    update(&mut app, GitMessage::DiffDragSelectHover(key, 0, false));
    update(&mut app, GitMessage::DiffDragSelectEnd);
    assert_eq!(app.git_diff_selected_lines.len(), 2);
    assert_eq!(app.git_diff_selected_lines[0].text, "first");
    assert_eq!(app.git_diff_selected_lines[1].text, "second");

    app.git_repository.history = false;
    update(&mut app, GitMessage::DiscardDiffSelection);
    assert!(app.git_diff_selected_lines.is_empty());
    assert!(app.git_diff_selected_range.is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn readonly_diff_actions_keep_worktree_bytes_while_git_can_discard() {
    use crate::message_git::controller;
    let dir = tempfile::tempdir().expect("temporary repository");
    let repo = git2::Repository::init(dir.path()).expect("init");
    let tree_id = repo.index().unwrap().write_tree().unwrap();
    let tree = repo.find_tree(tree_id).unwrap();
    let author = git2::Signature::now("Test", "test@example.com").unwrap();
    repo.commit(Some("HEAD"), &author, &author, "empty", &tree, &[]).unwrap();
    let file = dir.path().join("note.txt");
    std::fs::write(&file, "one\ntwo\nthree\n").unwrap();
    let ctx = controller::Context {
        repo_path: Some(dir.path().to_string_lossy().into_owned()),
        ..Default::default()
    };
    let mut app = test_app();
    app.git_diff_selected_lines.push(selected("note.txt", 1, false, "two"));
    let queued = GitMessage::DiscardDiffSelection;
    app.git_repository.history = true;
    let _ = controller::update(&mut app, &ctx, &mut Vec::new(), queued);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "one\ntwo\nthree\n");

    app.git_repository.history = false;
    let _ = controller::update(&mut app, &ctx, &mut Vec::new(), GitMessage::DiscardDiffSelection);
    assert_eq!(std::fs::read_to_string(file).unwrap(), "one\nthree\n");
}
