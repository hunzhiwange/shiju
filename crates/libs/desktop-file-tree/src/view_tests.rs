use super::{
    FILE_MANAGER_MODE_BAR_HEIGHT, FILE_MANAGER_SEARCH_ICON_SIZE, FILE_MANAGER_SEARCH_TAB_WIDTH,
    file_manager_search_message, view, view_file_manager,
};
use crate::{FileTreeView, selection, state};
#[derive(Default)]
pub(crate) struct ViewState {
    file_tree_drop_target: Option<String>,
    file_tree_operation_in_progress: bool,
    file_tree_selection: selection::FileTreeSelection,
    collapsed_project_roots: std::collections::HashSet<String>,
    file_tree_expanded_set: std::collections::HashSet<String>,
    git_changed_files: Vec<String>,
    git_changed_files_loading: bool,
    git_focused_file: Option<String>,
    file_manager_refresh_frame: usize,
    file_manager_changes_refreshing: bool,
    file_manager_file_tree_refreshing: bool,
    file_manager_show_changes: bool,
    file_filter: String,
    file_index: Vec<String>,
    file_tree_model: Option<crate::model::FileTreeNode>,
    desktop_locale: config_ui::DesktopLocale,
    project_path: Option<String>,
    find_results_tabs: Vec<state::FindInFolderTab>,
    active_find_results_tab_id: Option<String>,
    find_results_tab_menu_id: Option<String>,
    find_results_tab_menu_pos: Option<iced::Point>,
    file_tree_rename_value: String,
    file_tree_rename_path: Option<String>,
    file_tree_menu_path: Option<String>,
    file_tree_menu_source: Option<String>,
    file_tree_menu_anchor: Option<iced::Point>,
    can_paste: bool,
}
impl ViewState {
    fn inputs(&self) -> FileTreeView<'_> {
        FileTreeView {
            drag_enabled: true,
            file_tree_drop_target: &self.file_tree_drop_target,
            file_tree_operation_in_progress: self.file_tree_operation_in_progress,
            file_tree_selection: &self.file_tree_selection,
            collapsed_project_roots: &self.collapsed_project_roots,
            file_tree_expanded_set: &self.file_tree_expanded_set,
            git_changed_files: &self.git_changed_files,
            git_changed_files_loading: self.git_changed_files_loading,
            git_focused_file: &self.git_focused_file,
            file_manager_refresh_frame: self.file_manager_refresh_frame,
            file_manager_changes_refreshing: self.file_manager_changes_refreshing,
            file_manager_file_tree_refreshing: self.file_manager_file_tree_refreshing,
            file_manager_show_changes: self.file_manager_show_changes,
            file_filter: &self.file_filter,
            file_index: &self.file_index,
            desktop_locale: self.desktop_locale,
            app_theme: &iced::Theme::Light,
            project_path: &self.project_path,
            find_results_tabs: &self.find_results_tabs,
            active_find_results_tab_id: &self.active_find_results_tab_id,
            find_results_tab_menu_id: &self.find_results_tab_menu_id,
            find_results_tab_menu_pos: self.find_results_tab_menu_pos,
            file_tree_rename_value: &self.file_tree_rename_value,
            file_tree_rename_path: &self.file_tree_rename_path,
            file_tree_create: None,
            file_tree_menu_path: &self.file_tree_menu_path,
            file_tree_menu_source: &self.file_tree_menu_source,
            file_tree_menu_anchor: self.file_tree_menu_anchor,
            can_paste: self.can_paste,
            file_tree_model: self.file_tree_model.as_ref(),
        }
    }
}

use crate::ProjectMessage;
use crate::state::{FindInFolderMatch, FindInFolderTab};
use iced::advanced::Layout;
use iced::advanced::layout;
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{Font, Pixels, Size};

#[test]
fn file_tree_views_handle_empty_and_loaded_projects() {
    let app = ViewState::default();
    let _ = view(app.inputs());
    let _ = view_file_manager(app.inputs());

    let app = ViewState { project_path: Some("/tmp/demo".to_string()), ..ViewState::default() };
    let _ = view(app.inputs());
    let _ = view_file_manager(app.inputs());
}

#[test]
fn file_manager_view_active_find_results_tab_shows_find_results() {
    let app = ViewState {
        project_path: Some("/tmp/demo".to_string()),
        active_find_results_tab_id: Some("test-tab".to_string()),
        ..ViewState::default()
    };
    let _ = view_file_manager(app.inputs());
}

#[test]
fn file_manager_view_active_find_results_tab_with_matching_tab() {
    let app = ViewState {
        project_path: Some("/tmp/demo".to_string()),
        active_find_results_tab_id: Some("tab-1".to_string()),
        find_results_tabs: vec![FindInFolderTab {
            id: "tab-1".to_string(),
            title: "search".to_string(),
            scope_path: "/tmp/demo".to_string(),
            query_input: String::new(),
            replace_input: String::new(),
            show_replace: true,
            multiline: true,
            query_editor: iced::widget::text_editor::Content::new(),
            replace_editor: iced::widget::text_editor::Content::new(),
            query: "test".to_string(),
            replace_text: String::new(),
            replace_state: Default::default(),
            case_sensitive: false,
            whole_word: false,
            use_regex: false,
            running: false,
            error: None,
            limit_reached: false,
            matches: vec![FindInFolderMatch {
                path: "/tmp/demo/src/main.rs".to_string(),
                line: 1,
                column: 1,
                preview: "fn main()".to_string(),
                match_len: 2,
            }],
            localized_error: None,
            results_page: 0,
        }],
        ..ViewState::default()
    };
    let _ = view_file_manager(app.inputs());
}

#[test]
fn file_manager_view_show_changes_with_git_changes() {
    let app = ViewState {
        project_path: Some("/tmp/demo".to_string()),
        file_manager_show_changes: true,
        git_changed_files: vec!["src/main.rs".to_string(), "README.md".to_string()],
        ..ViewState::default()
    };
    let _ = view_file_manager(app.inputs());
}

#[test]
fn file_manager_view_show_changes_loading_indicator() {
    let app = ViewState {
        project_path: Some("/tmp/demo".to_string()),
        file_manager_show_changes: true,
        git_changed_files_loading: true,
        ..ViewState::default()
    };
    let _ = view_file_manager(app.inputs());
}

#[test]
fn file_manager_view_show_all_files() {
    let app = ViewState {
        project_path: Some("/tmp/demo".to_string()),
        file_manager_show_changes: false,
        ..ViewState::default()
    };
    let _ = view_file_manager(app.inputs());
}

#[test]
fn file_manager_view_with_saved_find_result_builds_single_mode_bar() {
    let app = ViewState {
        project_path: Some("/tmp/demo".to_string()),
        find_results_tabs: vec![FindInFolderTab {
            id: "tab-1".to_string(),
            title: "search".to_string(),
            scope_path: "/tmp/demo".to_string(),
            query_input: String::new(),
            replace_input: String::new(),
            show_replace: true,
            multiline: true,
            query_editor: iced::widget::text_editor::Content::new(),
            replace_editor: iced::widget::text_editor::Content::new(),
            query: "hello".to_string(),
            replace_text: String::new(),
            replace_state: Default::default(),
            case_sensitive: false,
            whole_word: false,
            use_regex: false,
            running: false,
            error: None,
            limit_reached: false,
            matches: vec![],
            localized_error: None,
            results_page: 0,
        }],
        ..ViewState::default()
    };
    let _ = view_file_manager(app.inputs());
}

#[test]
fn file_manager_search_button_opens_or_reuses_search() {
    let app = ViewState::default();
    assert!(matches!(
        file_manager_search_message(app.inputs()),
        ProjectMessage::FileTreeFindInProject
    ));

    let app = ViewState {
        find_results_tabs: vec![FindInFolderTab {
            id: "saved-search".to_string(),
            title: "search".to_string(),
            scope_path: "/tmp/demo".to_string(),
            query_input: String::new(),
            replace_input: String::new(),
            show_replace: true,
            multiline: true,
            query_editor: iced::widget::text_editor::Content::new(),
            replace_editor: iced::widget::text_editor::Content::new(),
            query: String::new(),
            replace_text: String::new(),
            replace_state: Default::default(),
            case_sensitive: false,
            whole_word: false,
            use_regex: false,
            running: false,
            error: None,
            limit_reached: false,
            matches: vec![],
            localized_error: None,
            results_page: 0,
        }],
        ..ViewState::default()
    };

    let ProjectMessage::FileTreeFindTabSelected(id) = file_manager_search_message(app.inputs())
    else {
        panic!("saved search should be reused");
    };
    assert_eq!(id, "saved-search");
}

#[tokio::test(flavor = "multi_thread")]
async fn file_manager_mode_bar_keeps_compact_height_and_search_tab_width() {
    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let app = ViewState { project_path: Some("/tmp/demo".to_string()), ..ViewState::default() };
    let limits = layout::Limits::new(Size::ZERO, Size::new(360.0, 600.0));
    assert_eq!(FILE_MANAGER_SEARCH_ICON_SIZE, 14.0);
    let mut changes = app.inputs();
    changes.file_manager_show_changes = true;
    for (mut manager, modes) in [
        (view_file_manager(app.inputs()), 2),
        (super::view_single_file_manager(app.inputs()), 1),
        (super::view_single_file_manager(changes), 1),
    ] {
        let mut tree = Tree::new(manager.as_widget());
        let node = manager.as_widget_mut().layout(&mut tree, &renderer, &limits);
        let header = Layout::new(&node).children().next().expect("mode bar should be first");
        let tabs = header.children().collect::<Vec<_>>();
        assert_eq!(header.bounds().height, FILE_MANAGER_MODE_BAR_HEIGHT);
        assert_eq!(tabs.len(), modes + 1);
        assert_eq!(tabs[modes].bounds().width, FILE_MANAGER_SEARCH_TAB_WIDTH);
        assert!(tabs[..modes].iter().all(|tab| tab.bounds().width > FILE_MANAGER_SEARCH_TAB_WIDTH));
    }
}

#[test]
fn file_manager_view_refresh_buttons_disabled_when_refreshing() {
    let app = ViewState {
        project_path: Some("/tmp/demo".to_string()),
        file_manager_show_changes: true,
        file_manager_changes_refreshing: true,
        ..ViewState::default()
    };
    let _ = view_file_manager(app.inputs());

    let app = ViewState {
        project_path: Some("/tmp/demo".to_string()),
        file_manager_show_changes: false,
        file_manager_file_tree_refreshing: true,
        ..ViewState::default()
    };
    let _ = view_file_manager(app.inputs());
}

#[test]
fn file_manager_view_combines_change_count_refreshing_and_find_results_precedence() {
    let app = ViewState {
        project_path: Some("/tmp/demo".to_string()),
        file_manager_show_changes: true,
        file_manager_changes_refreshing: true,
        file_manager_file_tree_refreshing: true,
        git_changed_files: vec!["src/main.rs".to_string()],
        active_find_results_tab_id: Some("tab-1".to_string()),
        find_results_tabs: vec![FindInFolderTab {
            id: "tab-1".to_string(),
            title: "search".to_string(),
            scope_path: "/tmp/demo".to_string(),
            query_input: String::new(),
            replace_input: String::new(),
            show_replace: true,
            multiline: true,
            query_editor: iced::widget::text_editor::Content::new(),
            replace_editor: iced::widget::text_editor::Content::new(),
            query: "main".to_string(),
            replace_text: String::new(),
            replace_state: Default::default(),
            case_sensitive: false,
            whole_word: false,
            use_regex: false,
            running: true,
            error: None,
            limit_reached: true,
            matches: vec![FindInFolderMatch {
                path: "/tmp/demo/src/main.rs".to_string(),
                line: 1,
                column: 4,
                preview: "fn main()".to_string(),
                match_len: 4,
            }],
            localized_error: None,
            results_page: 0,
        }],
        ..ViewState::default()
    };

    let _ = view_file_manager(app.inputs());
}

#[test]
fn file_tree_views_treat_empty_project_path_as_loaded_state() {
    let app = ViewState { project_path: Some(String::new()), ..ViewState::default() };

    let _ = view(app.inputs());
    let _ = view_file_manager(app.inputs());
}

#[tokio::test(flavor = "multi_thread")]
async fn virtualized_view_bounds_layout_text_nodes_for_ten_thousand_file_filter() {
    use crate::model::{FileTreeViewport, build_file_tree_model, flatten_file_tree};
    use iced::advanced::widget::operation::Operation;
    use std::collections::HashSet;

    #[derive(Default)]
    struct TextCounter {
        text_nodes: usize,
        scroll_y: Option<f32>,
    }

    impl Operation for TextCounter {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }

        fn scrollable(
            &mut self,
            _: Option<&iced::advanced::widget::Id>,
            _: iced::Rectangle,
            _: iced::Rectangle,
            translation: iced::Vector,
            _: &mut dyn iced::advanced::widget::operation::Scrollable,
        ) {
            self.scroll_y = Some(translation.y);
        }

        fn text(&mut self, _: Option<&iced::advanced::widget::Id>, _: iced::Rectangle, _: &str) {
            self.text_nodes += 1;
        }
    }

    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let root = "/tmp/mega";
    let mut files = Vec::with_capacity(10_000);
    for dir in 0..100 {
        for idx in 0..100 {
            files.push(format!("{root}/dir_{dir:03}/alpha_{idx:03}.rs"));
        }
    }
    let model = build_file_tree_model(root, &files);
    let expanded = HashSet::new();
    let changed = HashSet::new();
    let visible = flatten_file_tree(root, &model, &expanded, false, "a", &changed, None, None);
    assert!(visible.rows.len() > 10_000);

    let app = ViewState {
        project_path: Some(root.to_string()),
        file_filter: "a".to_string(),
        file_tree_model: Some(model),
        ..ViewState::default()
    };
    let options = super::VirtualFileTreeOptions {
        visible_rows: Some(&visible),
        viewport: FileTreeViewport::new(21_000.0, 600.0),
    };
    let mut element = super::view_virtualized(app.inputs(), options, None);
    let limits = layout::Limits::new(Size::ZERO, Size::new(360.0, 600.0));
    let mut tree = Tree::new(element.as_widget());
    let node = element.as_widget_mut().layout(&mut tree, &renderer, &limits);
    let mut counter = TextCounter::default();
    element.as_widget_mut().operate(&mut tree, Layout::new(&node), &renderer, &mut counter);

    assert_eq!(counter.scroll_y, Some(options.viewport.scroll_offset_y));
    assert!(counter.text_nodes > 0);
    assert!(
        counter.text_nodes <= 80,
        "virtualized file tree view must mount <= 80 rows for 10k filtered nodes, got {}",
        counter.text_nodes
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn file_manager_mounts_full_tall_viewport_and_scrolls_to_bottom_rows() {
    use crate::model::build_file_tree_model;
    use iced::advanced::{clipboard, widget::operation::Operation};
    use iced::{Event, Point, mouse};
    use iced_runtime::user_interface::{Cache, UserInterface};

    #[derive(Default)]
    struct MountedLabels(Vec<String>);

    impl Operation for MountedLabels {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }

        fn text(
            &mut self,
            _: Option<&iced::advanced::widget::Id>,
            _: iced::Rectangle,
            value: &str,
        ) {
            self.0.push(value.to_string());
        }
    }

    let mut renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let root = "/tmp/x-lang";
    let files = (0..120).map(|idx| format!("{root}/std/item_{idx:03}.rs")).collect::<Vec<_>>();
    let mut app = ViewState {
        project_path: Some(root.to_string()),
        file_tree_model: Some(build_file_tree_model(root, &files)),
        ..ViewState::default()
    };
    app.file_tree_expanded_set.insert("std".to_string());

    // Tall pane (> 840px) must mount rows beyond the old 40-row default cap on first layout.
    let mut tall_ui = UserInterface::build(
        view_file_manager(app.inputs()),
        Size::new(360.0, 1280.0),
        Cache::new(),
        &mut renderer,
    );
    let mut tall_labels = MountedLabels::default();
    tall_ui.operate(&renderer, &mut tall_labels);
    assert!(
        tall_labels.0.iter().any(|label| label == "item_050.rs"),
        "tall pane should mount rows past row 40 without scrolling, got {:?}",
        tall_labels.0
    );

    // Standard pane must update virtual window when scrolling down to the very bottom,
    // and recover cleanly when collapsing the expanded folder.
    let pane_size = Size::new(360.0, 560.0);
    let mut ui = UserInterface::build(
        view_file_manager(app.inputs()),
        pane_size,
        Cache::new(),
        &mut renderer,
    );
    let cursor = mouse::Cursor::Available(Point::new(140.0, 260.0));
    let mut messages = Vec::new();
    let _ = ui.update(
        &[Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -4000.0 },
        })],
        cursor,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    let mut ui = UserInterface::build(
        view_file_manager(app.inputs()),
        pane_size,
        ui.into_cache(),
        &mut renderer,
    );
    let mut bottom_labels = MountedLabels::default();
    ui.operate(&renderer, &mut bottom_labels);
    assert!(
        bottom_labels.0.iter().any(|label| label == "item_119.rs"),
        "scrolling to bottom must mount the last file row, got {:?}",
        bottom_labels.0
    );

    app.file_tree_expanded_set.remove("std");
    let mut collapsed_ui = UserInterface::build(
        view_file_manager(app.inputs()),
        pane_size,
        ui.into_cache(),
        &mut renderer,
    );
    let mut collapsed_labels = MountedLabels::default();
    collapsed_ui.operate(&renderer, &mut collapsed_labels);
    assert!(
        collapsed_labels.0.iter().any(|label| label == "std"),
        "collapsing directory after scrolling to bottom must keep collapsed tree visible"
    );
}
