use iced::Color;

use super::GitDiffLineRange;
use super::test_support::{Fixture, GitDiffSelectedLine};
use crate::DiffTheme;

#[test]
fn task_716_test_module_is_wired() {
    let path = std::path::Path::new(file!());
    assert!(path.ends_with("text_diff_tests.rs"));
}

fn app() -> Fixture {
    Fixture::default()
}

fn colors() -> (Color, Color, Color, Color, Color) {
    (
        Color::from_rgba8(255, 255, 255, 1.0),
        Color::from_rgba8(220, 255, 220, 1.0),
        Color::from_rgba8(160, 245, 160, 1.0),
        Color::from_rgba8(255, 220, 220, 1.0),
        Color::from_rgba8(245, 160, 160, 1.0),
    )
}

#[test]
fn custom_text_diff_builds_merge_view_for_equal_insert_and_delete_lines() {
    let mut app = app();
    app.merge_view = true;
    app.git_diff_hovered_line = Some(("src/lib.rs".to_string(), 1, false));
    app.git_diff_selected_range =
        Some(GitDiffLineRange { file: "src/lib.rs".to_string(), start: 0, end: 1, is_old: false });
    app.git_diff_selected_lines.push(GitDiffSelectedLine {
        file: "src/lib.rs".to_string(),
        line: 1,
        is_old: false,
        text: "new".to_string(),
    });
    let (bg, add_line, add_word, del_line, del_word) = colors();

    let _element = super::text_diff::view_custom_text_diff(
        &app.view_state(),
        &app.render_ctx(),
        "Example".to_string(),
        Some("src/lib.rs".to_string()),
        "same\nold\n".to_string(),
        "same\nnew\n".to_string(),
        Some(iced::widget::text("close").into()),
        true,
        DiffTheme::GitHub,
        bg,
        add_line,
        add_word,
        del_line,
        del_word,
    );
}

#[test]
fn custom_text_diff_builds_split_view_with_context_menu_wrapping() {
    let mut app = app();
    app.merge_view = false;
    app.git_diff_hovered_line = Some(("Example".to_string(), 1, true));
    app.staged_old_lines_selected.push(("Example".to_string(), 1));
    app.staged_lines_selected.push(("Example".to_string(), 1));
    let (bg, add_line, add_word, del_line, del_word) = colors();

    let _element = super::text_diff::view_custom_text_diff(
        &app.view_state(),
        &app.render_ctx(),
        "Example".to_string(),
        None,
        "a\nb\nc\n".to_string(),
        "a\nB\nc\nnew\n".to_string(),
        None,
        true,
        DiffTheme::Monokai,
        bg,
        add_line,
        add_word,
        del_line,
        del_word,
    );
}

#[test]
fn custom_text_diff_applies_equal_line_hover_in_merge_and_split_views() {
    let (bg, add_line, add_word, del_line, del_word) = colors();

    let mut merge_app = app();
    merge_app.merge_view = true;
    merge_app.git_diff_hovered_line = Some(("src/main.rs".to_string(), 0, false));
    let merge = super::text_diff::view_custom_text_diff(
        &merge_app.view_state(),
        &merge_app.render_ctx(),
        "main".to_string(),
        Some("src/main.rs".to_string()),
        "same\nold\n".to_string(),
        "same\nnew\n".to_string(),
        None,
        true,
        DiffTheme::GitHub,
        bg,
        add_line,
        add_word,
        del_line,
        del_word,
    );
    std::hint::black_box(merge);

    let mut split_app = app();
    split_app.merge_view = false;
    split_app.git_diff_hovered_line = Some(("main".to_string(), 0, false));
    let split = super::text_diff::view_custom_text_diff(
        &split_app.view_state(),
        &split_app.render_ctx(),
        "main".to_string(),
        None,
        "same\nold\n".to_string(),
        "same\nnew\n".to_string(),
        None,
        true,
        DiffTheme::Monokai,
        bg,
        add_line,
        add_word,
        del_line,
        del_word,
    );
    std::hint::black_box(split);
}

#[test]
fn custom_text_diff_handles_empty_old_or_new_content() {
    let app = app();
    let (bg, add_line, add_word, del_line, del_word) = colors();

    let _added = super::text_diff::view_custom_text_diff(
        &app.view_state(),
        &app.render_ctx(),
        "added.txt".to_string(),
        Some("added.txt".to_string()),
        String::new(),
        "one\ntwo\n".to_string(),
        None,
        true,
        DiffTheme::GitHub,
        bg,
        add_line,
        add_word,
        del_line,
        del_word,
    );

    let _deleted = super::text_diff::view_custom_text_diff(
        &app.view_state(),
        &app.render_ctx(),
        "deleted.txt".to_string(),
        Some("deleted.txt".to_string()),
        "one\ntwo\n".to_string(),
        String::new(),
        None,
        true,
        DiffTheme::GitHub,
        bg,
        add_line,
        add_word,
        del_line,
        del_word,
    );
}

#[test]
fn custom_text_diff_handles_both_inputs_empty() {
    let app = app();
    let (bg, add_line, add_word, del_line, del_word) = colors();

    let _element = super::text_diff::view_custom_text_diff(
        &app.view_state(),
        &app.render_ctx(),
        "empty.txt".to_string(),
        Some("empty.txt".to_string()),
        String::new(),
        String::new(),
        Some(iced::widget::text("close").into()),
        true,
        DiffTheme::GitHub,
        bg,
        add_line,
        add_word,
        del_line,
        del_word,
    );
}

#[test]
fn split_view_with_diff_line_selection() {
    let mut app = app();
    app.merge_view = false;
    app.git_diff_selected_lines.push(GitDiffSelectedLine {
        file: "test.rs".to_string(),
        line: 0,
        is_old: true,
        text: "a".to_string(),
    });
    app.git_diff_selected_lines.push(GitDiffSelectedLine {
        file: "test.rs".to_string(),
        line: 0,
        is_old: false,
        text: "A".to_string(),
    });
    let (bg, add_line, add_word, del_line, del_word) = colors();

    let _element = super::text_diff::view_custom_text_diff(
        &app.view_state(),
        &app.render_ctx(),
        "test.rs".to_string(),
        None,
        "a\nb\n".to_string(),
        "A\nb\n".to_string(),
        Some(iced::widget::text("close").into()),
        true,
        DiffTheme::GitHub,
        bg,
        add_line,
        add_word,
        del_line,
        del_word,
    );
}

#[test]
fn handles_content_without_trailing_newlines() {
    let app = app();
    let (bg, add_line, add_word, del_line, del_word) = colors();

    let _element = super::text_diff::view_custom_text_diff(
        &app.view_state(),
        &app.render_ctx(),
        "no_newline.txt".to_string(),
        None,
        "line one".to_string(),
        "line two".to_string(),
        None,
        true,
        DiffTheme::GitHub,
        bg,
        add_line,
        add_word,
        del_line,
        del_word,
    );
}

#[test]
fn handles_unicode_content() {
    let app = app();
    let (bg, add_line, add_word, del_line, del_word) = colors();

    let _element = super::text_diff::view_custom_text_diff(
        &app.view_state(),
        &app.render_ctx(),
        "unicode.txt".to_string(),
        None,
        "你好\n世界\n".to_string(),
        "你好\n🌍\n".to_string(),
        None,
        true,
        DiffTheme::GitHub,
        bg,
        add_line,
        add_word,
        del_line,
        del_word,
    );
}

#[test]
fn custom_text_diff_caches_across_frames_and_virtualizes_large_diffs() {
    use super::file_view::diff_cache::{custom_diff_compute_count, reset_diff_cache_stats};
    use iced::advanced::widget::Tree;

    let mut app = app();
    app.scroll_offset_y = 0.5;
    app.scroll_viewport_h = 440.0;
    let (bg, add_line, add_word, del_line, del_word) = colors();

    let old_content = (0..260).map(|idx| format!("line-{idx}\n")).collect::<String>();
    let new_content = (0..260)
        .map(|idx| if idx % 10 == 0 { format!("changed-{idx}\n") } else { format!("line-{idx}\n") })
        .collect::<String>();

    reset_diff_cache_stats();
    let mut mounted_rows = 0usize;
    for frame in 0..5 {
        app.git_diff_hovered_line = Some(("src/perf_custom_diff.rs".to_string(), frame, false));
        let element = super::text_diff::view_custom_text_diff(
            &app.view_state(),
            &app.render_ctx(),
            "perf_custom_diff.rs".to_string(),
            Some("src/perf_custom_diff.rs".to_string()),
            old_content.clone(),
            new_content.clone(),
            None,
            true,
            DiffTheme::GitHub,
            bg,
            add_line,
            add_word,
            del_line,
            del_word,
        );
        let tree = Tree::new(element.as_widget());
        // outer container -> column[header, container(list)] -> list children
        let body_column = &tree.children[0].children[1].children[0];
        mounted_rows = body_column.children.len();
    }

    assert_eq!(
        custom_diff_compute_count(),
        1,
        "repeated custom text diff frames must compute TextDiff::from_lines only once"
    );
    assert!(
        mounted_rows > 20 && mounted_rows < 120,
        "virtualized custom text diff should mount bounded visible rows + spacers (21..120), got {mounted_rows}"
    );

    // Modifying content invalidates the cache and triggers exactly one recomputation.
    let updated_new = format!("{new_content}extra-line\n");
    let _updated = super::text_diff::view_custom_text_diff(
        &app.view_state(),
        &app.render_ctx(),
        "perf_custom_diff.rs".to_string(),
        Some("src/perf_custom_diff.rs".to_string()),
        old_content,
        updated_new,
        None,
        true,
        DiffTheme::GitHub,
        bg,
        add_line,
        add_word,
        del_line,
        del_word,
    );
    assert_eq!(custom_diff_compute_count(), 2);
}
