use super::tree_list::*;
use iced::widget::button;
use iced::{Background, Color, Theme};
fn background_color(style: button::Style) -> Option<Color> {
    match style.background {
        Some(Background::Color(color)) => Some(color),
        _ => None,
    }
}

fn primary_with_alpha(theme: &Theme, alpha: f32) -> Color {
    let primary = theme.palette().primary;
    Color::from_rgba(primary.r, primary.g, primary.b, alpha)
}

#[test]
fn insert_path_ignores_empty_paths_and_groups_root_and_nested_files() {
    let mut tree = DirNode::default();

    for path in ["", "/", "README.md", "src/main.rs", "src/bin/tool.rs", "src//lib.rs"] {
        insert_path(&mut tree, path);
    }

    assert_eq!(tree.files, vec!["README.md"]);
    let src = tree.children.get("src").expect("src directory should be created");
    assert_eq!(src.files, vec!["src/main.rs", "src//lib.rs"]);
    assert_eq!(src.children["bin"].files, vec!["src/bin/tool.rs"]);
}

#[test]
fn change_list_expand_keys_use_chg_prefix_and_all_ancestor_dirs() {
    let keys = change_list_expand_keys(["README.md", "src/main.rs", "src/nested/lib.rs", ""]);
    assert_eq!(
        keys.into_iter().collect::<Vec<_>>(),
        vec!["chg:src".to_string(), "chg:src/nested".to_string()]
    );
}

#[test]
fn insert_path_normalizes_leading_and_repeated_separators_for_directory_segments() {
    let mut tree = DirNode::default();

    insert_path(&mut tree, "/src/generated/schema.rs");
    insert_path(&mut tree, "src///generated/client.rs");

    let generated = &tree.children["src"].children["generated"];
    assert_eq!(generated.files, vec!["/src/generated/schema.rs", "src///generated/client.rs"]);
}

#[test]
fn tree_directory_style_distinguishes_active_hovered_and_pressed_states() {
    let theme = Theme::Dark;

    let active = tree_directory_button_style(&theme, button::Status::Active);
    let hovered = tree_directory_button_style(&theme, button::Status::Hovered);
    let pressed = tree_directory_button_style(&theme, button::Status::Pressed);

    assert_eq!(active.text_color, theme.palette().text);
    assert_eq!(active.border.width, 0.0);
    assert_eq!(active.border.color, Color::TRANSPARENT);
    assert_eq!(background_color(active), None);
    assert_eq!(background_color(hovered), Some(primary_with_alpha(&theme, 0.10)));
    assert_eq!(background_color(pressed), Some(primary_with_alpha(&theme, 0.18)));
}

#[test]
fn tree_file_style_preserves_selection_and_interaction_precedence() {
    let theme = Theme::Light;

    assert_eq!(
        background_color(tree_file_button_style(&theme, button::Status::Active, false)),
        None
    );
    assert_eq!(
        background_color(tree_file_button_style(&theme, button::Status::Active, true)),
        Some(primary_with_alpha(&theme, 0.18))
    );
    assert_eq!(
        background_color(tree_file_button_style(&theme, button::Status::Hovered, true)),
        Some(primary_with_alpha(&theme, 0.10))
    );
    assert_eq!(
        background_color(tree_file_button_style(&theme, button::Status::Pressed, false)),
        Some(primary_with_alpha(&theme, 0.18))
    );
    assert_eq!(
        background_color(tree_file_button_style(&theme, button::Status::Disabled, true)),
        Some(primary_with_alpha(&theme, 0.18))
    );
}

#[test]
fn changes_row_hover_changes_only_the_text_color() {
    for theme in [Theme::Light, Theme::Dark] {
        for selected in [false, true] {
            let active = changes_row_button_style(&theme, button::Status::Active, selected);
            let hovered = changes_row_button_style(&theme, button::Status::Hovered, selected);
            let expected_background = selected.then(|| primary_with_alpha(&theme, 0.10));

            assert_eq!(active.text_color, theme.palette().text);
            assert_ne!(hovered.text_color, active.text_color);
            assert_eq!(background_color(active), expected_background);
            assert_eq!(background_color(hovered), expected_background);
        }

        let pressed = changes_row_button_style(&theme, button::Status::Pressed, false);
        assert_eq!(background_color(pressed), Some(primary_with_alpha(&theme, 0.10)));
    }
}

#[test]
fn file_tree_drop_directory_highlight_supports_both_themes() {
    for theme in [Theme::Light, Theme::Dark] {
        let style =
            super::tree_list::file_tree_drop_directory_style(&theme, button::Status::Active, true);
        assert_eq!(style.text_color, theme.palette().text);
        assert_eq!(background_color(style), Some(primary_with_alpha(&theme, 0.24)));
        assert_eq!(
            background_color(super::tree_list::file_tree_drop_directory_style(
                &theme,
                button::Status::Active,
                false
            )),
            None
        );
    }
}

#[test]
fn changed_tree_paths_include_each_ancestor_and_only_affected_files() {
    let paths = changed_tree_paths(&[
        "src/models/user.rs".into(),
        r"src\models\team.rs".into(),
        "./README.md".into(),
        "old/deleted.rs".into(),
    ]);

    assert_eq!(paths.len(), 7);
    for path in [
        "src",
        "src/models",
        "src/models/user.rs",
        "src/models/team.rs",
        "README.md",
        "old",
        "old/deleted.rs",
    ] {
        assert!(paths.contains(path), "{path}");
    }
    assert!(!paths.contains("src/model"));
    assert!(!paths.contains("src/models/other.rs"));
    assert!(changed_tree_paths(&[]).is_empty());
}

#[test]
fn virtualized_tree_mounts_bounded_rows_for_ten_thousand_nodes_filtered_by_single_char() {
    use crate::model::{
        FileTreeViewport, TREE_ROW_HEIGHT, VisibleTreeCache, VisibleTreeCacheKey,
        build_file_tree_model, flatten_file_tree,
    };
    use crate::{FileTreeView, selection, state};
    use std::collections::HashSet;

    let root = "/workspace/mega-repo";
    let mut files = Vec::with_capacity(10_000);
    for dir in 0..100 {
        for idx in 0..100 {
            files.push(format!("{root}/area_{dir:03}/alpha_file_{idx:03}.rs"));
        }
    }
    let model = build_file_tree_model(root, &files);
    let expanded = HashSet::new();
    let changed = HashSet::new();

    let mut cache = VisibleTreeCache::default();
    let key = VisibleTreeCacheKey {
        project_root: root.to_string(),
        tree_revision: 1,
        expanded_revision: 1,
        filter_query: "a".to_string(),
        root_collapsed: false,
        git_changes_revision: 0,
        create_parent: None,
        rename_path: None,
    };
    let visible = cache.get_or_build(key.clone(), || {
        flatten_file_tree(root, &model, &expanded, false, "a", &changed, None, None)
    });
    assert_eq!(cache.rebuild_count(), 1);
    assert!(visible.filtering);
    assert!(visible.has_tree_entries);
    assert!(
        visible.rows.len() > 10_000,
        "10k files + directories + root should flatten into > 10,000 rows, got {}",
        visible.rows.len()
    );

    // Repeating lookup with identical cache key must reuse cached list without rebuilding.
    let cached_again = cache.get_or_build(key, || panic!("cache hit should not rebuild"));
    assert_eq!(cache.rebuild_count(), 1);
    assert_eq!(cached_again.rows.len(), visible.rows.len());

    let selection_state = selection::FileTreeSelection::default();
    let collapsed_roots = HashSet::new();
    let project_path = Some(root.to_string());
    let find_tabs: Vec<state::FindInFolderTab> = Vec::new();
    let app = FileTreeView {
        drag_enabled: true,
        file_tree_drop_target: &None,
        file_tree_operation_in_progress: false,
        file_tree_selection: &selection_state,
        collapsed_project_roots: &collapsed_roots,
        file_tree_expanded_set: &expanded,
        git_changed_files: &[],
        git_changed_files_loading: false,
        git_focused_file: &None,
        file_manager_refresh_frame: 0,
        file_manager_changes_refreshing: false,
        file_manager_file_tree_refreshing: false,
        file_manager_show_changes: false,
        file_filter: "a",
        file_index: &[],
        file_tree_model: Some(&model),
        desktop_locale: config_ui::DesktopLocale::SimplifiedChinese,
        app_theme: &Theme::Dark,
        project_path: &project_path,
        find_results_tabs: &find_tabs,
        active_find_results_tab_id: &None,
        find_results_tab_menu_id: &None,
        find_results_tab_menu_pos: None,
        file_tree_rename_value: "",
        file_tree_rename_path: &None,
        file_tree_create: None,
        file_tree_menu_path: &None,
        file_tree_menu_source: &None,
        file_tree_menu_anchor: None,
        can_paste: false,
    };

    let mut previous_start = 0usize;
    for (step, offset_y) in
        [0.0f32, 2_100.0, 42_000.0, 180_000.0, 500_000.0].into_iter().enumerate()
    {
        let viewport = FileTreeViewport::new(offset_y, 640.0);
        let (element, range) = build_virtual_file_tree_rows(app, &visible, viewport);
        assert!(
            range.mounted_len() <= 80,
            "mounted rows must stay bounded <= 80 at offset {offset_y}, got {}",
            range.mounted_len()
        );
        let total = range.top_spacer_height
            + range.mounted_len() as f32 * TREE_ROW_HEIGHT
            + range.bottom_spacer_height;
        assert!((total - range.total_height).abs() < 0.01);
        assert!(
            element.as_widget().children().len() <= 82,
            "widget child count should stay bounded by mounted rows + at most 2 spacers"
        );
        if step > 0 {
            assert!(
                range.start > previous_start,
                "virtual window should advance when scroll offset increases"
            );
        }
        previous_start = range.start;
    }
}

#[test]
fn virtualized_changes_list_bounds_mounted_rows_and_slides_window() {
    use crate::model::{FileTreeViewport, flatten_changes_list};
    use crate::{FileTreeView, selection, state};
    use std::collections::HashSet;

    let files =
        (0..1_500).map(|idx| format!("pkg_{:02}/item_{idx:04}.rs", idx % 20)).collect::<Vec<_>>();
    let expanded = HashSet::new();
    let visible = flatten_changes_list("/workspace/demo", &files, &expanded, "item", None);
    assert!(visible.rows.len() > 1_500);

    let selection_state = selection::FileTreeSelection::default();
    let collapsed_roots = HashSet::new();
    let project_path = Some("/workspace/demo".to_string());
    let find_tabs: Vec<state::FindInFolderTab> = Vec::new();
    let app = FileTreeView {
        drag_enabled: false,
        file_tree_drop_target: &None,
        file_tree_operation_in_progress: false,
        file_tree_selection: &selection_state,
        collapsed_project_roots: &collapsed_roots,
        file_tree_expanded_set: &expanded,
        git_changed_files: &files,
        git_changed_files_loading: false,
        git_focused_file: &None,
        file_manager_refresh_frame: 0,
        file_manager_changes_refreshing: false,
        file_manager_file_tree_refreshing: false,
        file_manager_show_changes: true,
        file_filter: "item",
        file_index: &[],
        file_tree_model: None,
        desktop_locale: config_ui::DesktopLocale::SimplifiedChinese,
        app_theme: &Theme::Light,
        project_path: &project_path,
        find_results_tabs: &find_tabs,
        active_find_results_tab_id: &None,
        find_results_tab_menu_id: &None,
        find_results_tab_menu_pos: None,
        file_tree_rename_value: "",
        file_tree_rename_path: &None,
        file_tree_create: None,
        file_tree_menu_path: &None,
        file_tree_menu_source: &None,
        file_tree_menu_anchor: None,
        can_paste: false,
    };

    let (_, top_range) =
        build_virtual_changes_rows(app, false, &visible, FileTreeViewport::new(0.0, 500.0));
    let (_, mid_range) =
        build_virtual_changes_rows(app, false, &visible, FileTreeViewport::new(10_500.0, 500.0));

    assert!(top_range.mounted_len() <= 80);
    assert!(mid_range.mounted_len() <= 80);
    assert_eq!(top_range.start, 0);
    assert!(mid_range.start > top_range.end);
    assert!(mid_range.top_spacer_height > 0.0);
    assert!(mid_range.bottom_spacer_height > 0.0);
}
