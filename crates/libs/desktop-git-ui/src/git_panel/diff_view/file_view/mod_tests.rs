use std::collections::HashSet;

use iced::Color;
use similar::DiffOp;

use crate::git_panel::utils::FileStatus;

use super::super::test_support::Fixture as App;
use crate::DiffTheme;

fn colors() -> (Color, Color, Color, Color, Color) {
    (
        Color::WHITE,
        Color::from_rgba8(0, 255, 0, 0.10),
        Color::from_rgba8(0, 255, 0, 0.25),
        Color::from_rgba8(255, 0, 0, 0.10),
        Color::from_rgba8(255, 0, 0, 0.25),
    )
}

fn render_file(app: &App, status: FileStatus, contents: Option<(&str, &str)>, loading: bool) {
    let ctx = app.render_ctx();
    let (bg, add_line, add_word, del_line, del_word) = colors();
    let _view = super::view_file(
        &app.view_state(),
        app.expanded_files_set.contains("src/lib.rs"),
        &ctx,
        "src/lib.rs",
        contents,
        loading,
        status,
        false,
        2,
        1,
        DiffTheme::GitHub,
        bg,
        add_line,
        add_word,
        del_line,
        del_word,
        true,
    );
}

#[test]
fn changed_diff_line_sets_collects_only_changed_lines() {
    let groups = vec![vec![
        DiffOp::Equal { old_index: 0, new_index: 0, len: 1 },
        DiffOp::Delete { old_index: 1, old_len: 2, new_index: 1 },
        DiffOp::Insert { old_index: 3, new_index: 1, new_len: 2 },
        DiffOp::Replace { old_index: 3, old_len: 1, new_index: 3, new_len: 2 },
    ]];

    let (old_lines, new_lines) = super::changed_diff_line_sets(&groups);

    assert_eq!(old_lines, HashSet::from([1, 2, 3]));
    assert_eq!(new_lines, HashSet::from([1, 2, 3, 4]));
}

#[test]
fn file_line_selection_state_distinguishes_none_partial_all_and_file_stage() {
    let mut app = App::default();
    let changed = (HashSet::from([0, 1]), HashSet::from([0, 1]));
    let ctx = app.render_ctx();
    assert_eq!(
        super::file_line_selection_state(&ctx, "src/lib.rs", &changed),
        super::FileLineSelectionState::None
    );

    app.staged_lines_selected = vec![("src/lib.rs".to_string(), 0)];
    let ctx = app.render_ctx();
    assert_eq!(
        super::file_line_selection_state(&ctx, "src/lib.rs", &changed),
        super::FileLineSelectionState::Partial
    );

    app.staged_old_lines_selected =
        vec![("src/lib.rs".to_string(), 0), ("src/lib.rs".to_string(), 1)];
    app.staged_lines_selected = vec![("src/lib.rs".to_string(), 0), ("src/lib.rs".to_string(), 1)];
    let ctx = app.render_ctx();
    assert_eq!(
        super::file_line_selection_state(&ctx, "src/lib.rs", &changed),
        super::FileLineSelectionState::All
    );

    app.staged_old_lines_selected.clear();
    app.staged_lines_selected.clear();
    app.staged_files_selected = vec!["src/lib.rs".to_string()];
    let ctx = app.render_ctx();
    assert_eq!(
        super::file_line_selection_state(&ctx, "src/lib.rs", &changed),
        super::FileLineSelectionState::All
    );

    let empty = (HashSet::new(), HashSet::new());
    assert_eq!(
        super::file_line_selection_state(&ctx, "src/lib.rs", &empty),
        super::FileLineSelectionState::None
    );
}

#[test]
fn diff_line_select_controls_and_file_menu_build() {
    let _selected = super::diff_line_select_button(
        true,
        super::Message::SelectAllFileLines("src/lib.rs".to_string()),
        false,
    );
    let _unselected = super::diff_line_select_button(
        false,
        super::Message::ClearAllFileLines("src/lib.rs".to_string()),
        false,
    );
    let _spacer = super::diff_line_select_spacer::<super::Message>();
    let _header = super::file_header::with_actions(
        desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        super::Message::OpenDiffFileMenu("src/lib.rs".to_string()),
        |more| super::file_header::view(more, FileStatus::Modified, false),
    );
}

#[test]
fn view_file_covers_collapsed_loading_missing_and_file_status_branches() {
    let mut app = App::default();
    render_file(&app, FileStatus::Modified, Some(("old\n", "new\n")), false);

    app.expanded_files_set.insert("src/lib.rs".to_string());
    render_file(&app, FileStatus::Modified, None, true);
    render_file(&app, FileStatus::Modified, None, false);
    render_file(&app, FileStatus::Added, Some(("", "new\nline\n")), false);
    render_file(&app, FileStatus::Untracked, Some(("", "new\nline\n")), false);
    render_file(&app, FileStatus::Deleted, Some(("old\nline\n", "")), false);
    render_file(&app, FileStatus::Unknown, Some(("old\n", "new\n")), false);
}

#[test]
fn view_file_missing_contents_builds_header_with_existing_line_selection() {
    let mut app = App {
        staged_old_lines_selected: vec![("src/lib.rs".to_string(), 4)],
        ..Default::default()
    };

    render_file(&app, FileStatus::Modified, None, false);

    app.staged_old_lines_selected.clear();
    app.staged_lines_selected = vec![("src/lib.rs".to_string(), 7)];
    render_file(&app, FileStatus::Modified, None, false);
}

#[test]
fn view_file_covers_modified_renamed_hunk_menu_and_manual_expansion_branches() {
    let mut app = App::default();
    app.expanded_files_set.insert("src/lib.rs".to_string());
    app.staged_lines_selected = vec![("src/lib.rs".to_string(), 1)];
    render_file(&app, FileStatus::Modified, Some(("same\nold\nend\n", "same\nnew\nend\n")), false);

    app.expanded_hunks = vec![("src/lib.rs".to_string(), 0)];
    app.staged_files_selected = vec!["src/lib.rs".to_string()];
    render_file(&app, FileStatus::Renamed, Some(("a\nb\nc\n", "a\nB\nc\n")), false);
}

#[test]
fn view_file_collapses_large_modified_hunk_when_auto_expand_budget_is_exceeded() {
    let mut app = App::default();
    app.expanded_files_set.insert("src/lib.rs".to_string());
    let old_content = (0..520).map(|idx| format!("old-{idx}\n")).collect::<String>();
    let new_content = (0..520).map(|idx| format!("new-{idx}\n")).collect::<String>();

    render_file(&app, FileStatus::Modified, Some((&old_content, &new_content)), false);
}

#[test]
fn view_file_caches_text_diff_across_frames_and_invalidates_on_content_change() {
    use super::diff_cache::{
        file_diff_compute_count, reset_diff_cache_stats, word_diff_compute_count,
    };

    let mut app = App::default();
    let file = "src/perf_cached_file_diff_test.rs";
    app.expanded_files_set.insert(file.to_string());
    let old_content = "fn alpha() {\n    let x = 1;\n}\n";
    let new_content = "fn alpha() {\n    let x = 2;\n}\n";
    let (bg, add_line, add_word, del_line, del_word) = colors();

    reset_diff_cache_stats();
    for frame in 0..5 {
        app.git_diff_hovered_line = Some((file.to_string(), frame % 3, false));
        let ctx = app.render_ctx();
        let view = super::view_file(
            &app.view_state(),
            true,
            &ctx,
            file,
            Some((old_content, new_content)),
            false,
            FileStatus::Modified,
            false,
            1,
            1,
            DiffTheme::GitHub,
            bg,
            add_line,
            add_word,
            del_line,
            del_word,
            true,
        );
        std::hint::black_box(view);
    }
    assert_eq!(
        file_diff_compute_count(),
        1,
        "header selection and expanded body across 5 frames must compute TextDiff::from_lines only once"
    );
    assert_eq!(
        word_diff_compute_count(),
        1,
        "word-level diffs for replaced lines must be computed once and reused from cache"
    );

    // Changing content invalidates the cache key and recomputes once.
    let updated_new = "fn alpha() {\n    let x = 3;\n}\n";
    let ctx = app.render_ctx();
    let updated = super::view_file(
        &app.view_state(),
        true,
        &ctx,
        file,
        Some((old_content, updated_new)),
        false,
        FileStatus::Modified,
        false,
        1,
        1,
        DiffTheme::GitHub,
        bg,
        add_line,
        add_word,
        del_line,
        del_word,
        true,
    );
    std::hint::black_box(updated);
    assert_eq!(file_diff_compute_count(), 2);
    assert_eq!(word_diff_compute_count(), 2);
}

#[test]
fn large_expanded_diff_virtualizes_visible_rows_with_top_and_bottom_spacers() {
    use super::diff_cache::{DIFF_VIRTUAL_ROW_HEIGHT_PX, compute_diff_line_virtual_window};
    use iced::advanced::widget::Tree;

    let window_top = compute_diff_line_virtual_window(400, 0.0, 440.0);
    assert_eq!(window_top.start, 0);
    assert!(window_top.end < 100);
    assert_eq!(window_top.top_spacer_px, 0.0);
    assert!(window_top.bottom_spacer_px > 0.0);

    let window_mid = compute_diff_line_virtual_window(400, 0.5, 440.0);
    assert!(window_mid.start > 0);
    assert!(window_mid.end < 400);
    assert_eq!(window_mid.top_spacer_px, window_mid.start as f32 * DIFF_VIRTUAL_ROW_HEIGHT_PX);
    assert!(window_mid.bottom_spacer_px > 0.0);

    // Verify large expanded modified hunk mounts only a bounded virtualized row slice.
    let mut app = App::default();
    let file = "src/perf_virtualized_hunk.rs";
    app.expanded_files_set.insert(file.to_string());
    app.expanded_hunks.push((file.to_string(), 0));
    app.scroll_offset_y = 0.5;
    app.scroll_viewport_h = 440.0;
    let old_content = (0..300).map(|idx| format!("old line {idx}\n")).collect::<String>();
    let new_content = (0..300).map(|idx| format!("new line {idx}\n")).collect::<String>();
    let (bg, add_line, add_word, del_line, del_word) = colors();
    let ctx = app.render_ctx();
    let body = super::body::view_file_body(
        &app.view_state(),
        &ctx,
        file,
        Some((&old_content, &new_content)),
        false,
        FileStatus::Modified,
        DiffTheme::GitHub,
        bg,
        add_line,
        add_word,
        del_line,
        del_word,
        true,
    );
    let tree = Tree::new(body.as_widget());
    // Body -> Column -> hunk container -> Column of visible rows + top/bottom spacers.
    let hunk_rows = &tree.children[0].children[0].children[0].children;
    assert!(
        hunk_rows.len() > 20 && hunk_rows.len() < 120,
        "virtualized 600-row hunk should mount visible window plus spacers (21..120), got {}",
        hunk_rows.len()
    );
}
